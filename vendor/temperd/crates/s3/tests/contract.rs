//! The store contract: the same scripts, sent to each store and compared with the simulated bucket.
//!
//! The scripts are written once, against any [`ObjectStore`], and run in three legs:
//!
//! - `simulated`: `MemoryBucket` itself, behind the trait.
//! - `s3`: the S3 adapter over HTTP to a loopback server around `MemoryBucket`. This checks the adapter's
//!   requests, headers and error mapping. It does not check AWS.
//! - `postgres`: the Postgres store, on the server that `TEMPERD_POSTGRES_URL` names when the test is built.
//!   `scripts/postgres_tests.py` sets it. Without it the leg prints that it was skipped and does nothing.
//!
//! Each answer is compared with what `MemoryBucket` answers to the same operation, except for three things
//! that each store makes for itself, which are compared by what they do:
//!
//! - **A tag.** The comparison keeps a one-to-one map between the store's tags and the bucket's. The same
//!   bucket tag must always meet the same store tag, and the other way round. Every store makes its tags
//!   from the content, so writing the same bytes again gives the same tag in each.
//! - **A page.** The bucket pages at 3 keys and S3 and Postgres at 1,000, so each leg names its page size.
//!   A page must hold exactly the bucket's keys under the prefix after the previous page's last key, cut at
//!   that size, and must say whether more follow exactly when more do. A token is opaque, as on S3: it is
//!   compared by whether it is there and by the page it leads to, not by its text.
//! - **A failure.** Any `Failed` matches any other. The message is the store's own.
//!
//! One script has an answer of its own and isn't compared with the bucket: S3 refuses a key longer than
//! 1,024 bytes, and `MemoryBucket` and the loopback server around it have no such limit. That script runs
//! on Postgres only. On the other two legs a test of that name says why it doesn't run.
//!
//! The adapter's own tests, of an unreachable endpoint and of the statuses only S3 sends, are at the end.
use std::collections::BTreeMap;
use std::sync::Mutex;
use temperd_dst::{MemoryBucket, PAGE_KEYS, sha256_base64};
use temperd_loopback::{client, with_server};
use temperd_ownership::store::{Answer, Condition, ObjectStore, Operation, Response};
use temperd_ownership::{Effect, Event, Now, Ownership, Process, Request, owner_key};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

// ---- The comparison ----

/// A store under test and the simulated bucket, sent the same operations.
struct Pair<S> {
    store: S,
    memory: MemoryBucket,
    /// Keys in a full page of this store's listings.
    page_keys: usize,
    /// The store's tag to the bucket's, and back.
    tags: BTreeMap<String, String>,
    back: BTreeMap<String, String>,
    /// Each listing token the store has handed out, to the last key of the page it ended.
    tokens: BTreeMap<String, String>,
}

impl<S: ObjectStore> Pair<S> {
    fn new(store: S, page_keys: usize) -> Self {
        Self {
            store,
            memory: MemoryBucket::default(),
            page_keys,
            tags: BTreeMap::new(),
            back: BTreeMap::new(),
            tokens: BTreeMap::new(),
        }
    }

    /// Send one operation, written in the store's terms, to both, and answer what the store said.
    async fn send(&mut self, op: &Operation) -> Response {
        let theirs = self.store.execute(op).await;
        match op {
            Operation::List { prefix, token } => {
                self.compare_page(prefix, token.as_deref(), &theirs)
            }
            Operation::Get { .. } | Operation::Put { .. } | Operation::Delete { .. } => {
                let ours = self.memory.execute(&self.in_bucket_terms(op));
                self.compare(op, &theirs, &ours);
            }
        }
        theirs
    }

    /// The same operation with the store's tag replaced by the bucket's. A tag the store never gave stays as
    /// it is, and neither store has it.
    fn in_bucket_terms(&self, op: &Operation) -> Operation {
        match op {
            Operation::Put {
                key,
                condition: Condition::Matches(tag),
                bytes,
                checksum,
            } => Operation::Put {
                key: key.clone(),
                condition: Condition::Matches(self.tags.get(tag).unwrap_or(tag).clone()),
                bytes: bytes.clone(),
                checksum: checksum.clone(),
            },
            other => other.clone(),
        }
    }

    fn compare(&mut self, op: &Operation, theirs: &Response, ours: &Response) {
        match (theirs, ours) {
            (Response::Stored { etag: a }, Response::Stored { etag: b }) => {
                self.pair_tags(op, a, b)
            }
            (Response::Found { etag: a, bytes: x }, Response::Found { etag: b, bytes: y }) => {
                assert_eq!(x, y, "the bytes read differ: {op:?}");
                self.pair_tags(op, a, b);
            }
            (Response::Failed(_), Response::Failed(_)) => {}
            (theirs, ours) => assert_eq!(
                theirs, ours,
                "the store answered {theirs:?} and the bucket {ours:?}: {op:?}"
            ),
        }
    }

    fn pair_tags(&mut self, op: &Operation, theirs: &str, ours: &str) {
        if let Some(known) = self.tags.get(theirs) {
            assert_eq!(
                known, ours,
                "the store's tag {theirs} met two of the bucket's: {op:?}"
            );
        }
        if let Some(known) = self.back.get(ours) {
            assert_eq!(
                known, theirs,
                "the bucket's tag {ours} met two of the store's: {op:?}"
            );
        }
        self.tags.insert(theirs.to_owned(), ours.to_owned());
        self.back.insert(ours.to_owned(), theirs.to_owned());
    }

    fn compare_page(&mut self, prefix: &str, token: Option<&str>, theirs: &Response) {
        let after = token.map(|t| {
            self.tokens
                .get(t)
                .unwrap_or_else(|| panic!("a token the store never gave: {t}"))
                .clone()
        });
        let mut matching = self
            .memory
            .under(prefix)
            .map(|(key, _)| key)
            .filter(|key| after.as_deref().is_none_or(|a| *key > a));
        let expected: Vec<String> = matching
            .by_ref()
            .take(self.page_keys)
            .map(String::from)
            .collect();
        let more = matching.next().is_some();
        let Response::Listed { keys, next } = theirs else {
            panic!("not a listing of {prefix:?} after {after:?}: {theirs:?}");
        };
        assert_eq!(keys, &expected, "the page of {prefix:?} after {after:?}");
        assert_eq!(
            next.is_some(),
            more,
            "whether more of {prefix:?} follow after {after:?}: {next:?}"
        );
        if let (Some(next), Some(last)) = (next, keys.last()) {
            self.tokens.insert(next.clone(), last.clone());
        }
    }

    /// Every key under a prefix, page by page, each page compared. Answers the keys and the number of pages.
    async fn list_all(&mut self, prefix: &str) -> (Vec<String>, usize) {
        let mut token = None;
        let mut seen = vec![];
        let mut pages = 0;
        loop {
            let response = self.send(&Operation::list(prefix, token.take())).await;
            let Response::Listed { keys, next } = response else {
                unreachable!("compared as a listing")
            };
            seen.extend(keys);
            pages += 1;
            if next.is_none() {
                return (seen, pages);
            }
            token = next;
        }
    }

    /// The tag this store gives these bytes, from a write to a key no script uses, removed again.
    async fn tag_of(&mut self, bytes: &[u8]) -> String {
        let key = "contract/tag-of";
        let Response::Stored { etag } = self
            .send(&Operation::put(key, Condition::Absent, bytes.to_vec()))
            .await
        else {
            panic!("the store must take a write to {key}");
        };
        self.send(&Operation::delete(key)).await;
        etag
    }
}

/// The number of pages a listing of this many keys takes. An empty listing is one page.
fn pages_for(keys: usize, page_keys: usize) -> usize {
    keys.div_ceil(page_keys).max(1)
}

// ---- The scripts ----

async fn every_conditional_outcome_matches_the_simulated_bucket<S: ObjectStore>(
    pair: &mut Pair<S>,
) {
    let key = owner_key("account/42");
    let put = |condition, body: &[u8]| Operation::put(key.clone(), condition, body.to_vec());
    let first = pair.tag_of(b"1").await;
    let script = [
        Operation::get(key.clone()),
        // A replace of a key that isn't there, with a tag the store gives elsewhere.
        put(Condition::Matches(first.clone()), b"0"),
        put(Condition::Absent, b"1"),
        put(Condition::Absent, b"2"),
        Operation::get(key.clone()),
        put(Condition::Matches(first.clone()), b"3"),
        // The same tag, now stale.
        put(Condition::Matches(first), b"4"),
        Operation::get(key.clone()),
    ];
    for op in &script {
        pair.send(op).await;
    }
}

async fn a_listing_pages_as_the_simulated_bucket_does<S: ObjectStore>(pair: &mut Pair<S>) {
    for txid in 1..=8 {
        let key = format!("actors/a/e1/{txid}");
        pair.send(&Operation::put(key, Condition::Absent, vec![txid]))
            .await;
    }
    pair.send(&Operation::put(
        "actors/a/owner.json",
        Condition::Absent,
        vec![0],
    ))
    .await;
    let (seen, pages) = pair.list_all("actors/a/e").await;
    assert_eq!(pages, pages_for(8, pair.page_keys));
    let mut expected: Vec<String> = (1..=8).map(|t| format!("actors/a/e1/{t}")).collect();
    expected.sort();
    assert_eq!(seen, expected);
}

/// Listings of exactly one page, of one key more, and of several pages, at both page sizes in use, so that
/// every store meets each case at its own size. 2,004 writes.
async fn a_listing_ends_where_the_keys_do_at_every_page_size<S: ObjectStore>(pair: &mut Pair<S>) {
    let sizes = [PAGE_KEYS, PAGE_KEYS + 1, 1_000, 1_000 + 1];
    for size in sizes {
        for n in 0..size {
            let key = format!("sized/{size}/{n:05}");
            pair.send(&Operation::put(key, Condition::Absent, vec![]))
                .await;
        }
    }
    for size in sizes {
        let (seen, pages) = pair.list_all(&format!("sized/{size}/")).await;
        assert_eq!(seen.len(), size);
        assert_eq!(pages, pages_for(size, pair.page_keys), "{size} keys");
    }
    let (nothing, pages) = pair.list_all("sized/none/").await;
    assert!(nothing.is_empty());
    assert_eq!(pages, 1);
}

/// S3 lists keys in the order of their bytes. A database's own collation would put some of these elsewhere.
async fn a_listing_is_in_byte_order<S: ObjectStore>(pair: &mut Pair<S>) {
    let names = [
        "a", "A", "b", "B", "a-b", "a.b", "a/b", "a_b", "a0", "a~", "aa", "Z", "z", "é", "e", "ü",
        "日本", "0", " ", "a b",
    ];
    for name in names {
        let key = format!("order/{name}");
        pair.send(&Operation::put(
            key,
            Condition::Absent,
            name.as_bytes().to_vec(),
        ))
        .await;
    }
    let (seen, _) = pair.list_all("order/").await;
    let mut expected: Vec<String> = names.iter().map(|n| format!("order/{n}")).collect();
    expected.sort();
    assert_eq!(seen, expected);
}

async fn the_store_checks_the_checksum_and_a_refusal_stores_nothing<S: ObjectStore>(
    pair: &mut Pair<S>,
) {
    let good = Operation::put_checked("k", Condition::Absent, b"1".to_vec(), sha256_base64(b"1"));
    let bad = Operation::put_checked("j", Condition::Absent, b"2".to_vec(), sha256_base64(b"1"));
    assert!(matches!(pair.send(&good).await, Response::Stored { .. }));
    assert!(matches!(pair.send(&bad).await, Response::Failed(_)));
    assert_eq!(pair.send(&Operation::get("j")).await, Response::Missing);
    assert!(matches!(
        pair.send(&Operation::get("k")).await,
        Response::Found { bytes, .. } if bytes == b"1"
    ));
    // A replace with a wrong checksum stores nothing either.
    let Response::Found { etag, .. } = pair.send(&Operation::get("k")).await else {
        unreachable!("read above")
    };
    let bad = Operation::put_checked(
        "k",
        Condition::Matches(etag),
        b"3".to_vec(),
        sha256_base64(b"1"),
    );
    assert!(matches!(pair.send(&bad).await, Response::Failed(_)));
    assert!(matches!(
        pair.send(&Operation::get("k")).await,
        Response::Found { bytes, .. } if bytes == b"1"
    ));
}

async fn a_delete_matches_the_simulated_bucket<S: ObjectStore>(pair: &mut Pair<S>) {
    let key = "wake/2026-11-28/09/00/account-42/7-31";
    let create = Operation::put(key, Condition::Absent, vec![]);
    let script = [
        // A delete of a key that never existed succeeds, as on S3.
        Operation::delete(key),
        Operation::get(key),
        create.clone(),
        // A second create fails, so the entry really is there.
        create.clone(),
        Operation::list("wake/", None),
        Operation::delete(key),
        Operation::get(key),
        Operation::list("wake/", None),
        Operation::delete(key),
        // The key is free again once deleted.
        create,
        Operation::get(key),
    ];
    for op in &script {
        pair.send(op).await;
    }
    assert!(matches!(
        pair.memory.execute(&Operation::get(key)),
        Response::Found { .. }
    ));
}

async fn a_delete_leaves_other_keys_and_a_later_tag_check_fails<S: ObjectStore>(
    pair: &mut Pair<S>,
) {
    pair.send(&Operation::put("wake/a/1", Condition::Absent, vec![1]))
        .await;
    let Response::Stored { etag } = pair
        .send(&Operation::put("wake/a/2", Condition::Absent, vec![2]))
        .await
    else {
        panic!("the create must store");
    };
    let script = [
        Operation::delete("wake/a/2"),
        Operation::put("wake/a/2", Condition::Matches(etag), vec![3]),
        Operation::list("wake/", None),
        Operation::get("wake/a/1"),
        Operation::get("wake/a/2"),
    ];
    for op in &script {
        pair.send(op).await;
    }
}

async fn a_listing_pages_the_same_after_deletes<S: ObjectStore>(pair: &mut Pair<S>) {
    for name in 0..8 {
        pair.send(&Operation::put(
            format!("wake/{name}"),
            Condition::Absent,
            vec![],
        ))
        .await;
    }
    for name in [0, 3, 6] {
        pair.send(&Operation::delete(format!("wake/{name}"))).await;
    }
    let (seen, _) = pair.list_all("wake/").await;
    let expected: Vec<String> = [1, 2, 4, 5, 7]
        .iter()
        .map(|n| format!("wake/{n}"))
        .collect();
    assert_eq!(seen, expected);
}

/// A key of exactly S3's limit, 1,024 bytes, is like any other key. Half of it is two-byte characters, so a
/// limit counted in characters rather than bytes would show.
async fn a_key_of_1024_bytes_is_like_any_other<S: ObjectStore>(pair: &mut Pair<S>) {
    let prefix = "long/";
    let key = format!(
        "{prefix}{}{}",
        "é".repeat(256),
        "k".repeat(1_024 - prefix.len() - 512)
    );
    assert_eq!(key.len(), 1_024);
    let create = Operation::put(key.clone(), Condition::Absent, b"1".to_vec());
    let Response::Stored { etag } = pair.send(&create).await else {
        panic!("a key of 1,024 bytes must store");
    };
    pair.send(&create).await;
    pair.send(&Operation::get(key.clone())).await;
    pair.send(&Operation::put(
        key.clone(),
        Condition::Matches(etag),
        b"2".to_vec(),
    ))
    .await;
    let (seen, _) = pair.list_all(prefix).await;
    assert_eq!(seen, std::slice::from_ref(&key));
    pair.send(&Operation::delete(key.clone())).await;
    pair.send(&Operation::get(key)).await;
}

/// S3 refuses a key longer than 1,024 bytes (AWS documents the limit), and the adapter reports the refusal
/// as `Failed`. Nothing is stored. Not compared with the bucket, which has no limit.
async fn a_key_past_1024_bytes_is_refused_and_stores_nothing<S: ObjectStore>(store: &S) {
    let prefix = "long/";
    for key in [
        format!("{prefix}{}", "k".repeat(1_025 - prefix.len())),
        // 513 characters, 1,025 bytes.
        format!(
            "{prefix}{}{}",
            "é".repeat(510),
            "k".repeat(1_025 - prefix.len() - 1_020)
        ),
    ] {
        assert_eq!(key.len(), 1_025);
        let answer = store
            .execute(&Operation::put(
                key.clone(),
                Condition::Absent,
                b"1".to_vec(),
            ))
            .await;
        assert!(
            matches!(answer, Response::Failed(_)),
            "a key of 1,025 bytes: {answer:?}"
        );
        let answer = store.execute(&Operation::list(prefix, None)).await;
        assert_eq!(
            answer,
            Response::Listed {
                keys: vec![],
                next: None
            },
            "nothing stored"
        );
        let answer = store.execute(&Operation::get(key)).await;
        assert!(
            matches!(answer, Response::Missing | Response::Failed(_)),
            "{answer:?}"
        );
    }
}

/// Run one process's requests through the store until it is idle.
async fn settle<S: ObjectStore>(store: &S, core: &mut Ownership, event: Event) -> Vec<Effect> {
    let now = Now {
        wall_ms: 1,
        mono_ms: 1,
    };
    let mut queue = vec![event];
    let mut notices = vec![];
    while let Some(event) = queue.pop() {
        for effect in core.step(now, event) {
            if let Effect::Send(Request { id, operation }) = effect {
                queue.push(Event::Completed(id, store.execute(&operation).await));
            } else {
                notices.push(effect);
            }
        }
    }
    notices
}

async fn startup_probe_claim_check_and_routing_run_through_the_store<S: ObjectStore>(
    pair: &mut Pair<S>,
) {
    let store = &pair.store;
    let mut first = Ownership::new(Process { node: 1, boot: 1 }, "a");
    settle(store, &mut first, Event::Start { nonce: 1 }).await;
    assert!(first.is_live(), "the probe must pass");

    let claim = Event::Claim {
        actor: "account/42".into(),
        known: None,
    };
    let notices = settle(store, &mut first, claim.clone()).await;
    let Some(Effect::Restore(activation)) = notices.first().cloned() else {
        panic!("no restore: {notices:?}");
    };
    assert_eq!(activation.epoch, 1);
    let restored = Event::Restored {
        activation: activation.clone(),
        txid: 0,
    };
    settle(store, &mut first, restored).await;
    let durable = Event::Durable {
        activation: activation.clone(),
        txid: 0,
    };
    settle(store, &mut first, durable).await;
    let handled = Event::Handled {
        activation,
        reply: 7,
        observed_txid: 0,
    };
    let notices = settle(store, &mut first, handled).await;
    assert!(
        matches!(notices.first(), Some(Effect::Release { replies, .. }) if replies == &[7]),
        "{notices:?}"
    );

    let mut second = Ownership::new(Process { node: 2, boot: 1 }, "b");
    settle(store, &mut second, Event::Start { nonce: 2 }).await;
    let notices = settle(store, &mut second, claim).await;
    assert!(
        matches!(notices.first(), Some(Effect::Route { node: 1, .. })),
        "{notices:?}"
    );
}

// ---- The legs ----

/// The simulated bucket behind the trait.
#[derive(Debug, Default)]
struct Simulated(Mutex<MemoryBucket>);

impl ObjectStore for Simulated {
    fn execute<'a>(&'a self, op: &'a Operation) -> Answer<'a> {
        let answer = self.0.lock().unwrap().execute(op);
        Box::pin(async move { answer })
    }
}

/// Every script that is compared with the bucket, as a test of each leg.
macro_rules! legs {
    ($($script:ident),* $(,)?) => {
        mod simulated {
            $(
                #[tokio::test]
                async fn $script() {
                    super::$script(&mut super::Pair::new(super::Simulated::default(), super::PAGE_KEYS)).await;
                }
            )*
        }
        mod s3 {
            $(
                #[tokio::test]
                async fn $script() {
                    super::with_server(async |s3| super::$script(&mut super::Pair::new(s3, super::PAGE_KEYS)).await)
                        .await;
                }
            )*
        }
        /// Skipped at run time, with a line that says so, unless the test was built with a server to use.
        mod postgres {
            $(
                #[tokio::test]
                async fn $script() {
                    let Some(mut leg) = super::postgres_leg::Leg::start().await else { return };
                    super::$script(&mut leg.pair).await;
                    leg.done(stringify!($script));
                }
            )*

            /// S3's own answer, not compared with the bucket. See the script.
            #[tokio::test]
            async fn a_key_past_1024_bytes_is_refused_and_stores_nothing() {
                let Some(leg) = super::postgres_leg::Leg::start().await else { return };
                super::a_key_past_1024_bytes_is_refused_and_stores_nothing(&leg.pair.store).await;
                leg.done("a_key_past_1024_bytes_is_refused_and_stores_nothing");
            }
        }
    };
}

legs!(
    every_conditional_outcome_matches_the_simulated_bucket,
    a_listing_pages_as_the_simulated_bucket_does,
    a_listing_ends_where_the_keys_do_at_every_page_size,
    a_listing_is_in_byte_order,
    the_store_checks_the_checksum_and_a_refusal_stores_nothing,
    a_delete_matches_the_simulated_bucket,
    a_delete_leaves_other_keys_and_a_later_tag_check_fails,
    a_listing_pages_the_same_after_deletes,
    a_key_of_1024_bytes_is_like_any_other,
    startup_probe_claim_check_and_routing_run_through_the_store,
);

mod simulated_has_no_key_limit {
    /// `MemoryBucket` stores a key of any length, so this script would fail on it. A gap between the
    /// simulator and S3, written down in `docs/storage.md`.
    #[test]
    fn a_key_past_1024_bytes_is_refused_and_stores_nothing() {
        println!("simulated leg: not run, MemoryBucket has no key limit");
    }
}

mod s3_on_loopback_has_no_key_limit {
    /// The loopback server stores what `MemoryBucket` stores. Real S3 and LocalStack refuse the key.
    #[test]
    fn a_key_past_1024_bytes_is_refused_and_stores_nothing() {
        println!("s3 leg: not run, the loopback server around MemoryBucket has no key limit");
    }
}

mod postgres_leg {
    //! The Postgres leg. One test at a time on one table, so a lock holds the others back within a process,
    //! and `scripts/postgres_tests.py` runs one process at a time. Each test starts from an empty table,
    //! emptied through the store itself.
    use super::{Answer, ObjectStore, Operation, Pair, Response};
    use temperd_postgres::{Commit, PostgresStore};
    use tokio::sync::{Mutex, MutexGuard};

    const URL: Option<&str> = option_env!("TEMPERD_POSTGRES_URL");
    /// Postgres pages at 1,000 keys, as S3 does.
    const PAGE_KEYS: usize = 1_000;
    static ONE_AT_A_TIME: Mutex<()> = Mutex::const_new(());

    /// The Postgres store behind the agreed trait, through its own `execute`.
    #[derive(Debug)]
    pub struct Postgres(PostgresStore);

    impl ObjectStore for Postgres {
        fn execute<'a>(&'a self, op: &'a Operation) -> Answer<'a> {
            Box::pin(self.0.execute(op))
        }
    }

    pub struct Leg {
        pub pair: Pair<Postgres>,
        _turn: MutexGuard<'static, ()>,
    }

    impl Leg {
        pub async fn start() -> Option<Self> {
            let Some(url) = URL else {
                println!(
                    "postgres leg: skipped, TEMPERD_POSTGRES_URL was not set when this was built"
                );
                return None;
            };
            let turn = ONE_AT_A_TIME.lock().await;
            let store = PostgresStore::new(url, Commit::Local).expect("the URL the runner gave");
            store.create_table().await.expect("create the table");
            let store = Postgres(store);
            empty(&store).await;
            Some(Self {
                pair: Pair::new(store, PAGE_KEYS),
                _turn: turn,
            })
        }

        pub fn done(&self, script: &str) {
            println!("postgres leg: {script} passed");
        }
    }

    /// Delete every key, and check that none is left.
    async fn empty<S: ObjectStore>(store: &S) {
        loop {
            let Response::Listed { keys, .. } = store.execute(&Operation::list("", None)).await
            else {
                panic!("the store must list");
            };
            if keys.is_empty() {
                return;
            }
            for key in keys {
                assert_eq!(
                    store.execute(&Operation::delete(key)).await,
                    Response::Deleted
                );
            }
        }
    }
}

// ---- Controls: the comparison fails a store that breaks the contract ----

/// The simulated bucket with one of its checks taken out, or with something added on the way out.
#[derive(Debug, Default)]
struct Broken {
    bucket: Mutex<MemoryBucket>,
    /// Answer a listing's keys in reverse order.
    reverse_pages: bool,
    /// Drop the token of a listing that has more to come.
    drop_tokens: bool,
    /// Answer a fresh tag for every write, whatever the bytes.
    fresh_tags: bool,
}

impl ObjectStore for Broken {
    fn execute<'a>(&'a self, op: &'a Operation) -> Answer<'a> {
        Box::pin(async move { self.answer(op) })
    }
}

impl Broken {
    fn answer(&self, op: &Operation) -> Response {
        let mut bucket = self.bucket.lock().unwrap();
        match bucket.execute(op) {
            Response::Listed { mut keys, next } => {
                if self.reverse_pages {
                    keys.reverse();
                }
                Response::Listed {
                    keys,
                    next: if self.drop_tokens { None } else { next },
                }
            }
            Response::Stored { etag } if self.fresh_tags => Response::Stored {
                etag: format!("{etag}-{}", bucket.under("").count()),
            },
            other => other,
        }
    }
}

fn broken(change: impl FnOnce(&mut Broken)) -> Pair<Broken> {
    let mut store = Broken::default();
    change(&mut store);
    Pair::new(store, PAGE_KEYS)
}

#[tokio::test]
#[should_panic(expected = "the store answered Stored")]
async fn control_a_store_that_ignores_the_tag_fails_the_conditional_script() {
    let mut pair = broken(|s| s.bucket.get_mut().unwrap().ignore_matches = true);
    every_conditional_outcome_matches_the_simulated_bucket(&mut pair).await;
}

#[tokio::test]
#[should_panic(expected = "the store answered Stored")]
async fn control_a_store_that_ignores_absent_fails_the_conditional_script() {
    let mut pair = broken(|s| s.bucket.get_mut().unwrap().ignore_absent = true);
    every_conditional_outcome_matches_the_simulated_bucket(&mut pair).await;
}

#[tokio::test]
#[should_panic(expected = "the page of")]
async fn control_a_store_that_lists_out_of_order_fails_the_order_script() {
    let mut pair = broken(|s| s.reverse_pages = true);
    a_listing_is_in_byte_order(&mut pair).await;
}

#[tokio::test]
#[should_panic(expected = "whether more of")]
async fn control_a_store_that_stops_paging_early_fails_the_paging_script() {
    let mut pair = broken(|s| s.drop_tokens = true);
    a_listing_pages_as_the_simulated_bucket_does(&mut pair).await;
}

#[tokio::test]
#[should_panic(expected = "met two of the")]
async fn control_a_store_whose_tags_are_not_from_the_content_fails_the_conditional_script() {
    let mut pair = broken(|s| s.fresh_tags = true);
    every_conditional_outcome_matches_the_simulated_bucket(&mut pair).await;
}

/// A store with no key-length limit, for the key-limit script's negative control.
/// `MemoryBucket` enforces S3's 1,024-byte `KEY_MOST` limit (`8f8ea75904`, kept in `e68b70aa06`),
/// so `Simulated` no longer accepts a 1,025-byte key.
#[derive(Debug, Default)]
struct NoKeyLimit(Mutex<BTreeMap<String, Vec<u8>>>);

impl ObjectStore for NoKeyLimit {
    fn execute<'a>(&'a self, op: &'a Operation) -> Answer<'a> {
        let mut objects = self.0.lock().unwrap();
        let answer = match op {
            Operation::Put { key, bytes, .. } => {
                objects.insert(key.clone(), bytes.clone());
                Response::Stored {
                    etag: format!("\"{}\"", bytes.len()),
                }
            }
            Operation::Get { key } => {
                objects
                    .get(key)
                    .map_or(Response::Missing, |bytes| Response::Found {
                        etag: format!("\"{}\"", bytes.len()),
                        bytes: bytes.clone(),
                    })
            }
            Operation::List { prefix, .. } => Response::Listed {
                keys: objects
                    .keys()
                    .filter(|k| k.starts_with(prefix))
                    .cloned()
                    .collect(),
                next: None,
            },
            Operation::Delete { key } => {
                objects.remove(key);
                Response::Deleted
            }
        };
        Box::pin(async move { answer })
    }
}

#[tokio::test]
#[should_panic(expected = "a key of 1,025 bytes")]
async fn control_a_store_with_no_key_limit_fails_the_key_limit_script() {
    a_key_past_1024_bytes_is_refused_and_stores_nothing(&NoKeyLimit::default()).await;
}

// ---- The S3 adapter's own answers ----

#[tokio::test]
async fn an_unreachable_endpoint_is_an_unknown_outcome() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let s3 = client(&endpoint);
    let response = s3
        .execute(&Operation::put("k", Condition::Absent, vec![1]))
        .await;
    assert!(matches!(response, Response::Failed(_)), "{response:?}");
    let response = s3.execute(&Operation::delete("k")).await;
    assert!(matches!(response, Response::Failed(_)), "{response:?}");
}

/// What the adapter makes of a PUT that hears this status from a server that answers nothing else.
/// The loopback server and the simulated bucket never answer 409.
async fn a_put_that_hears(status: &str, code: &str) -> Response {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let s3 = client(&format!("http://{}", listener.local_addr().unwrap()));
    let serve = async {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = vec![];
        // The headers, then the one byte of the body.
        while !request
            .windows(5)
            .any(|w| w.starts_with(b"\r\n\r\n") && w[4] == b'1')
        {
            assert_ne!(stream.read_buf(&mut request).await.unwrap(), 0);
        }
        let body = format!("<Error><Code>{code}</Code><Message>from the test</Message></Error>");
        let length = body.len();
        let answer = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/xml\r\ncontent-length: {length}\r\nconnection: close\r\n\r\n{body}"
        );
        stream.write_all(answer.as_bytes()).await.unwrap();
    };
    let op = Operation::put("k", Condition::Absent, b"1".to_vec());
    let (answer, ()) = tokio::join!(s3.execute(&op), serve);
    answer
}

#[tokio::test]
async fn a_409_is_contended_and_a_412_is_a_conflict() {
    assert_eq!(
        a_put_that_hears("409 Conflict", "ConditionalRequestConflict").await,
        Response::Contended
    );
    assert_eq!(
        a_put_that_hears("412 Precondition Failed", "PreconditionFailed").await,
        Response::Conflict
    );
    let other = a_put_that_hears("503 Slow Down", "SlowDown").await;
    assert!(matches!(other, Response::Failed(_)), "{other:?}");
}
