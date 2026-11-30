//! A node on a store that isn't S3. The store is a map in this file that implements `ObjectStore`, and no S3 client or
//! S3 server is anywhere in the run: the boot counter, the lease, the owner records and the actor's files all go through it.
//!
//! This file does not compile where the runtime and the builder take only S3's `Bucket`, which makes it the failing test of the
//! change that put `ObjectStore` between them and the store.
#[path = "authority/mod.rs"]
mod authority;
#[path = "bank/mod.rs"]
mod bank;
use authority::Authority;
use bank::*;
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use temperd::store::{Answer, Condition, ObjectStore, Operation};
use temperd::*;

#[actor(name = "account", state_version = 1, handles(Deposit))]
struct Account {
    state: AccountState,
}
impl Actor for Account {
    async fn activate(ctx: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self {
            state: ctx.kv().get("state")?.unwrap_or_default(),
        })
    }
}
impl Handler<Deposit> for Account {
    async fn handle(&mut self, msg: Deposit, ctx: &mut Ctx<Self>) -> Result<Balance> {
        self.state.balance += msg.amount;
        ctx.kv().put("state", &self.state)?;
        Ok(Balance {
            amount: self.state.balance,
        })
    }
}

/// Keys per listing page, as on S3.
const PAGE_KEYS: usize = 1000;

/// Objects in a map, with S3's conditional writes. A tag is a hash of the bytes, so writing the same bytes keeps it, as on S3.
/// It doesn't check an upload's checksum, which only a store that can corrupt bytes on the way needs.
#[derive(Debug, Default)]
struct Memory {
    objects: Mutex<BTreeMap<String, (String, Vec<u8>)>>,
    /// Every operation this store has answered, by kind: get, put, list, delete.
    asked: [AtomicU64; 4],
}
impl Memory {
    fn answer(&self, op: &Operation) -> store::Response {
        let mut objects = self.objects.lock().unwrap();
        match op {
            Operation::Get { key } => {
                self.asked[0].fetch_add(1, Ordering::Relaxed);
                objects
                    .get(key)
                    .map_or(store::Response::Missing, |(etag, bytes)| {
                        store::Response::Found {
                            etag: etag.clone(),
                            bytes: bytes.clone(),
                        }
                    })
            }
            Operation::Put {
                key,
                condition,
                bytes,
                ..
            } => {
                self.asked[1].fetch_add(1, Ordering::Relaxed);
                let current = objects.get(key).map(|(etag, _)| etag.as_str());
                let holds = match condition {
                    Condition::Absent => current.is_none(),
                    Condition::Matches(tag) => current == Some(tag.as_str()),
                };
                if !holds {
                    return store::Response::Conflict;
                }
                let mut hasher = DefaultHasher::new();
                bytes.hash(&mut hasher);
                let etag = format!("\"{:016x}\"", hasher.finish());
                objects.insert(key.clone(), (etag.clone(), bytes.clone()));
                store::Response::Stored { etag }
            }
            Operation::List { prefix, token } => {
                self.asked[2].fetch_add(1, Ordering::Relaxed);
                let after = token.as_deref().unwrap_or("");
                let mut keys: Vec<String> = objects
                    .keys()
                    .filter(|key| key.starts_with(prefix.as_str()) && key.as_str() > after)
                    .take(PAGE_KEYS + 1)
                    .cloned()
                    .collect();
                let next = (keys.len() > PAGE_KEYS).then(|| {
                    keys.truncate(PAGE_KEYS);
                    keys[PAGE_KEYS - 1].clone()
                });
                store::Response::Listed { keys, next }
            }
            Operation::Delete { key } => {
                self.asked[3].fetch_add(1, Ordering::Relaxed);
                objects.remove(key);
                store::Response::Deleted
            }
        }
    }
    fn asked(&self, kind: usize) -> u64 {
        self.asked[kind].load(Ordering::Relaxed)
    }
    fn keys(&self) -> Vec<String> {
        self.objects.lock().unwrap().keys().cloned().collect()
    }
}
impl ObjectStore for Memory {
    fn execute<'a>(&'a self, op: &'a Operation) -> Answer<'a> {
        let answer = self.answer(op);
        Box::pin(std::future::ready(answer))
    }
}

/// How long a step may take on a busy machine before the test calls it lost.
const PATIENCE: Duration = Duration::from_secs(60);

/// A node numbered `node` on `store`, with its files in a folder of its own.
async fn node(store: &Arc<Memory>, authority: &Authority, dir: &PathBuf, node: u64) -> System {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    // An `Arc<Memory>` is an `ObjectStore` too, so both starts share one map.
    let system = System::builder()
        .node(node)
        .bucket(Arc::clone(store))
        .messaging(MessagingOptions::new(listener, authority.node()))
        .data_dir(dir)
        .register::<Account>()
        .start()
        .unwrap();
    tokio::time::timeout(PATIENCE, system.ready())
        .await
        .expect("the node never held its lease")
        .unwrap();
    system
}

async fn deposit(system: &System, amount: i64) -> i64 {
    let reply = system.actor::<Account>("1").send(Deposit { amount });
    tokio::time::timeout(PATIENCE, reply.retrying())
        .await
        .expect("no reply")
        .unwrap()
        .amount
}

/// A node starts on the in-memory store, raises its boot counter there and answers. A second start under the same number, on
/// an empty folder, gets boot 2 from the same store, takes over, and finds the balance the first one stored.
#[tokio::test(flavor = "multi_thread")]
async fn a_node_runs_on_a_store_that_is_not_s3_and_a_restart_finds_its_state_there() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "memory-store-{}-{}",
        std::process::id(),
        // Copies of this test side by side get folders of their own.
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let store = Arc::new(Memory::default());
    let authority = Authority::new();

    let first = node(&store, &authority, &root.join("first"), 7).await;
    assert_eq!(first.boot(), 1, "the boot counter starts in this store");
    assert_eq!(deposit(&first, 10).await, 10);
    assert_eq!(deposit(&first, 5).await, 15);
    assert!(store.asked(1) > 0, "nothing was written to the store");
    assert!(store.asked(0) > 0, "nothing was read from the store");
    let keys = store.keys();
    assert!(
        keys.iter()
            .any(|key| key.starts_with("actors/account%2F1/")),
        "the actor left nothing in the store: {keys:?}"
    );
    assert!(
        keys.iter().any(|key| key == "boots/7.json"),
        "no boot counter in the store: {keys:?}"
    );

    // The second start finds the counter at 1 in this store and takes the node's lease from the first.
    let second = node(&store, &authority, &root.join("second"), 7).await;
    assert_eq!(
        second.boot(),
        2,
        "the second start read the counter from this store"
    );
    // The first stops when it sees the newer lease, so what the second answers can't come from the first's memory.
    let stopped = tokio::time::timeout(PATIENCE, first.stopped())
        .await
        .expect("the first never stopped");
    println!("the first stopped: {stopped}");
    let deadline = Instant::now() + PATIENCE;
    loop {
        // Nothing, so the balance comes back as it is. Its folder is empty, so the state came from the store.
        if deposit(&second, 0).await == 15 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the restart never found the balance of 15"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    second.shutdown();
    first.shutdown();
    let _ = std::fs::remove_dir_all(&root);
}
