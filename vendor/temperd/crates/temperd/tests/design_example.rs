//! The design's example, run. The actor is `compile_pass/design_example.rs`, included as it stands, so what `docs/api.md` tells
//! an author to copy and what runs here cannot drift apart.
//!
//! Two nodes on the real `Runtime`: real threads and files, gRPC with mutual TLS on loopback, the real S3 client against the
//! loopback bucket. `crates/testing/tests/design_example.rs` runs the same actor on the simulator, with the credit's answer lost.
include!("compile_pass/design_example.rs");

#[path = "authority/mod.rs"]
mod authority;
use authority::Authority;
use std::net::TcpListener;
use std::path::PathBuf;
use std::thread::JoinHandle;
use std::time::Instant;
use temperd::requests::Counts;
use temperd_loopback::{Store, client};
use temperd_runtime::spawn;
use tokio::sync::oneshot;

/// A loopback bucket, a scratch folder and an authority, which outlive the nodes.
struct World {
    dir: PathBuf,
    endpoint: String,
    authority: Authority,
    stop: Option<oneshot::Sender<()>>,
    server: Option<JoinHandle<()>>,
}
impl World {
    fn new(name: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("design-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let store = Store::holding();
        let (stop, stopped) = oneshot::channel();
        let server = spawn::thread("loopback".into(), move || {
            store.serve_blocking(listener, stopped);
        })
        .unwrap();
        Self {
            dir,
            endpoint,
            authority: Authority::new(),
            stop: Some(stop),
            server: Some(server),
        }
    }
    /// A node as an application starts one, ready for messages.
    async fn node(&self, node: u64) -> System {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let system = System::builder()
            .node(node)
            .bucket(client(&self.endpoint))
            .messaging(MessagingOptions::new(listener, self.authority.node()))
            .data_dir(self.dir.join(format!("node-{node}")))
            .register::<Account>()
            .start()
            .unwrap();
        system.ready().await.unwrap();
        system
    }
}
impl Drop for World {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(server) = self.server.take() {
            let _ = server.join();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// How long a step may take on a busy machine before the test calls it lost.
const PATIENCE: Duration = Duration::from_secs(60);

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !done() {
        assert!(Instant::now() < deadline, "{what}: not within {PATIENCE:?}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// The design's account has no message that only reads, and a deposit of nothing replies with the balance.
async fn balance(system: &System, key: &str) -> i64 {
    let reply = system.actor::<Account>(key).send(Deposit { amount: 0 });
    reply.retrying().await.unwrap().amount
}

/// `main` is the program as `scripts/api_compile_tests.py` compiles it: it checks the builder and starts nothing.
#[test]
fn the_designs_program_checks_its_builder() {
    main();
}

/// The steps under the design's example, in its order, on two nodes. Account 1 lives on node 1 and account 2 on node 2, because a
/// free actor loads on the node that sends to it, so the credit and its answer cross between them.
#[tokio::test(flavor = "multi_thread")]
async fn the_designs_example_moves_ten_dollars_between_two_nodes() {
    let world = World::new("moves");
    let (one, two) = (world.node(1).await, world.node(2).await);
    let (account_1, account_2) = (one.actor::<Account>("1"), two.actor::<Account>("2"));
    let opened = account_1.send(Deposit { amount: 100 }).retrying().await;
    assert_eq!(opened.unwrap().amount, 100);
    let opened = account_2.send(Deposit { amount: 0 }).retrying().await;
    assert_eq!(opened.unwrap().amount, 0);

    // The design's application code, on the node that does not hold account 1, so the call crosses too. It sends the transfer
    // and then deposits $1 with a one-second limit, which a busy machine can pass: the deposit still runs, and only the wait ended.
    match application(two.clone()).await {
        Ok(Empty {}) | Err(CallError::TimedOut) => {}
        Err(other) => panic!("the example's calls ended with {other}"),
    }

    // Account 1 hears the Response, clears t7 and cancels the timer.
    until("the Response reaches account 1", || {
        one.request_counts().responses_delivered == 1
    })
    .await;
    let deadline = Instant::now() + PATIENCE;
    while balance(&one, "1").await != 91 {
        assert!(Instant::now() < deadline, "account 1 never reached $91");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(balance(&two, "2").await, 10, "account 2 has the credit");

    // Past the 30 s deadline nothing has fired, because a firing would make a second request and a second Response.
    tokio::time::sleep(Duration::from_secs(31)).await;
    assert_eq!(balance(&one, "1").await, 91);
    assert_eq!(balance(&two, "2").await, 10);
    let one_request = Counts {
        responses_sent: 1,
        responses_delivered: 1,
        ..Counts::default()
    };
    assert_eq!(one.request_counts(), one_request);
    assert_eq!(two.request_counts(), Counts::default());
    assert_eq!(one.unknown_names(), UnknownNames::default());
    assert_eq!(two.unknown_names(), UnknownNames::default());
}

/// A repeat of `Transfer` debits twice, as the comment on its handler warns. The design's `Credit` recognises a repeat, and its
/// `Transfer` does not: the design's handler takes the money before it looks at the ID.
#[tokio::test(flavor = "multi_thread")]
async fn a_repeated_transfer_debits_twice_on_the_designs_example() {
    let world = World::new("repeat");
    let one = world.node(1).await;
    let account_1 = one.actor::<Account>("1");
    let opened = account_1.send(Deposit { amount: 100 }).retrying().await;
    assert_eq!(opened.unwrap().amount, 100);
    let t7 = || Transfer {
        id: "t7".into(),
        to: "2".into(),
        amount: 10,
    };
    account_1.send(t7()).await.unwrap();
    account_1.send(t7()).await.unwrap();
    until("both Responses reach account 1", || {
        one.request_counts().responses_delivered == 2
    })
    .await;
    assert_eq!(balance(&one, "1").await, 80, "two debits");
    assert_eq!(balance(&one, "2").await, 10, "one credit");
}
