//! What the store tests share: a store of their own on LocalStack or on Postgres, a wrapper around
//! each node's store that records and can sabotage each operation, the nodes and Docker's faults.
//!
//! Two recorders. [`Recorder`] wraps a node's [`ObjectStore`]: it sees operations and answers, not
//! bytes, so it works in front of any store. [`HttpRecorder`] is an HTTP proxy in front of an S3 client,
//! for the few tests that check what the S3 adapter makes of S3's own answers; those only mean
//! something on S3.
//!
//! Which store is read at build time, in the way `crates/s3/tests/real_s3.rs` reads its bucket, because
//! the determinism lints reject reading the environment at run time:
//!
//! - `TEMPERD_POSTGRES_URL`, set by `scripts/postgres_tests.py`: Postgres, with
//!   `TEMPERD_POSTGRES_CONTAINER` naming its container. Each test empties the one table first, since the
//!   runner runs the tests one at a time on one database.
//! - otherwise `TEMPERD_LOCALSTACK_ENDPOINT`, set by `scripts/localstack_tests.py`: a bucket of each
//!   test's own on LocalStack, with `TEMPERD_LOCALSTACK_CONTAINER` naming its container. Credentials are
//!   dummies.
//! - neither: every test does nothing.
//!
//! The store must be on loopback. A test whose question only S3 can answer prints
//! [`NOT_CARRIED_OVER`] and its reason on Postgres, and does nothing more. Those are:
//!
//! | Test | Reason |
//! | --- | --- |
//! | the six whose names say 409 or `conditional_request_conflict` | 409 is an answer only S3 gives. Postgres makes a second writer wait. |
//! | `errors_map_to_responses_with_one_attempt_each` | It checks what the S3 adapter makes of S3's own HTTP statuses. |
//! | `control_racing_writes_with_no_conditions_have_many_winners` | Its fault, a write with its condition taken off, can only be made below the store. |
//!
//! Three tests skip one check on Postgres and say so with `ONE CHECK NOT CARRIED OVER`: that a tag is
//! quoted (twice), and that a conditional write with a bad checksum hears Conflict rather than Failed.
//! Postgres and the simulated store check the checksum first. Two tests need Postgres and say so on
//! LocalStack with [`POSTGRES_ONLY`]: the kill test and its control.
//!
//! LocalStack imitates S3, and Postgres here is one server in a container with no replica. A pass here
//! does not show that AWS or a production Postgres behaves the same, and a time measured here says
//! nothing about real storage.
#![allow(dead_code)]
use aws_sdk_s3::config::{Builder as S3Config, Credentials, Region};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::future::Future;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};
use temper_sdk::determinism::time;
use temperd_execution::actor::{Actor, Ctx, Timer};
use temperd_execution::{Config, Message, Outcome, RefuseReason};
use temperd_messaging::SendError;
use temperd_messaging::retry::send_with_budget;
use temperd_messaging::router::Input as Routed;
use temperd_ownership::store::{Condition, ObjectStore, Operation, Response};
use temperd_ownership::{Now, Process};
use temperd_runtime::store_choice::{StoreChoice, open_store};
use temperd_runtime::{Event, MessagingOptions, Options, Runtime, Threads, Tls, spawn};
use temperd_s3::Bucket;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::{Builder, Handle, Runtime as Tokio};
use tokio::sync::{oneshot, watch};

pub const ENDPOINT: Option<&str> = option_env!("TEMPERD_LOCALSTACK_ENDPOINT");
pub const LOCALSTACK_CONTAINER: Option<&str> = option_env!("TEMPERD_LOCALSTACK_CONTAINER");
pub const POSTGRES_URL: Option<&str> = option_env!("TEMPERD_POSTGRES_URL");
pub const POSTGRES_CONTAINER: Option<&str> = option_env!("TEMPERD_POSTGRES_CONTAINER");
/// B's runner: a shell command prefix taking `pause`, `resume`, `stop` or `restart`.
pub const POSTGRES_CTL: Option<&str> = option_env!("TEMPERD_POSTGRES_CTL");

/// What a test prints on LocalStack when it needs Postgres.
pub const POSTGRES_ONLY: &str = "POSTGRES ONLY, nothing run on LocalStack:";

/// False on S3, after saying that this test needs Postgres and why: the caller then returns.
pub fn postgres_only(why: &str) -> bool {
    if kind() == Some(Kind::S3) {
        println!("{POSTGRES_ONLY} {why}");
        return false;
    }
    kind().is_some()
}

/// What a test prints on Postgres when its question is one only S3 can answer.
pub const NOT_CARRIED_OVER: &str = "NOT CARRIED OVER to Postgres:";

/// Which store the tests were built for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    S3,
    Postgres,
}

/// False on Postgres, after saying that this test is not carried over and why: the caller then
/// returns. True on S3, and with no store at all, where the test does nothing anyway.
pub fn s3_only(why: &str) -> bool {
    if kind() == Some(Kind::Postgres) {
        println!("{NOT_CARRIED_OVER} {why}");
        return false;
    }
    true
}

/// The container the store runs in, if one was named at build time.
pub fn container_name() -> Option<&'static str> {
    match kind() {
        Some(Kind::Postgres) => POSTGRES_CONTAINER,
        _ => LOCALSTACK_CONTAINER,
    }
}

pub fn kind() -> Option<Kind> {
    if POSTGRES_URL.is_some() {
        Some(Kind::Postgres)
    } else if ENDPOINT.is_some() {
        Some(Kind::S3)
    } else {
        None
    }
}

/// Long enough for a node to answer through its threads and a Python server on a shared machine.
pub const ANSWER: Duration = Duration::from_secs(90);

pub fn now_ms() -> u128 {
    time::monotonic().as_millis()
}

/// Wait on a channel nothing will send on.
pub fn spin(how_long: Duration) {
    let (_keep, never) = std::sync::mpsc::channel::<()>();
    let _ = never.recv_timeout(how_long);
}

/// A byte stream that does not compress. Change files stay about this large.
pub fn noise(seed: u64, bytes: usize) -> Vec<u8> {
    let mut word = seed | 1;
    let mut out = Vec::with_capacity(bytes + 8);
    while out.len() < bytes {
        word ^= word << 13;
        word ^= word >> 7;
        word ^= word << 17;
        out.extend_from_slice(&word.to_le_bytes());
    }
    out.truncate(bytes);
    out
}

// ---- The HTTP proxy, for the S3 adapter's own tests ----

/// One request a node made, as the proxy saw it.
#[derive(Clone, Debug)]
pub struct Logged {
    /// Which client: a node's number.
    pub client: u64,
    /// When its head arrived, in milliseconds on the monotonic clock.
    pub at_ms: u128,
    /// How long until the response's head came back, or `None` if it never did.
    pub took_ms: Option<u128>,
    pub method: String,
    /// The object's key, decoded once as a server would, with no bucket.
    pub key: String,
    pub query: String,
    /// The status of the answer, or for the store wrapper, the status S3 gives for the answer the store
    /// gave: 200, 204, 404, 409, 412, or 500 for `Failed`.
    pub status: Option<u16>,
    /// The store carried the operation out, and the node heard a failure instead of its answer.
    pub lost: bool,
}

/// What the proxy does to requests that match.
#[derive(Clone, Debug, Default)]
pub struct Rules {
    /// A request whose `METHOD key` contains one of these waits until it is lifted.
    pub hold: Vec<String>,
    /// A request whose `METHOD key` contains this gets this status and S3 error, without reaching the
    /// server. The count says how many more to answer so. Zero leaves the rule in place doing nothing.
    pub fail: Vec<Failure>,
    /// Remove `If-Match` and `If-None-Match`, as a store that ignores conditions would. The HTTP proxy
    /// only: an [`Operation`] has no write without a condition.
    pub strip_conditions: bool,
    /// The store wrapper only. An operation whose `METHOD key` contains this is carried out, and the
    /// node hears `Failed` in place of the store's answer. The count says how many more to treat so.
    pub lose_answer: Vec<Lose>,
}
#[derive(Clone, Debug)]
pub struct Lose {
    pub matches: String,
    pub left: u64,
}
#[derive(Clone, Debug)]
pub struct Failure {
    pub matches: String,
    pub status: u16,
    pub code: String,
    pub left: u64,
}

/// A proxy for one client, which forwards bytes unchanged unless a rule says otherwise. It keeps a
/// connection to the server for each connection from the client, so connection reuse stays as it is.
#[derive(Clone)]
pub struct HttpRecorder {
    pub address: SocketAddr,
    client: u64,
    upstream: SocketAddr,
    log: Arc<Mutex<Vec<Logged>>>,
    rules: Arc<Mutex<Rules>>,
    changed: watch::Sender<u64>,
    cut: watch::Sender<u64>,
    down: Arc<AtomicBool>,
}
impl HttpRecorder {
    fn start(on: &Handle, client: u64, upstream: SocketAddr, log: Arc<Mutex<Vec<Logged>>>) -> Self {
        let std = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        std.set_nonblocking(true).unwrap();
        let address = std.local_addr().unwrap();
        let this = Self {
            address,
            client,
            upstream,
            log,
            rules: Arc::default(),
            changed: watch::channel(0).0,
            cut: watch::channel(0).0,
            down: Arc::default(),
        };
        let run = this.clone();
        let handle = on.clone();
        spawn::task(on, async move {
            let listener = TcpListener::from_std(std).unwrap();
            loop {
                let Ok((client, _)) = listener.accept().await else {
                    return;
                };
                let _ = client.set_nodelay(true);
                let this = run.clone();
                spawn::task(&handle, async move {
                    let mut cutting = this.cut.subscribe();
                    tokio::select! {
                        _ = cutting.changed() => {}
                        () = this.carry(client) => {}
                    }
                });
            }
        });
        this
    }
    pub fn set_rules(&self, change: impl FnOnce(&mut Rules)) {
        change(&mut self.rules.lock().unwrap());
        self.changed.send_modify(|c| *c += 1);
    }
    /// Hold requests that match until `lift`.
    pub fn hold(&self, what: &str) {
        self.set_rules(|r| r.hold.push(what.to_owned()));
    }
    pub fn lift(&self) {
        self.set_rules(|r| r.hold.clear());
    }
    /// Close every connection open now, and refuse new ones while `down`.
    pub fn cut(&self) {
        self.cut.send_modify(|c| *c += 1);
    }
    /// Connections that arrive now close at once: the sender hears a connection failure.
    pub fn set_down(&self, down: bool) {
        self.down.store(down, Ordering::SeqCst);
        if down {
            self.cut();
        }
    }
    async fn carry(self, mut client: TcpStream) {
        if self.down.load(Ordering::SeqCst) {
            return;
        }
        let Ok(mut server) = TcpStream::connect(self.upstream).await else {
            return;
        };
        let _ = server.set_nodelay(true);
        let (mut client_read, mut client_write) = client.split();
        let (mut server_read, mut server_write) = server.split();
        let mut from_client = vec![];
        let mut from_server = vec![];
        loop {
            let Some(head_end) = read_head(&mut client_read, &mut from_client).await else {
                return;
            };
            let at_ms = now_ms();
            let head = String::from_utf8_lossy(&from_client[..head_end]).into_owned();
            let mut lines = head.split("\r\n");
            let mut first = lines.next().unwrap_or("").split(' ');
            let method = first.next().unwrap_or("").to_owned();
            let target = first.next().unwrap_or("").to_owned();
            let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
            // After the bucket's name, as a path-style request has it.
            let key = decode(
                path.trim_start_matches('/')
                    .split_once('/')
                    .map_or("", |p| p.1),
            );
            let body_bytes = header(&head, "content-length")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            let index = {
                let mut log = self.log.lock().unwrap();
                log.push(Logged {
                    client: self.client,
                    at_ms,
                    took_ms: None,
                    method: method.clone(),
                    key: key.clone(),
                    query: query.to_owned(),
                    status: None,
                    lost: false,
                });
                log.len() - 1
            };
            let named = format!("{method} {key}");
            self.wait_while_held(&named).await;
            let rest = from_client.split_off(head_end);
            if let Some(failure) = self.failure_for(&named) {
                from_client = rest;
                if !drain(&mut client_read, &mut from_client, body_bytes).await {
                    return;
                }
                let body = format!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Error><Code>{0}</Code><Message>{0}</Message></Error>",
                    failure.code
                );
                let answer = format!(
                    "HTTP/1.1 {} {}\r\nContent-Type: application/xml\r\nContent-Length: {}\r\n\r\n{body}",
                    failure.status,
                    failure.code,
                    body.len()
                );
                if client_write.write_all(answer.as_bytes()).await.is_err() {
                    return;
                }
                self.note(index, at_ms, failure.status);
                continue;
            }
            let forward = self.rewrite(&head);
            if server_write.write_all(forward.as_bytes()).await.is_err() {
                return;
            }
            let mut pending = rest;
            let sent = pump(
                &mut client_read,
                &mut server_write,
                &mut pending,
                body_bytes,
            );
            let answered = relay_response(
                &mut server_read,
                &mut client_write,
                &mut from_server,
                method == "HEAD",
                &self.log,
                index,
                at_ms,
            );
            let (sent, answered) = tokio::join!(sent, answered);
            if !sent || !answered {
                return;
            }
            from_client = pending;
        }
    }
    fn note(&self, index: usize, at_ms: u128, status: u16) {
        note(&self.log, index, at_ms, status, false);
    }
    fn failure_for(&self, named: &str) -> Option<Failure> {
        let mut rules = self.rules.lock().unwrap();
        let rule = rules
            .fail
            .iter_mut()
            .find(|f| f.left > 0 && named.contains(&f.matches))?;
        rule.left -= 1;
        Some(rule.clone())
    }
    async fn wait_while_held(&self, named: &str) {
        let mut changes = self.changed.subscribe();
        while self
            .rules
            .lock()
            .unwrap()
            .hold
            .iter()
            .any(|h| named.contains(h))
        {
            if changes.changed().await.is_err() {
                return;
            }
        }
    }
    fn rewrite(&self, head: &str) -> String {
        if !self.rules.lock().unwrap().strip_conditions {
            return head.to_owned();
        }
        head.split_inclusive("\r\n")
            .filter(|line| {
                let lower = line.to_ascii_lowercase();
                !lower.starts_with("if-match:") && !lower.starts_with("if-none-match:")
            })
            .collect()
    }
}

// ---- The store wrapper ----

/// How the log names an operation: as the S3 request it stands for, so that one log reads the same
/// whichever store is under it. A listing is a `GET` of the bucket with its prefix in the query.
fn describe(op: &Operation) -> (String, String, String) {
    match op {
        Operation::Get { key } => ("GET".into(), key.clone(), String::new()),
        Operation::Put { key, .. } => ("PUT".into(), key.clone(), String::new()),
        Operation::Delete { key } => ("DELETE".into(), key.clone(), String::new()),
        Operation::List { prefix, token } => {
            let mut query = format!("list-type=2&prefix={prefix}");
            if let Some(token) = token {
                query.push_str(&format!("&continuation-token={token}"));
            }
            ("GET".into(), String::new(), query)
        }
    }
}

/// The status S3 gives for this answer.
pub fn status_of(response: &Response) -> u16 {
    match response {
        Response::Found { .. } | Response::Stored { .. } | Response::Listed { .. } => 200,
        Response::Deleted => 204,
        Response::Missing => 404,
        Response::Conflict => 412,
        Response::Contended => 409,
        Response::Failed(_) => 500,
        Response::Refused(_) => 403,
    }
}

/// What a node hears for an injected failure: what the S3 adapter makes of that status, without the
/// operation reaching the store.
fn injected(failure: &Failure) -> Response {
    match failure.status {
        409 => Response::Contended,
        412 => Response::Conflict,
        _ => Response::Failed(format!("injected {} {}", failure.status, failure.code)),
    }
}

/// A wrapper around one node's store, which passes each operation on unchanged unless a rule says
/// otherwise. It does what the HTTP proxy did, one level up:
///
/// - `hold`: an operation waits before it reaches the store, and goes on when lifted.
/// - `fail`: an operation gets an answer without reaching the store.
/// - `lose_answer`: an operation is carried out, and the node hears `Failed`.
/// - `cut`: operations in flight are carried out, and the node hears `Failed` at once; held ones never
///   reach the store. `set_down` also fails each new one without reaching the store.
#[derive(Clone)]
pub struct Recorder {
    client: u64,
    inner: Arc<dyn ObjectStore>,
    /// Where an operation in flight runs, so that it finishes after a cut, as a request that reached a
    /// server does.
    on: Handle,
    log: Arc<Mutex<Vec<Logged>>>,
    rules: Arc<Mutex<Rules>>,
    changed: watch::Sender<u64>,
    cut: watch::Sender<u64>,
    down: Arc<AtomicBool>,
}
impl Recorder {
    pub fn wrap(
        on: &Handle,
        client: u64,
        inner: Arc<dyn ObjectStore>,
        log: Arc<Mutex<Vec<Logged>>>,
    ) -> Self {
        Self {
            client,
            inner,
            on: on.clone(),
            log,
            rules: Arc::default(),
            changed: watch::channel(0).0,
            cut: watch::channel(0).0,
            down: Arc::default(),
        }
    }
    pub fn set_rules(&self, change: impl FnOnce(&mut Rules)) {
        change(&mut self.rules.lock().unwrap());
        self.changed.send_modify(|c| *c += 1);
    }
    /// Hold operations that match until `lift`.
    pub fn hold(&self, what: &str) {
        self.set_rules(|r| r.hold.push(what.to_owned()));
    }
    pub fn lift(&self) {
        self.set_rules(|r| r.hold.clear());
    }
    /// Every operation in flight now hears `Failed`. Those already passed on still happen.
    pub fn cut(&self) {
        self.cut.send_modify(|c| *c += 1);
    }
    /// While down, a new operation hears `Failed` and never reaches the store.
    pub fn set_down(&self, down: bool) {
        self.down.store(down, Ordering::SeqCst);
        if down {
            self.cut();
        }
    }
    fn note(&self, index: usize, at_ms: u128, status: u16, lost: bool) {
        note(&self.log, index, at_ms, status, lost);
    }
    fn failure_for(&self, named: &str) -> Option<Failure> {
        let mut rules = self.rules.lock().unwrap();
        let rule = rules
            .fail
            .iter_mut()
            .find(|f| f.left > 0 && named.contains(&f.matches))?;
        rule.left -= 1;
        Some(rule.clone())
    }
    fn loses_answer(&self, named: &str) -> bool {
        let mut rules = self.rules.lock().unwrap();
        let Some(rule) = rules
            .lose_answer
            .iter_mut()
            .find(|l| l.left > 0 && named.contains(&l.matches))
        else {
            return false;
        };
        rule.left -= 1;
        true
    }
    fn held(&self, named: &str) -> bool {
        self.rules
            .lock()
            .unwrap()
            .hold
            .iter()
            .any(|h| named.contains(h))
    }
    async fn carry(&self, op: Operation) -> Response {
        let at_ms = now_ms();
        let (method, key, query) = describe(&op);
        let named = format!("{method} {key}");
        let index = {
            let mut log = self.log.lock().unwrap();
            log.push(Logged {
                client: self.client,
                at_ms,
                took_ms: None,
                method,
                key,
                query,
                status: None,
                lost: false,
            });
            log.len() - 1
        };
        if self.down.load(Ordering::SeqCst) {
            return Response::Failed("the store wrapper is down".into());
        }
        let mut cutting = self.cut.subscribe();
        let mut changes = self.changed.subscribe();
        while self.held(&named) {
            tokio::select! {
                _ = cutting.changed() => return Response::Failed("cut while held".into()),
                changed = changes.changed() => if changed.is_err() {
                    return Response::Failed("the store wrapper went away".into());
                },
            }
        }
        if self.down.load(Ordering::SeqCst) {
            return Response::Failed("the store wrapper is down".into());
        }
        if let Some(failure) = self.failure_for(&named) {
            self.note(index, at_ms, failure.status, false);
            return injected(&failure);
        }
        let lose = self.loses_answer(&named);
        let (send, answer) = oneshot::channel();
        let inner = self.inner.clone();
        let log = self.log.clone();
        spawn::task(&self.on, async move {
            let response = inner.execute(&op).await;
            note(&log, index, at_ms, status_of(&response), lose);
            let _ = send.send(response);
        });
        tokio::select! {
            _ = cutting.changed() => {
                self.log.lock().unwrap()[index].lost = true;
                Response::Failed("cut in flight".into())
            }
            response = answer => match response {
                Ok(_) if lose => Response::Failed("the answer was lost".into()),
                Ok(response) => response,
                Err(_) => Response::Failed("the store task ended with no answer".into()),
            },
        }
    }
}
impl std::fmt::Debug for Recorder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Recorder({})", self.client)
    }
}
impl ObjectStore for Recorder {
    fn execute<'a>(
        &'a self,
        op: &'a Operation,
    ) -> Pin<Box<dyn Future<Output = Response> + Send + 'a>> {
        Box::pin(self.carry(op.clone()))
    }
}

fn note(log: &Mutex<Vec<Logged>>, index: usize, at_ms: u128, status: u16, lost: bool) {
    let mut log = log.lock().unwrap();
    log[index].took_ms = Some(now_ms() - at_ms);
    log[index].status = Some(status);
    log[index].lost |= lost;
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.split("\r\n").skip(1).find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

fn decode(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(v) = u8::from_str_radix(&path[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Read up to the end of a head. Returns its length, with the blank line.
async fn read_head(from: &mut (impl AsyncRead + Unpin), buffer: &mut Vec<u8>) -> Option<usize> {
    loop {
        if let Some(at) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            return Some(at + 4);
        }
        let mut chunk = [0; 16 * 1024];
        let read = from.read(&mut chunk).await.ok()?;
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
}

async fn drain(from: &mut (impl AsyncRead + Unpin), buffer: &mut Vec<u8>, bytes: u64) -> bool {
    let mut left = bytes;
    let held = (buffer.len() as u64).min(left);
    buffer.drain(..usize::try_from(held).unwrap());
    left -= held;
    let mut chunk = vec![0; 64 * 1024];
    while left > 0 {
        let Ok(read) = from.read(&mut chunk).await else {
            return false;
        };
        if read == 0 {
            return false;
        }
        left = left.saturating_sub(read as u64);
    }
    true
}

/// Move this many bytes, starting with what has been read already. What follows stays in `pending`.
async fn pump(
    from: &mut (impl AsyncRead + Unpin),
    to: &mut (impl AsyncWrite + Unpin),
    pending: &mut Vec<u8>,
    bytes: u64,
) -> bool {
    let mut left = bytes;
    let held = usize::try_from((pending.len() as u64).min(left)).unwrap();
    if to.write_all(&pending[..held]).await.is_err() {
        return false;
    }
    pending.drain(..held);
    left -= held as u64;
    let mut chunk = vec![0; 256 * 1024];
    while left > 0 {
        let most = usize::try_from(left.min(chunk.len() as u64)).unwrap();
        let Ok(read) = from.read(&mut chunk[..most]).await else {
            return false;
        };
        if read == 0 {
            return false;
        }
        if to.write_all(&chunk[..read]).await.is_err() {
            return false;
        }
        left -= read as u64;
    }
    true
}

/// Move one response, and write down its status when its head arrives.
async fn relay_response(
    server: &mut (impl AsyncRead + Unpin),
    client: &mut (impl AsyncWrite + Unpin),
    buffer: &mut Vec<u8>,
    head_only: bool,
    log: &Mutex<Vec<Logged>>,
    index: usize,
    at_ms: u128,
) -> bool {
    loop {
        let Some(end) = read_head(server, buffer).await else {
            return false;
        };
        let head = String::from_utf8_lossy(&buffer[..end]).into_owned();
        let status: u16 = head
            .split(' ')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        if client.write_all(&buffer[..end]).await.is_err() {
            return false;
        }
        buffer.drain(..end);
        if status == 100 {
            continue;
        }
        {
            let mut log = log.lock().unwrap();
            log[index].took_ms = Some(now_ms() - at_ms);
            log[index].status = Some(status);
        }
        if head_only || status == 204 || status == 304 {
            return true;
        }
        if header(&head, "transfer-encoding").is_some_and(|v| v.contains("chunked")) {
            return relay_chunks(server, client, buffer).await;
        }
        let Some(length) = header(&head, "content-length").and_then(|v| v.parse().ok()) else {
            // Delimited by the end of the connection.
            let _ = tokio::io::copy(server, client).await;
            return false;
        };
        return pump(server, client, buffer, length).await;
    }
}

async fn relay_chunks(
    server: &mut (impl AsyncRead + Unpin),
    client: &mut (impl AsyncWrite + Unpin),
    buffer: &mut Vec<u8>,
) -> bool {
    loop {
        let line_end = loop {
            if let Some(at) = buffer.windows(2).position(|w| w == b"\r\n") {
                break at + 2;
            }
            let mut chunk = [0; 4096];
            match server.read(&mut chunk).await {
                Ok(0) | Err(_) => return false,
                Ok(read) => buffer.extend_from_slice(&chunk[..read]),
            }
        };
        let line = String::from_utf8_lossy(&buffer[..line_end - 2]).into_owned();
        let size =
            u64::from_str_radix(line.split(';').next().unwrap_or("").trim(), 16).unwrap_or(0);
        if client.write_all(&buffer[..line_end]).await.is_err() {
            return false;
        }
        buffer.drain(..line_end);
        if !pump(server, client, buffer, size + 2).await {
            return false;
        }
        if size == 0 {
            return true;
        }
    }
}

// ---- The bucket ----

/// A store of its own for one test: a bucket on LocalStack, or the emptied table on Postgres.
pub struct Cloud {
    /// The bucket's name, or on Postgres a name for this test's run. Names files too.
    pub bucket: String,
    /// LocalStack's endpoint, or the Postgres URL.
    upstream: String,
    pub kind: Kind,
    pub threads: Tokio,
    admin: Arc<dyn ObjectStore>,
    log: Arc<Mutex<Vec<Logged>>>,
}

/// A Postgres store on this URL at the default commit setting, built as a node built from the flags
/// `--store postgres --postgres-url URL` is: E's parsing and E's `open_store`, which creates the table
/// if it is missing.
pub fn postgres_store(url: &str) -> Arc<dyn ObjectStore> {
    let choice = StoreChoice::from_flags(Some("postgres"), Some(url), None).unwrap();
    open_store(&choice, || {
        unreachable!("a Postgres choice builds no S3 bucket")
    })
    .unwrap()
}

/// A Postgres store that opens no connection until asked, for a database that may not be there.
pub fn postgres_store_unchecked(url: &str) -> Arc<dyn ObjectStore> {
    Arc::new(
        temperd_postgres::PostgresStore::new(url, temperd_postgres::Commit::default()).unwrap(),
    )
}

fn adapter(name: &str, endpoint: &str) -> Bucket {
    let config = S3Config::new()
        .region(Region::new("us-east-1"))
        .credentials_provider(Credentials::new("test", "test", None, None, "dummy"));
    Bucket::new(config, name, Some(endpoint))
}

impl Cloud {
    /// Whether a store was named at build time, so that tests run.
    pub fn configured() -> bool {
        kind().is_some()
    }
    /// `None`, and the test does nothing, when no store was named at build time.
    pub fn new(test: &str) -> Option<Self> {
        let Some(kind) = kind() else {
            println!(
                "skipped: neither TEMPERD_POSTGRES_URL nor TEMPERD_LOCALSTACK_ENDPOINT was set at build time"
            );
            return None;
        };
        let threads = Builder::new_multi_thread()
            .worker_threads(4)
            .thread_name("store-wrapper")
            .enable_all()
            .build()
            .unwrap();
        let wall = time::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let short: String = test
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(30)
            .collect();
        let bucket = format!("t-{}-{wall}", short.to_ascii_lowercase());
        if kind == Kind::Postgres {
            return Some(Self::on_postgres(bucket, threads));
        }
        let endpoint = ENDPOINT.unwrap();
        assert!(
            endpoint.starts_with("http://127.0.0.1:") || endpoint.starts_with("http://localhost:"),
            "these tests only ever talk to a local endpoint, not {endpoint}"
        );
        // Create the bucket with the SDK.
        let config = S3Config::new()
            .behavior_version_latest()
            .region(Region::new("us-east-1"))
            .credentials_provider(Credentials::new("test", "test", None, None, "dummy"))
            .force_path_style(true)
            .endpoint_url(endpoint);
        let client = aws_sdk_s3::Client::from_conf(config.build());
        threads
            .block_on(client.create_bucket().bucket(&bucket).send())
            .expect("could not create a bucket on LocalStack");
        let admin = Arc::new(adapter(&bucket, endpoint));
        Some(Self {
            bucket,
            upstream: endpoint.to_owned(),
            kind,
            threads,
            admin,
            log: Arc::default(),
        })
    }
    /// The one table, created if missing through C's call and emptied through the store itself.
    fn on_postgres(name: String, threads: Tokio) -> Self {
        let url = POSTGRES_URL.unwrap();
        assert!(
            url.contains("@127.0.0.1:") || url.contains("@localhost:"),
            "these tests only ever talk to a local database, not {url}"
        );
        let cloud = Self {
            bucket: name,
            upstream: url.to_owned(),
            kind: Kind::Postgres,
            threads,
            admin: postgres_store(url),
            log: Arc::default(),
        };
        let left = cloud.keys("");
        for key in &left {
            // A delete of a large object can take longer than the store's 2 s limit, and then it is
            // answered Failed while Postgres goes on and finishes it. Ask again until it says Deleted.
            let mut tries = 0;
            loop {
                tries += 1;
                match cloud.execute(&Operation::delete(key)) {
                    Response::Deleted => break,
                    other => {
                        println!("emptying: a delete of {key} answered {other:?}, try {tries}");
                        assert!(tries < 30, "{key} would not delete");
                        spin(Duration::from_secs(1));
                    }
                }
            }
        }
        assert_eq!(
            cloud.keys(""),
            Vec::<String>::new(),
            "the table did not empty"
        );
        println!("emptied the objects table of {} keys", left.len());
        cloud
    }

    fn upstream_address(&self) -> SocketAddr {
        let host = self
            .upstream
            .trim_start_matches("http://")
            .replace("localhost", "127.0.0.1");
        host.trim_end_matches('/').parse().unwrap()
    }
    /// An HTTP proxy for one S3 client, with the client that goes through it. For the tests of the S3
    /// adapter itself.
    pub fn client(&self, client: u64) -> (Bucket, HttpRecorder) {
        assert_eq!(self.kind, Kind::S3, "an HTTP proxy is for S3 only");
        let recorder = HttpRecorder::start(
            self.threads.handle(),
            client,
            self.upstream_address(),
            self.log.clone(),
        );
        let url = format!("http://{}", recorder.address);
        (adapter(&self.bucket, &url), recorder)
    }
    /// A node's store, behind a wrapper that records and can sabotage each operation.
    pub fn store(&self, client: u64) -> Recorder {
        Recorder::wrap(
            self.threads.handle(),
            client,
            self.direct(),
            self.log.clone(),
        )
    }
    /// A client of its own with nothing between it and the store.
    pub fn direct(&self) -> Arc<dyn ObjectStore> {
        match self.kind {
            Kind::S3 => Arc::new(adapter(&self.bucket, &self.upstream)),
            // Not through `open_store`: this is also called while the store is paused or down.
            Kind::Postgres => postgres_store_unchecked(&self.upstream),
        }
    }
    /// The S3 client with nothing between it and LocalStack.
    pub fn direct_bucket(&self) -> Bucket {
        assert_eq!(self.kind, Kind::S3);
        adapter(&self.bucket, &self.upstream)
    }
    pub fn endpoint(&self) -> &str {
        &self.upstream
    }
    pub fn execute(&self, op: &Operation) -> Response {
        self.threads.block_on(self.admin.execute(op))
    }
    pub fn get(&self, key: &str) -> Response {
        self.execute(&Operation::get(key))
    }
    pub fn found(&self, key: &str) -> Option<(String, Vec<u8>)> {
        match self.get(key) {
            Response::Found { etag, bytes } => Some((etag, bytes)),
            Response::Missing => None,
            other => panic!("GET {key}: {other:?}"),
        }
    }
    /// Every key under this prefix, across pages.
    pub fn keys(&self, prefix: &str) -> Vec<String> {
        let mut keys = vec![];
        let mut token = None;
        loop {
            match self.execute(&Operation::list(prefix, token.take())) {
                Response::Listed { keys: page, next } => {
                    keys.extend(page);
                    if next.is_none() {
                        return keys;
                    }
                    token = next;
                }
                other => panic!("LIST {prefix}: {other:?}"),
            }
        }
    }
    pub fn log(&self) -> Vec<Logged> {
        self.log.lock().unwrap().clone()
    }
    /// The longest gap between one node's answered lease writes in this window, in milliseconds.
    pub fn longest_renewal_gap(&self, node: u64, from_ms: u128, to_ms: u128) -> u128 {
        let key = format!("nodes/{node}.json");
        let mut last = from_ms;
        let mut longest = 0;
        for r in self.log() {
            if r.method == "PUT" && r.key == key && r.at_ms >= from_ms && r.at_ms <= to_ms {
                longest = longest.max(r.at_ms - last);
                last = r.at_ms;
            }
        }
        longest.max(to_ms.saturating_sub(last))
    }
    /// Requests that match, with how long the slowest took.
    pub fn count(&self, method: &str, key_contains: &str) -> usize {
        self.log()
            .iter()
            .filter(|r| r.method == method && r.key.contains(key_contains))
            .count()
    }
}

/// A scratch directory that goes away with the test.
pub struct Dir(pub PathBuf);
impl Dir {
    pub fn new(name: &str) -> Self {
        // By the wall clock: the monotonic clock's origin is its first read in the process, so copies
        // started together read nearly the same small number, and would share a directory.
        let wall = time::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("temperd-localstack-{wall}-{name}"));
        fs::create_dir_all(&dir).unwrap();
        println!("scratch directory {}", dir.display());
        Self(dir)
    }
    pub fn path(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().to_owned()
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// ---- The actor ----

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Ask {
    Put {
        key: String,
        value: Vec<u8>,
    },
    Get {
        key: String,
    },
    /// Write, then return an error.
    WriteThenFail {
        key: String,
    },
    /// Write, then panic.
    WriteThenPanic {
        key: String,
    },
    /// Write, then wait until cancelled.
    WriteThenHang {
        key: String,
    },
    /// Write, and send a message that leaves with this handler's changes.
    PutAndSend {
        key: String,
        to: String,
        id: u64,
    },
    /// How many times this instance's actor has been built in this process.
    Builds,
    /// Write this many bytes that do not compress, in a transaction of 1 MiB values.
    PutNoise {
        key: String,
        bytes: usize,
        seed: u64,
    },
    /// Set a timer this far ahead. When it fires, it sends message `id` to `to`.
    SetTimer {
        after_ms: u64,
        to: String,
        id: u64,
    },
    /// Note that this message ran, in this process and in the actor's table.
    Run {
        id: u64,
    },
    /// Note that this message ran, in this process alone.
    Note {
        id: u64,
    },
    /// Send a message that runs `Run` on another actor, once this handler's changes are safe.
    SendOn {
        to: String,
        id: u64,
    },
    /// Every start the table holds, as JSON.
    Table,
}

pub fn put(key: impl Into<String>, value: &[u8]) -> Ask {
    Ask::Put {
        key: key.into(),
        value: value.to_vec(),
    }
}

/// Handlers started, by message, counted in memory. All the nodes share this process.
pub static STARTS: Mutex<BTreeMap<u64, u64>> = Mutex::new(BTreeMap::new());
static BUILDS: AtomicU64 = AtomicU64::new(0);

pub fn starts(id: u64) -> u64 {
    STARTS.lock().unwrap().get(&id).copied().unwrap_or(0)
}
fn note_start(id: u64) {
    *STARTS.lock().unwrap().entry(id).or_insert(0) += 1;
}

#[derive(Debug)]
pub struct Kv {
    build: u64,
}
impl Actor for Kv {
    type Given = ();
    async fn activate(_given: &(), ctx: &mut Ctx) -> Result<Self, String> {
        // A first load finds no tables, and `get` copes with that.
        ctx.get(b"hook")?;
        Ok(Self {
            build: BUILDS.fetch_add(1, Ordering::SeqCst) + 1,
        })
    }
    async fn handle(&mut self, _: &(), message: Vec<u8>, ctx: &mut Ctx) -> Result<Vec<u8>, String> {
        let ask: Ask = serde_json::from_slice(&message).map_err(|e| e.to_string())?;
        match ask {
            Ask::Put { key, value } => ctx.put(key.as_bytes(), &value)?,
            Ask::Get { key } => return Ok(ctx.get(key.as_bytes())?.unwrap_or_default()),
            Ask::WriteThenFail { key } => {
                ctx.put(key.as_bytes(), b"lost")?;
                return Err("this handler fails".into());
            }
            Ask::WriteThenPanic { key } => {
                ctx.put(key.as_bytes(), b"lost")?;
                panic!("this handler panics");
            }
            Ask::WriteThenHang { key } => {
                ctx.put(key.as_bytes(), b"lost")?;
                std::future::pending::<()>().await;
            }
            Ask::PutAndSend { key, to, id } => {
                ctx.put(key.as_bytes(), b"sent")?;
                let body = serde_json::to_vec(&Ask::Note { id }).map_err(|e| e.to_string())?;
                ctx.send(to, id, body)?;
            }
            Ask::Builds => return Ok(self.build.to_be_bytes().to_vec()),
            Ask::PutNoise { key, bytes, seed } => {
                let all = noise(seed, bytes);
                for (i, part) in all.chunks(1 << 20).enumerate() {
                    ctx.put(format!("{key}-{i}").as_bytes(), part)?;
                }
            }
            Ask::SetTimer { after_ms, to, id } => {
                let payload = serde_json::to_vec(&(to, id)).map_err(|e| e.to_string())?;
                ctx.set_timer("t", Now::sample().wall_ms + after_ms, &payload, 0)?;
            }
            Ask::Run { id } => {
                note_start(id);
                let key = format!("started/{id}");
                let runs = ctx
                    .get(key.as_bytes())?
                    .map_or(0, |v| u64::from_be_bytes(v.try_into().unwrap()));
                ctx.put(key.as_bytes(), &(runs + 1).to_be_bytes())?;
            }
            Ask::Note { id } => note_start(id),
            Ask::SendOn { to, id } => {
                let body = serde_json::to_vec(&Ask::Run { id }).map_err(|e| e.to_string())?;
                ctx.send(to, id, body)?;
            }
            Ask::Table => {
                let rows: Vec<(u64, u64)> = ctx
                    .list(b"started/")?
                    .into_iter()
                    .map(|(k, v)| {
                        let id = String::from_utf8(k).unwrap();
                        (
                            id["started/".len()..].parse().unwrap(),
                            u64::from_be_bytes(v.try_into().unwrap()),
                        )
                    })
                    .collect();
                return serde_json::to_vec(&rows).map_err(|e| e.to_string());
            }
        }
        Ok(vec![])
    }
    async fn on_timer(&mut self, _: &(), ctx: &mut Ctx, timer: Timer) -> Result<(), String> {
        let (to, id): (String, u64) =
            serde_json::from_slice(&timer.payload).map_err(|e| e.to_string())?;
        let body = serde_json::to_vec(&Ask::Note { id }).map_err(|e| e.to_string())?;
        ctx.send(to, id, body)?;
        Ok(())
    }
}

// ---- The nodes ----

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Reply(Outcome),
    Refused(RefuseReason),
}

pub fn options(node: u64, boot: u64, root: String) -> Options {
    Options {
        process: Process { node, boot },
        address: format!("node-{node}"),
        root,
        execution: Config::default(),
        storage: temperd_storage::Config::default(),
        threads: Threads::default(),
        record: false,
        shared: Arc::new(()),
    }
}

/// A running node, with or without Messaging, whose store goes through its own recorder.
pub struct Node {
    pub runtime: Option<Runtime<Kv>>,
    pub events: Receiver<Event>,
    pub answers: BTreeMap<u64, Answer>,
    pub delivered: Vec<(String, u64)>,
    pub ended: BTreeMap<u64, Result<Vec<u8>, SendError>>,
    pub handed_off: Vec<String>,
    /// When the node said it stopped, and why.
    pub stopped: Option<(u128, String)>,
    pub recorder: Recorder,
    next_id: u64,
    pub address: String,
    process_node: u64,
}
impl Node {
    fn around(mut runtime: Runtime<Kv>, recorder: Recorder, options: &Options) -> Self {
        let events = runtime.take_events().unwrap();
        Self {
            runtime: Some(runtime),
            events,
            answers: BTreeMap::new(),
            delivered: vec![],
            ended: BTreeMap::new(),
            handed_off: vec![],
            stopped: None,
            recorder,
            next_id: options.process.node * 1_000_000_000 + options.process.boot * 100_000_000,
            address: options.address.clone(),
            process_node: options.process.node,
        }
    }
    pub fn start(cloud: &Cloud, options: Options) -> Self {
        let recorder = cloud.store(options.process.node);
        let runtime = Runtime::start(options.clone(), recorder.clone()).unwrap();
        Self::around(runtime, recorder, &options)
    }
    /// A node with nothing between its client and LocalStack. Its recorder is there and unused.
    pub fn start_direct(cloud: &Cloud, options: Options) -> Self {
        let recorder = cloud.store(options.process.node);
        let runtime = Runtime::start(options.clone(), cloud.direct()).unwrap();
        Self::around(runtime, recorder, &options)
    }
    /// A node with Messaging. It listens on loopback and says so in its lease.
    pub fn start_with_messaging(cloud: &Cloud, mut options: Options, tls: Tls) -> Self {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        options.address = listener.local_addr().unwrap().to_string();
        let recorder = cloud.store(options.process.node);
        let runtime = Runtime::start_with_messaging(
            options.clone(),
            recorder.clone(),
            MessagingOptions::new(listener, tls),
        )
        .unwrap();
        Self::around(runtime, recorder, &options)
    }
    pub fn runtime(&self) -> &Runtime<Kv> {
        self.runtime.as_ref().expect("this node has been stopped")
    }
    fn take_event(&mut self, event: Event) {
        match event {
            Event::Reply { message, outcome } => {
                self.answers.insert(message, Answer::Reply(outcome));
            }
            Event::Refuse { message, reason } => {
                self.answers.insert(message, Answer::Refused(reason));
            }
            Event::Deliver { from: _, message } => {
                self.delivered.push((message.to, message.id));
            }
            Event::LeaseReady
            | Event::StartEnded { .. }
            | Event::StoreFailed { .. }
            | Event::Unloaded { .. }
            | Event::Confirmed { .. }
            | Event::Woke { .. } => {}
            Event::Stopped(reason) => {
                if self.stopped.is_none() {
                    self.stopped = Some((now_ms(), reason));
                }
            }
            Event::HandedOff(actor) => self.handed_off.push(actor),
            Event::Finished { call, result } => {
                self.ended.insert(call, result);
            }
            Event::DeliveryEnded {
                message, result, ..
            } => {
                self.ended.insert(message, result);
            }
        }
    }
    /// Wait while taking events.
    pub fn pause(&mut self, how_long: Duration) {
        let until = time::monotonic() + how_long;
        loop {
            let now = time::monotonic();
            if now >= until {
                return;
            }
            if let Ok(event) = self.events.recv_timeout(until - now) {
                self.take_event(event);
            }
        }
    }
    /// Take what has come in, for no longer than this: it returns at the first event, as the pump in
    /// `messaging.rs` does, which is what sets that test's rate.
    pub fn pump(&mut self, how_long: Duration) {
        if let Ok(event) = self.events.recv_timeout(how_long) {
            self.take_event(event);
        }
        while let Ok(event) = self.events.try_recv() {
            self.take_event(event);
        }
    }
    pub fn send_limited(&mut self, actor: &str, ask: &Ask, limit_ms: Option<u64>) -> u64 {
        self.next_id += 1;
        self.runtime().send(Message {
            id: self.next_id,
            actor: actor.to_owned(),
            body: serde_json::to_vec(ask).unwrap(),
            limit_ms,
            may_wait_for_room: true,
            known_owner: None,
            live: false,
        });
        self.next_id
    }
    pub fn send(&mut self, actor: &str, ask: &Ask) -> u64 {
        self.send_limited(actor, ask, None)
    }
    /// The answer to this message, if it comes in this long.
    pub fn answer_within(&mut self, id: u64, within: Duration) -> Option<Answer> {
        let deadline = time::monotonic() + within;
        loop {
            if let Some(answer) = self.answers.remove(&id) {
                return Some(answer);
            }
            if time::monotonic() >= deadline {
                return None;
            }
            if let Ok(event) = self.events.recv_timeout(Duration::from_millis(50)) {
                self.take_event(event);
            }
        }
    }
    pub fn answer(&mut self, id: u64) -> Answer {
        let stopped = self.answer_within(id, ANSWER);
        stopped.unwrap_or_else(|| panic!("no answer to {id}; node stopped: {:?}", self.stopped))
    }
    /// Keep asking until the actor takes the message.
    pub fn ask(&mut self, actor: &str, ask: &Ask) -> Outcome {
        let deadline = time::monotonic() + ANSWER;
        loop {
            let id = self.send(actor, ask);
            match self.answer(id) {
                Answer::Reply(outcome) => return outcome,
                Answer::Refused(reason) => {
                    assert!(
                        time::monotonic() < deadline,
                        "{actor} kept refusing: {reason:?}; node stopped: {:?}",
                        self.stopped
                    );
                    self.pause(Duration::from_millis(50));
                }
            }
        }
    }
    pub fn ok(&mut self, actor: &str, ask: &Ask) -> Vec<u8> {
        match self.ask(actor, ask) {
            Outcome::Ok(reply) => reply,
            other => panic!("{actor}: {other:?}"),
        }
    }
    pub fn get(&mut self, actor: &str, key: &str) -> Vec<u8> {
        self.ok(actor, &Ask::Get { key: key.into() })
    }
    /// Wait for the node's first lease: until then it refuses every message.
    pub fn wait_for_lease(&mut self) {
        // An actor of this node's own, since another node's would be refused as moved.
        let actor = format!("first-load-{}", self.process_node);
        self.ok(&actor, &Ask::Builds);
    }
    /// A planned handoff: each of these actors' last changes reach the bucket.
    pub fn shut_down(mut self, actors: &[String]) {
        self.runtime().shutdown();
        let deadline = time::monotonic() + ANSWER * 3;
        while !actors.iter().all(|a| self.handed_off.contains(a)) {
            assert!(
                time::monotonic() < deadline,
                "only {:?} of {actors:?} were handed off; stopped: {:?}",
                self.handed_off,
                self.stopped
            );
            if let Ok(event) = self.events.recv_timeout(Duration::from_millis(100)) {
                self.take_event(event);
            }
        }
        self.stop();
    }
    /// The core thread stops, with no goodbye to the bucket.
    pub fn stop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.stop();
        }
    }
    /// Wait for a fired timer's message.
    pub fn wait_for_delivery(&mut self, to: &str, id: u64, within: Duration) -> bool {
        let deadline = time::monotonic() + within;
        while !self.delivered.iter().any(|(t, i)| t == to && *i == id) {
            if time::monotonic() >= deadline {
                return false;
            }
            self.pause(Duration::from_millis(100));
        }
        true
    }

    // ---- Through Messaging ----

    /// A send with no budget, which ends with the first thing that happens to it.
    pub fn call(&mut self, actor: &str, ask: &Ask) -> u64 {
        self.next_id += 1;
        self.runtime().call(Routed::Send {
            call: self.next_id,
            actor: actor.to_owned(),
            body: serde_json::to_vec(ask).unwrap(),
            limit_ms: None,
            wait_ms: None,
            has_caller: true,
            retry_ms: None,
            live: false,
        });
        self.next_id
    }
    /// A send whose budget pays for what can clear up.
    pub fn call_with_budget(&mut self, actor: &str, ask: &Ask, budget_ms: u64) -> u64 {
        self.next_id += 1;
        self.runtime().call(send_with_budget(
            self.next_id,
            actor,
            serde_json::to_vec(ask).unwrap(),
            None,
            budget_ms,
            false,
        ));
        self.next_id
    }
    pub fn end_of(&mut self, id: u64) -> Result<Vec<u8>, SendError> {
        let deadline = time::monotonic() + ANSWER;
        loop {
            if let Some(result) = self.ended.remove(&id) {
                return result;
            }
            assert!(
                time::monotonic() < deadline,
                "send {id} has not ended; node stopped: {:?}",
                self.stopped
            );
            if let Ok(event) = self.events.recv_timeout(Duration::from_millis(50)) {
                self.take_event(event);
            }
        }
    }
    pub fn must(&mut self, actor: &str, ask: &Ask) -> Vec<u8> {
        let call = self.call_with_budget(actor, ask, 45_000);
        self.end_of(call)
            .unwrap_or_else(|e| panic!("{actor} {ask:?}: {e:?}"))
    }
    /// The rows of an actor's table.
    pub fn table(&mut self, actor: &str) -> BTreeMap<u64, u64> {
        let rows: Vec<(u64, u64)> = serde_json::from_slice(&self.must(actor, &Ask::Table)).unwrap();
        rows.into_iter().collect()
    }
}
impl Drop for Node {
    fn drop(&mut self) {
        self.stop();
    }
}

// ---- Docker's faults ----

fn docker(args: &[&str]) -> String {
    let out = Command::new("docker").args(args).output().unwrap();
    assert!(
        out.status.success(),
        "docker {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

pub fn container() -> &'static str {
    container_name().expect("the store's container must be named at build time")
}

/// One of B's calls on the Postgres container: `stop` kills it with no clean shutdown, `restart`
/// starts it and waits until it answers.
pub fn postgres_ctl(verb: &str) {
    let ctl = POSTGRES_CTL.expect("TEMPERD_POSTGRES_CTL must be set at build time");
    let out = Command::new("sh")
        .args(["-c", &format!("{ctl} {verb}")])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{ctl} {verb}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A `docker pause` that ends when this goes away, even if the test fails.
pub struct Paused;
impl Paused {
    pub fn start() -> Self {
        docker(&["pause", container()]);
        Self
    }
    pub fn end(self) {}
}
impl Drop for Paused {
    fn drop(&mut self) {
        let _ = Command::new("docker")
            .args(["unpause", container()])
            .output();
    }
}

/// The container off its network, so a connection fails or hangs. It comes back with `end`, or when
/// this goes away, with its data intact.
pub struct Unplugged {
    network: String,
}
impl Unplugged {
    pub fn start() -> Self {
        let network = docker(&[
            "inspect",
            container(),
            "--format",
            "{{range $k, $v := .NetworkSettings.Networks}}{{$k}}{{end}}",
        ]);
        docker(&["network", "disconnect", &network, container()]);
        Self { network }
    }
    pub fn end(self) {}
}
impl Drop for Unplugged {
    fn drop(&mut self) {
        let _ = Command::new("docker")
            .args(["network", "connect", &self.network, container()])
            .output();
    }
}

/// Any object's body, with its condition, for a test's own writes.
pub fn put_op(key: &str, condition: Condition, bytes: Vec<u8>) -> Operation {
    Operation::put(key, condition, bytes)
}
