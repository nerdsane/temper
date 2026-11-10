//! The store's operations on one Postgres table.
//!
//! Each operation is one SQL statement and one indivisible step. Nothing is held open between two
//! calls, and there is no transaction across calls. Every database error, dropped connection and
//! timeout answers [`Response::Failed`], which the layers above read as "the outcome is unknown".
//!
//! The client never retries, as the S3 store never does: a retry of a conditional write that
//! already landed comes back as a conflict, and the node would wrongly conclude that it lost a race.
mod sql;

use std::fmt;
use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::str::FromStr;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, Waker};
use std::time::Duration;
pub use temperd_ownership::store::ObjectStore;
use temperd_ownership::store::{Answer, Condition, Operation, Response};
use tokio::sync::Semaphore;
use tokio::time::{Sleep, sleep};
use tokio_postgres::config::TargetSessionAttrs;
use tokio_postgres::error::Severity;
use tokio_postgres::tls::NoTlsStream;
use tokio_postgres::types::Type;
use tokio_postgres::{AsyncMessage, Client, Config, Connection, NoTls, Socket};

/// How many connections one store opens at most. Requests beyond that wait for one, inside their
/// own time limit. 8 is the number of writers in the plan's measurements, and is there to tune.
pub const CONNECTIONS: usize = 8;

/// The largest file Storage allows unless it is configured otherwise: its default `max_db_bytes`.
/// A read gets time for a file this large. See [`PostgresStore::with_largest_file`].
pub const DEFAULT_LARGEST_FILE: u64 = 256 << 20;

/// Keys in one page of a listing, as on S3.
pub const PAGE_KEYS: usize = 1000;

/// The longest key, in bytes, as on S3. The table has the same limit as a `CHECK`.
pub const KEY_BYTES: usize = 1024;

/// A file moves at this rate or better, or its request counts as lost. Storage's rule
/// (`storage/src/core.rs`, `SLOWEST_BYTES_PER_MS`), which is private there.
const SLOWEST_BYTES_PER_MS: u64 = 4 << 10;

/// How long creating the table or reading a setting back may take.
const SETUP_MS: u64 = 5_000;

/// How long this store gives an operation before it answers [`Response::Failed`] and closes the
/// connection the request was on: 2 s for a request that carries no file, 2 s plus 1 ms for each
/// 4 KiB for a write, and for a read the same rule applied to `largest_file`.
#[must_use]
pub fn limit_ms(operation: &Operation, largest_file: u64) -> u64 {
    let bytes = match operation {
        Operation::Put { bytes, .. } => u64::try_from(bytes.len()).unwrap_or(u64::MAX),
        Operation::Get { .. } => largest_file,
        Operation::List { .. } | Operation::Delete { .. } => 0,
    };
    temperd_ownership::REQUEST_MS.saturating_add(bytes / SLOWEST_BYTES_PER_MS)
}

/// The point at which Postgres answers a write: its `synchronous_commit` setting. The store sets it
/// on every connection it opens, so no server configuration changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Commit {
    /// Answer once the write is flushed to the primary's own disk.
    #[default]
    Local,
    /// Answer once a replica has the write on its disk too. With no replica this behaves as `Local`.
    On,
    /// Answer once the write is in the log in memory. A crash of the primary can lose answered writes.
    Off,
}

impl Commit {
    /// The value as Postgres and the `--postgres-commit` flag spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::On => "on",
            Self::Off => "off",
        }
    }
}

impl fmt::Display for Commit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Commit {
    type Err = String;
    /// `local`, `on` or `off`. Anything else is refused, with the three values named.
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "local" => Ok(Self::Local),
            "on" => Ok(Self::On),
            "off" => Ok(Self::Off),
            other => Err(format!(
                "unknown commit setting {other:?}: expected local, on or off"
            )),
        }
    }
}

/// A store on one Postgres database. Cloning it gives another handle on the same connections.
#[derive(Clone)]
pub struct PostgresStore {
    inner: Arc<Inner>,
    largest_file: u64,
}

struct Inner {
    config: Config,
    /// Where the database is, for error messages. Never the password.
    target: String,
    commit: Commit,
    /// One permit for each connection that may be in use.
    slots: Semaphore,
    /// Open connections that no request is using.
    idle: Mutex<Vec<Link>>,
}

impl fmt::Debug for PostgresStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PostgresStore")
            .field("target", &self.inner.target)
            .field("commit", &self.inner.commit)
            .field("largest_file", &self.largest_file)
            .finish()
    }
}

/// One connection: the handle that sends requests, and the half that moves bytes.
///
/// Nothing runs in the background. The request that holds a link drives its connection, so a link
/// that is dropped is a closed connection, with no task left holding the socket.
struct Link {
    client: Client,
    connection: Connection<Socket, NoTlsStream>,
}

/// What one use of a connection is for.
enum Ask<'a> {
    Store(&'a Operation),
    CreateTable,
    ReadCommit,
}

/// What it gave.
enum Gave {
    Answer(Response),
    Created,
    Setting(String),
}

impl PostgresStore {
    /// A store on the database at `url`, such as `postgres://user@host:5432/name`, answering writes
    /// at `commit`.
    ///
    /// This opens no connection: the first request does. A URL that cannot be parsed is refused here.
    /// A database that cannot be reached shows as `Err` from [`Self::create_table`] and as
    /// [`Response::Failed`] from [`Self::execute`].
    ///
    /// Every connection asks for a server that takes writes, so a read never goes to a replica. The
    /// connections are not encrypted: this crate has no TLS library.
    ///
    /// # Errors
    /// The URL is not a Postgres connection string.
    pub fn new(url: &str, commit: Commit) -> Result<Self, String> {
        let mut config =
            Config::from_str(url).map_err(|e| format!("not a Postgres URL: {}", describe(&e)))?;
        let target = config
            .get_hosts()
            .iter()
            .zip(config.get_ports().iter().chain(std::iter::repeat(&5432)))
            .map(|(host, port)| match host {
                tokio_postgres::config::Host::Tcp(name) => format!("{name}:{port}"),
                other => format!("{other:?}:{port}"),
            })
            .collect::<Vec<_>>()
            .join(",");
        // The last `-c` wins, so the setting passed in overrides one in the URL.
        let options = format!(
            "{} -c synchronous_commit={commit}",
            config.get_options().unwrap_or_default()
        );
        config.options(options.trim());
        if config.get_application_name().is_none() {
            config.application_name("temperd");
        }
        config.target_session_attrs(TargetSessionAttrs::ReadWrite);
        Ok(Self {
            inner: Arc::new(Inner {
                config,
                target,
                commit,
                slots: Semaphore::new(CONNECTIONS),
                idle: Mutex::new(Vec::new()),
            }),
            largest_file: DEFAULT_LARGEST_FILE,
        })
    }

    /// Where the database is, as `host:port` for each host: for messages. Never the password.
    #[must_use]
    pub fn target(&self) -> &str {
        &self.inner.target
    }

    /// Give a read time for a file of `bytes`: the largest file Storage is configured to allow, its
    /// `max_db_bytes`.
    #[must_use]
    pub fn with_largest_file(mut self, bytes: u64) -> Self {
        self.largest_file = bytes;
        self
    }

    /// The commit setting this store was made with.
    #[must_use]
    pub fn commit(&self) -> Commit {
        self.inner.commit
    }

    /// Create the `objects` table if it is missing. Safe to call from several nodes at once, and
    /// again on every start: a table that exists is left alone and takes no lock.
    ///
    /// # Errors
    /// The database could not be reached or refused the statement, within 5 s. The message names
    /// the host and the cause.
    pub async fn create_table(&self) -> Result<(), String> {
        match self.ask(&Ask::CreateTable, SETUP_MS).await? {
            Gave::Created => Ok(()),
            Gave::Answer(_) | Gave::Setting(_) => Err(self.failure("an answer of the wrong kind")),
        }
    }

    /// The `synchronous_commit` value in force in one of this store's own database sessions, read
    /// back from the server.
    ///
    /// # Errors
    /// As [`Self::create_table`].
    pub async fn session_commit(&self) -> Result<String, String> {
        match self.ask(&Ask::ReadCommit, SETUP_MS).await? {
            Gave::Setting(value) => Ok(value),
            Gave::Answer(_) | Gave::Created => Err(self.failure("an answer of the wrong kind")),
        }
    }

    /// Carry out one operation as one SQL statement.
    ///
    /// A request that passes [`limit_ms`], counted from this call and including any wait for a
    /// free connection, answers [`Response::Failed`]. So does one whose connection drops and one
    /// the database refuses. In each of those cases the connection is closed and not used again.
    /// An answer that comes with a warning is [`Response::Failed`] too. A key longer than
    /// [`KEY_BYTES`] is refused before anything is sent, as S3 refuses it.
    pub async fn execute(&self, op: &Operation) -> Response {
        if let Some(refusal) = too_long(op) {
            return Response::Failed(refusal);
        }
        match self
            .ask(&Ask::Store(op), limit_ms(op, self.largest_file))
            .await
        {
            Ok(Gave::Answer(answer)) => answer,
            Ok(Gave::Created | Gave::Setting(_)) => {
                Response::Failed(self.failure("an answer of the wrong kind"))
            }
            Err(why) => Response::Failed(why),
        }
    }

    /// Take a connection, use it once, and give it back only if the use ended cleanly.
    async fn ask(&self, ask: &Ask<'_>, limit_ms: u64) -> Result<Gave, String> {
        let mut alarm = pin!(sleep(Duration::from_millis(limit_ms)));
        let timed_out = || self.failure(&format!("no answer within {limit_ms} ms"));
        let Some(slot) = within(&mut alarm, self.inner.slots.acquire()).await else {
            return Err(timed_out());
        };
        let _slot = slot.map_err(|_| self.failure("the store is closed"))?;
        let Some(link) = within(&mut alarm, self.link()).await else {
            return Err(timed_out());
        };
        let mut link = link?;
        match within(&mut alarm, link.run(ask)).await {
            Some(Ok(gave)) => {
                self.idle().push(link);
                Ok(gave)
            }
            // Close and don't reuse. The request may still be running on the server, and the next
            // request on this connection would wait behind it and behind whatever it still sends.
            // Dropping the link closes its socket.
            Some(Err(why)) => Err(self.failure(&why)),
            None => Err(timed_out()),
        }
    }

    /// An idle connection that is still open, or a new one.
    async fn link(&self) -> Result<Link, String> {
        loop {
            let Some(mut link) = self.idle().pop() else {
                break;
            };
            if link.is_open() {
                return Ok(link);
            }
        }
        let connecting = self.inner.config.connect(NoTls);
        let (client, connection) = connecting.await.map_err(|e| self.failure(&describe(&e)))?;
        Ok(Link { client, connection })
    }

    fn idle(&self) -> std::sync::MutexGuard<'_, Vec<Link>> {
        // The lock guards a push or a pop, which cannot leave the list half changed.
        self.inner
            .idle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn failure(&self, why: &str) -> String {
        format!("postgres at {}: {why}", self.inner.target)
    }
}

impl ObjectStore for PostgresStore {
    fn execute<'a>(&'a self, op: &'a Operation) -> Answer<'a> {
        Box::pin(Self::execute(self, op))
    }
}

impl Link {
    /// Whether the server has closed this connection while it sat idle, as after a restart.
    fn is_open(&mut self) -> bool {
        let mut context = Context::from_waker(Waker::noop());
        loop {
            match self.connection.poll_message(&mut context) {
                Poll::Pending => return !self.client.is_closed(),
                Poll::Ready(Some(Ok(_))) => {}
                Poll::Ready(Some(Err(_)) | None) => return false,
            }
        }
    }

    /// Send one statement and read its answer, moving the connection's bytes meanwhile.
    async fn run(&mut self, ask: &Ask<'_>) -> Result<Gave, String> {
        let mut warning = None;
        let mut work = pin!(perform(&self.client, ask));
        let connection = &mut self.connection;
        let gave = poll_fn(|cx| {
            loop {
                match connection.poll_message(cx) {
                    Poll::Pending => break,
                    Poll::Ready(Some(Ok(AsyncMessage::Notice(notice)))) => {
                        if warns(notice.parsed_severity().as_ref()) {
                            warning.get_or_insert_with(|| notice.message().to_owned());
                        }
                    }
                    Poll::Ready(Some(Ok(_))) => {}
                    Poll::Ready(Some(Err(e))) => return Poll::Ready(Err(describe(&e))),
                    Poll::Ready(None) => {
                        return Poll::Ready(Err("the connection closed".to_owned()));
                    }
                }
            }
            work.as_mut().poll(cx).map_err(|e| describe(&e))
        })
        .await?;
        Ok(match gave {
            Gave::Answer(answer) => Gave::Answer(unless_warned(answer, warning)),
            other @ (Gave::Created | Gave::Setting(_)) => other,
        })
    }
}

/// The statement for one use of a connection, and the answer read from its rows.
async fn perform(client: &Client, ask: &Ask<'_>) -> Result<Gave, tokio_postgres::Error> {
    let op = match ask {
        Ask::CreateTable => {
            client.batch_execute(sql::CREATE_TABLE).await?;
            return Ok(Gave::Created);
        }
        Ask::ReadCommit => {
            let row = client.query_one(sql::READ_COMMIT, &[]).await?;
            return Ok(Gave::Setting(row.try_get(0)?));
        }
        Ask::Store(op) => op,
    };
    Ok(Gave::Answer(match op {
        Operation::Get { key } => {
            let rows = client.query_typed(sql::READ, &[(key, Type::TEXT)]).await?;
            match rows.first() {
                Some(row) => Response::Found {
                    etag: row.try_get(0)?,
                    bytes: row.try_get(1)?,
                },
                None => Response::Missing,
            }
        }
        Operation::Put {
            key,
            condition,
            bytes,
            checksum,
        } => {
            let rows = match condition {
                Condition::Absent => {
                    let params: [(&(dyn tokio_postgres::types::ToSql + Sync), Type); 3] = [
                        (key, Type::TEXT),
                        (bytes, Type::BYTEA),
                        (checksum, Type::TEXT),
                    ];
                    client.query_typed(sql::CREATE, &params).await?
                }
                Condition::Matches(tag) => {
                    let params: [(&(dyn tokio_postgres::types::ToSql + Sync), Type); 4] = [
                        (key, Type::TEXT),
                        (bytes, Type::BYTEA),
                        (checksum, Type::TEXT),
                        (tag, Type::TEXT),
                    ];
                    client.query_typed(sql::REPLACE, &params).await?
                }
            };
            let Some(row) = rows.first() else {
                return Ok(Gave::Answer(Response::Failed(
                    "a write's statement gave no row".to_owned(),
                )));
            };
            written(row.try_get(0)?, row.try_get(1)?)
        }
        Operation::List { prefix, token } => {
            let rows = client
                .query_typed(sql::LIST, &[(prefix, Type::TEXT), (token, Type::TEXT)])
                .await?;
            let mut keys = Vec::with_capacity(rows.len());
            for row in &rows {
                keys.push(row.try_get(0)?);
            }
            listed(keys)
        }
        Operation::Delete { key } => {
            client
                .query_typed(sql::DELETE, &[(key, Type::TEXT)])
                .await?;
            Response::Deleted
        }
    }))
}

/// The answer to a write, from its one row: the tag that was stored, if any, and whether the
/// checksum was right. Nothing stored with a good checksum is a conflict, for a stale tag and for
/// a missing key alike.
fn written(stored: Option<String>, checksum_ok: Option<bool>) -> Response {
    match (stored, checksum_ok) {
        (Some(etag), _) => Response::Stored { etag },
        (None, Some(true)) => Response::Conflict,
        (None, Some(false) | None) => {
            Response::Failed("BadDigest: the checksum did not match".to_owned())
        }
    }
}

/// One page from the rows of a listing, which asks for one key more than a page holds. The token
/// for the next page is this page's last key, and is present only when more keys follow.
fn listed(mut keys: Vec<String>) -> Response {
    let more = keys.len() > PAGE_KEYS;
    keys.truncate(PAGE_KEYS);
    let next = if more { keys.last().cloned() } else { None };
    Response::Listed { keys, next }
}

/// Whether a notice from the server is a warning or worse. One whose severity can't be read counts.
fn warns(severity: Option<&Severity>) -> bool {
    !matches!(
        severity,
        Some(Severity::Notice | Severity::Debug | Severity::Info | Severity::Log)
    )
}

/// An answer that came with a warning is an unknown outcome.
///
/// At `synchronous_commit = on`, Postgres answers a write whose wait for the replica was cancelled
/// with success and a warning. The write is committed on the primary and may be missing on the
/// replica, so "stored" would promise more than is known.
fn unless_warned(answer: Response, warning: Option<String>) -> Response {
    match warning {
        None => answer,
        Some(text) => Response::Failed(format!(
            "the database answered with a warning, so the outcome is unknown: {text}"
        )),
    }
}

/// The refusal for an operation on a key past the limit.
fn too_long(op: &Operation) -> Option<String> {
    let key = match op {
        Operation::Get { key } | Operation::Put { key, .. } | Operation::Delete { key } => key,
        Operation::List { .. } => return None,
    };
    (key.len() > KEY_BYTES).then(|| {
        format!(
            "KeyTooLongError: the key is {} bytes, and the limit is {KEY_BYTES}",
            key.len()
        )
    })
}

/// An error with its cause, which the library's own text leaves out.
fn describe(error: &tokio_postgres::Error) -> String {
    match std::error::Error::source(error) {
        Some(cause) => format!("{error}: {cause}"),
        None => error.to_string(),
    }
}

/// `work`'s output, or `None` if the alarm rings first.
async fn within<T>(alarm: &mut Pin<&mut Sleep>, work: impl Future<Output = T>) -> Option<T> {
    let mut work = pin!(work);
    poll_fn(|cx| {
        if let Poll::Ready(done) = work.as_mut().poll(cx) {
            return Poll::Ready(Some(done));
        }
        alarm.as_mut().poll(cx).map(|()| None)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored() -> Response {
        Response::Stored { etag: "t".into() }
    }

    /// At `on`, Postgres can answer a write with success and a warning that the wait for the
    /// replica was cancelled. That answer is "failed", never "stored".
    #[test]
    fn a_write_answered_with_a_warning_is_failed() {
        let text = "canceling wait for synchronous replication due to user request";
        let answer = unless_warned(stored(), Some(text.to_owned()));
        assert!(
            matches!(&answer, Response::Failed(why) if why.contains(text)),
            "{answer:?}"
        );
        assert_eq!(unless_warned(stored(), None), stored());
        // Every kind of answer, not only a write's.
        for answer in [Response::Missing, Response::Conflict, Response::Deleted] {
            let warned = unless_warned(answer, Some(text.to_owned()));
            assert!(matches!(warned, Response::Failed(_)), "{warned:?}");
        }
    }

    #[test]
    fn a_warning_counts_and_a_notice_does_not() {
        assert!(warns(Some(&Severity::Warning)));
        assert!(warns(Some(&Severity::Error)));
        assert!(warns(Some(&Severity::Fatal)));
        assert!(warns(Some(&Severity::Panic)));
        assert!(
            warns(None),
            "a severity that can't be read counts as a warning"
        );
        for quiet in [
            Severity::Notice,
            Severity::Debug,
            Severity::Info,
            Severity::Log,
        ] {
            assert!(!warns(Some(&quiet)), "{quiet:?}");
        }
    }

    #[test]
    fn a_writes_row_gives_stored_conflict_or_bad_checksum() {
        assert_eq!(written(Some("t".into()), Some(true)), stored());
        assert_eq!(written(None, Some(true)), Response::Conflict);
        let bad = written(None, Some(false));
        assert!(
            matches!(&bad, Response::Failed(why) if why.contains("BadDigest")),
            "{bad:?}"
        );
        assert!(matches!(written(None, None), Response::Failed(_)));
    }

    #[test]
    fn a_page_holds_a_thousand_keys_and_names_the_next_only_when_more_follow() {
        let keys = |n: usize| (0..n).map(|i| format!("{i:05}")).collect::<Vec<_>>();
        assert_eq!(
            listed(keys(PAGE_KEYS)),
            Response::Listed {
                keys: keys(PAGE_KEYS),
                next: None
            }
        );
        assert_eq!(
            listed(keys(PAGE_KEYS + 1)),
            Response::Listed {
                keys: keys(PAGE_KEYS),
                next: Some("00999".into())
            }
        );
        assert_eq!(
            listed(vec![]),
            Response::Listed {
                keys: vec![],
                next: None
            }
        );
    }

    #[test]
    fn the_limit_is_two_seconds_plus_a_millisecond_for_each_four_kib() {
        let put = |n: usize| Operation::put("k", Condition::Absent, vec![0; n]);
        assert_eq!(limit_ms(&Operation::delete("k"), u64::MAX), 2_000);
        assert_eq!(limit_ms(&Operation::list("k", None), u64::MAX), 2_000);
        assert_eq!(limit_ms(&put(0), u64::MAX), 2_000);
        assert_eq!(limit_ms(&put(4 << 10), u64::MAX), 2_001);
        assert_eq!(limit_ms(&put(1 << 20), u64::MAX), 2_256);
        // A read gets time for the largest file: 240 MiB is about 63 s.
        assert_eq!(limit_ms(&Operation::get("k"), 240 << 20), 63_440);
        assert_eq!(limit_ms(&Operation::get("k"), DEFAULT_LARGEST_FILE), 67_536);
    }

    #[test]
    fn a_key_past_the_limit_is_refused_and_one_at_it_is_not() {
        let at = "k".repeat(KEY_BYTES);
        let past = "k".repeat(KEY_BYTES + 1);
        assert_eq!(too_long(&Operation::get(at.clone())), None);
        assert_eq!(
            too_long(&Operation::put(at, Condition::Absent, vec![])),
            None
        );
        assert!(too_long(&Operation::get(past.clone())).is_some());
        assert!(too_long(&Operation::delete(past.clone())).is_some());
        assert!(too_long(&Operation::put(past.clone(), Condition::Absent, vec![])).is_some());
        // Bytes, not characters: 513 two-byte characters are 1,026 bytes.
        assert!(too_long(&Operation::get("é".repeat(513))).is_some());
        assert_eq!(too_long(&Operation::list(past, None)), None);
    }
}
