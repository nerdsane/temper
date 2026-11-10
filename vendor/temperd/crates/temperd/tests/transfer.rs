//! The plan's transfer between two nodes, with no faults, written with `#[actor]` and started through `System`.
//!
//! This runs on the real `Runtime`: real threads and files, gRPC over mutual TLS on loopback, and the loopback bucket. `System`
//! exists only there, so this is the harness that runs `Builder::start`, `Call` and the thread that takes a node's events.
//! `crates/testing` runs the same transfer on the simulator, with faults. It waits for what it needs, and nothing depends on the
//! time a step takes except a timer's deadline, which is far past anything a transfer with no faults takes.
#[path = "bank/mod.rs"]
mod bank;
use bank::*;
#[path = "authority/mod.rs"]
mod authority;
use authority::Authority;
use std::collections::BTreeSet;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use temperd::requests::Counts;
use temperd::*;
use temperd_execution::RefuseReason;
use temperd_loopback::{Store, client};
use temperd_runtime::spawn;
use tokio::sync::oneshot;

// ---- What the author writes ----

/// How long a transfer waits before sending its credit again. A transfer with no faults ends long before this.
const RETRY_AFTER: Duration = Duration::from_secs(10);

/// Asks an actor what it holds, and which node it runs on.
#[derive(Clone, PartialEq, prost::Message)]
struct Read {}
#[derive(Clone, PartialEq, prost::Message)]
struct Holdings {
    #[prost(int64, tag = "1")]
    balance: i64,
    #[prost(uint64, tag = "2")]
    pending: u64,
    #[prost(uint64, tag = "3")]
    node: u64,
}
/// Runs for far longer than its limit, so only the limit can end it.
#[derive(Clone, PartialEq, prost::Message)]
struct Stuck {}
/// Holds its reply for as long as it says.
#[derive(Clone, PartialEq, prost::Message)]
struct Slow {
    #[prost(uint64, tag = "1")]
    ms: u64,
}
/// Replies with this many bytes, having saved a change.
#[derive(Clone, PartialEq, prost::Message)]
struct Sized {
    #[prost(uint64, tag = "1")]
    reply_bytes: u64,
}
#[derive(Clone, PartialEq, prost::Message)]
struct Filled {
    #[prost(bytes = "vec", tag = "1")]
    fill: Vec<u8>,
}
/// Saves this many more bytes.
#[derive(Clone, PartialEq, prost::Message)]
struct Grow {
    #[prost(uint64, tag = "1")]
    bytes: u64,
}
/// Asks an actor to make a request for `Stuck`.
#[derive(Clone, PartialEq, prost::Message)]
struct AskStuck {
    #[prost(string, tag = "1")]
    to: String,
}
impl prost::Name for Read {
    const NAME: &'static str = "Read";
    const PACKAGE: &'static str = "bank";
}
impl prost::Name for Stuck {
    const NAME: &'static str = "Stuck";
    const PACKAGE: &'static str = "bank";
}
impl prost::Name for Slow {
    const NAME: &'static str = "Slow";
    const PACKAGE: &'static str = "bank";
}
impl prost::Name for AskStuck {
    const NAME: &'static str = "AskStuck";
    const PACKAGE: &'static str = "bank";
}
impl prost::Name for Sized {
    const NAME: &'static str = "Sized";
    const PACKAGE: &'static str = "bank";
}
impl prost::Name for Grow {
    const NAME: &'static str = "Grow";
    const PACKAGE: &'static str = "bank";
}
impl Message for Grow {
    type Reply = Empty;
}
impl Message for Sized {
    type Reply = Filled;
}
impl Message for Read {
    type Reply = Holdings;
}
impl Message for Stuck {
    type Reply = Empty;
    const LIMIT: Option<Duration> = Some(Duration::from_millis(200));
}
impl Message for Slow {
    type Reply = Empty;
}
impl Message for AskStuck {
    type Reply = Empty;
}

/// Which node a context is on.
struct Here(u64);

/// What the handlers saw, across every node, for the test to read.
#[derive(Default)]
struct Seen {
    activations: AtomicU64,
    credits: AtomicU64,
    firings: AtomicU64,
    /// Who heard a `Response`, its label, and its error if it had one.
    responses: Mutex<Vec<(String, String, Option<RequestError>)>>,
    /// The ending of each request for `Stuck`.
    stuck: Mutex<Vec<RequestError>>,
    /// Each thread a handler has run on.
    threads: Mutex<BTreeSet<String>>,
}

#[actor(name = "account", state_version = 1, handles(
    Deposit, Read, Transfer, Credit, Response<Credit>, Timer<RetryCredit>,
    Stuck, Slow, AskStuck, Response<Stuck>, Sized, Grow
))]
struct Account {
    state: AccountState,
}

impl Actor for Account {
    async fn activate(ctx: &mut Ctx<Self>) -> Result<Self> {
        ctx.dep::<Arc<Seen>>()?
            .activations
            .fetch_add(1, Ordering::Relaxed);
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

impl Handler<Read> for Account {
    async fn handle(&mut self, _: Read, ctx: &mut Ctx<Self>) -> Result<Holdings> {
        ctx.dep::<Arc<Seen>>()?
            .threads
            .lock()
            .unwrap()
            .insert(format!("{:?}", std::thread::current().id()));
        Ok(Holdings {
            balance: self.state.balance,
            pending: self.state.pending.len() as u64,
            node: ctx.dep::<Here>()?.0,
        })
    }
}

impl Handler<Transfer> for Account {
    async fn handle(&mut self, msg: Transfer, ctx: &mut Ctx<Self>) -> Result<Empty> {
        self.state.balance -= msg.amount;
        self.state.pending.insert(msg.id.clone(), msg.amount);
        ctx.kv().put("state", &self.state)?;
        let to = ctx.actor::<Self>(&msg.to);
        ctx.request(
            to,
            &msg.id,
            Credit {
                transfer_id: msg.id.clone(),
                amount: msg.amount,
            },
        )?;
        let retry = RetryCredit {
            transfer_id: msg.id.clone(),
            to: msg.to,
        };
        ctx.set_timer(&msg.id, ctx.now() + RETRY_AFTER, retry, 3)?;
        Ok(Empty {})
    }
}

impl Handler<Credit> for Account {
    async fn handle(&mut self, msg: Credit, ctx: &mut Ctx<Self>) -> Result<Credited> {
        if msg.amount < 0 {
            return Err(format!("{} is not an amount", msg.amount));
        }
        ctx.dep::<Arc<Seen>>()?
            .credits
            .fetch_add(1, Ordering::Relaxed);
        if self
            .state
            .applied
            .insert(msg.transfer_id.clone(), true)
            .is_none()
        {
            self.state.balance += msg.amount;
            ctx.kv().put("state", &self.state)?;
        }
        Ok(Credited {
            transfer_id: msg.transfer_id,
        })
    }
}

impl Handler<Response<Credit>> for Account {
    async fn handle(&mut self, response: Response<Credit>, ctx: &mut Ctx<Self>) -> Result<()> {
        ctx.dep::<Arc<Seen>>()?.responses.lock().unwrap().push((
            ctx.address().to_owned(),
            response.label.clone(),
            response.result.as_ref().err().cloned(),
        ));
        if let Ok(done) = response.result {
            self.state.pending.remove(&done.transfer_id);
            ctx.kv().put("state", &self.state)?;
            ctx.cancel_timer(&done.transfer_id)?;
        }
        Ok(())
    }
}

impl Handler<Timer<RetryCredit>> for Account {
    async fn handle(&mut self, timer: Timer<RetryCredit>, ctx: &mut Ctx<Self>) -> Result<()> {
        ctx.dep::<Arc<Seen>>()?
            .firings
            .fetch_add(1, Ordering::Relaxed);
        let retry = timer.payload;
        let amount = *self
            .state
            .pending
            .get(&retry.transfer_id)
            .ok_or("the timer names no pending transfer")?;
        let to = ctx.actor::<Self>(&retry.to);
        ctx.request(
            to,
            &retry.transfer_id,
            Credit {
                transfer_id: retry.transfer_id.clone(),
                amount,
            },
        )?;
        let name = retry.transfer_id.clone();
        ctx.set_timer(&name, ctx.now() + RETRY_AFTER, retry, 3)
    }
}

impl Handler<Sized> for Account {
    async fn handle(&mut self, msg: Sized, ctx: &mut Ctx<Self>) -> Result<Filled> {
        self.state.balance += 1;
        ctx.kv().put("state", &self.state)?;
        Ok(Filled {
            fill: vec![7; usize::try_from(msg.reply_bytes).unwrap()],
        })
    }
}

impl Handler<Grow> for Account {
    async fn handle(&mut self, msg: Grow, ctx: &mut Ctx<Self>) -> Result<Empty> {
        let fill = Filled {
            fill: vec![7; usize::try_from(msg.bytes).unwrap()],
        };
        ctx.kv().put("fill", &fill)?;
        Ok(Empty {})
    }
}

impl Handler<Stuck> for Account {
    async fn handle(&mut self, _: Stuck, _: &mut Ctx<Self>) -> Result<Empty> {
        tokio::time::sleep(Duration::from_secs(600)).await;
        Ok(Empty {})
    }
}

impl Handler<Slow> for Account {
    async fn handle(&mut self, msg: Slow, _: &mut Ctx<Self>) -> Result<Empty> {
        tokio::time::sleep(Duration::from_millis(msg.ms)).await;
        Ok(Empty {})
    }
}

impl Handler<AskStuck> for Account {
    async fn handle(&mut self, msg: AskStuck, ctx: &mut Ctx<Self>) -> Result<Empty> {
        let to = ctx.actor::<Self>(&msg.to);
        ctx.request(to, "stuck", Stuck {})?;
        Ok(Empty {})
    }
}

impl Handler<Response<Stuck>> for Account {
    async fn handle(&mut self, response: Response<Stuck>, ctx: &mut Ctx<Self>) -> Result<()> {
        if let Err(error) = response.result {
            ctx.dep::<Arc<Seen>>()?.stuck.lock().unwrap().push(error);
        }
        Ok(())
    }
}

/// The same declared name on a release that knows one more message, which is what a rolling deploy runs beside the old one.
mod newer {
    use super::*;

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Close {}
    impl prost::Name for Close {
        const NAME: &'static str = "Close";
        const PACKAGE: &'static str = "bank";
    }
    impl Message for Close {
        type Reply = Empty;
    }

    #[actor(name = "account", state_version = 1, handles(Close))]
    pub struct Account;
    impl Actor for Account {
        async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
            Ok(Self)
        }
    }
    impl Handler<Close> for Account {
        async fn handle(&mut self, _: Close, _: &mut Ctx<Self>) -> Result<Empty> {
            panic!("this test runs the handler on the node that lacks it");
        }
    }
}

/// A type no node in these tests registers.
#[actor(name = "stranger", handles(Read))]
struct Stranger;
impl Actor for Stranger {
    async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self)
    }
}
impl Handler<Read> for Stranger {
    async fn handle(&mut self, _: Read, _: &mut Ctx<Self>) -> Result<Holdings> {
        Ok(Holdings::default())
    }
}

// ---- What a cluster on one machine needs ----

/// A loopback bucket, a scratch folder and an authority, which outlive the nodes.
struct World {
    dir: PathBuf,
    endpoint: String,
    authority: Authority,
    seen: Arc<Seen>,
    stop: Option<oneshot::Sender<()>>,
    server: Option<JoinHandle<()>>,
}
impl World {
    fn new(name: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("transfer-{name}-{}", std::process::id()));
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
            seen: Arc::default(),
            stop: Some(stop),
            server: Some(server),
        }
    }
    fn builder(&self, node: u64) -> Builder {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        System::builder()
            .node(node)
            .bucket(client(&self.endpoint))
            .messaging(MessagingOptions::new(listener, self.authority.node()))
            .data_dir(self.dir.join(format!("node-{node}")))
            .provide(Here(node))
            .provide(self.seen.clone())
    }
    fn node(&self, node: u64) -> System {
        self.builder(node).register::<Account>().start().unwrap()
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

/// Read an actor, through a budget, since a node just started may not have its lease yet.
async fn read(system: &System, key: &str) -> Holdings {
    system
        .actor::<Account>(key)
        .send(Read {})
        .retrying()
        .await
        .unwrap()
}

/// Two nodes, each holding a lease, and a key whose actor lives on each.
async fn two_nodes(world: &World) -> ((System, String), (System, String)) {
    let (one, two) = (world.node(1), world.node(2));
    let (mut on_one, mut on_two) = (None, None);
    for key in 1..200 {
        let key = key.to_string();
        // The first load decides where an actor lives, so ask from the node it should stay on.
        match (&on_one, &on_two) {
            (None, _) if read(&one, &key).await.node == 1 => on_one = Some(key),
            (Some(_), None) if read(&two, &key).await.node == 2 => on_two = Some(key),
            (Some(_), Some(_)) => break,
            _ => {}
        }
    }
    (
        (one, on_one.expect("an actor on node 1")),
        (two, on_two.expect("an actor on node 2")),
    )
}

// ---- The tests ----

/// `cargo test -p temperd --test transfer`
#[tokio::test(flavor = "multi_thread")]
async fn the_transfer_crosses_two_nodes() {
    let world = World::new("crosses");
    let ((one, first), (two, second)) = two_nodes(&world).await;
    let one_ref = one.actor::<Account>(&first);
    let reply = one_ref.send(Deposit { amount: 100 }).await.unwrap();
    assert_eq!(reply.amount, 100);

    // Application code on the other node, so the call crosses too. The reply comes back before the credit is settled.
    two.actor::<Account>(&first)
        .send(Transfer {
            id: "t7".into(),
            to: second.clone(),
            amount: 10,
        })
        .await
        .unwrap();

    // The Response reached the actor that asked, on its node, under the label it gave, with no error.
    until("the Response reaches account 1", || {
        !world.seen.responses.lock().unwrap().is_empty()
    })
    .await;
    assert_eq!(
        world.seen.responses.lock().unwrap().as_slice(),
        [(format!("account/{first}"), "t7".to_owned(), None)]
    );

    let (from, to) = (read(&one, &first).await, read(&two, &second).await);
    assert_eq!((from.balance, from.pending, from.node), (90, 0, 1));
    assert_eq!((to.balance, to.pending, to.node), (10, 0, 2));
    assert_eq!(world.seen.credits.load(Ordering::Relaxed), 1);

    // The Response cancelled the timer, so it does not fire when its deadline passes.
    tokio::time::sleep(RETRY_AFTER + Duration::from_secs(1)).await;
    assert_eq!(world.seen.firings.load(Ordering::Relaxed), 0, "no timer");
    assert_eq!(read(&two, &second).await.balance, 10);

    assert_eq!(
        one.request_counts(),
        Counts {
            responses_sent: 1,
            responses_delivered: 1,
            ..Counts::default()
        }
    );
    assert_eq!(two.request_counts(), Counts::default());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_to_an_actor_on_the_same_node_gets_its_response() {
    let world = World::new("same");
    let one = world.node(1);
    let (first, second) = (one.actor::<Account>("a"), one.actor::<Account>("b"));
    first.send(Deposit { amount: 50 }).retrying().await.unwrap();
    first
        .send(Transfer {
            id: "t1".into(),
            to: "b".into(),
            amount: 20,
        })
        .await
        .unwrap();
    until("the Response arrives", || {
        !world.seen.responses.lock().unwrap().is_empty()
    })
    .await;
    assert_eq!(first.send(Read {}).await.unwrap().balance, 30);
    assert_eq!(first.send(Read {}).await.unwrap().pending, 0);
    assert_eq!(second.send(Read {}).await.unwrap().balance, 20);
}

/// The plan's A4. The Response says the handler failed, the receiver changed nothing, and the sender's work stays pending.
#[tokio::test(flavor = "multi_thread")]
async fn a_receivers_failure_comes_back_in_its_response() {
    let world = World::new("failure");
    let ((one, first), (two, second)) = two_nodes(&world).await;
    one.actor::<Account>(&first)
        .send(Transfer {
            id: "t2".into(),
            to: second.clone(),
            amount: -5,
        })
        .await
        .unwrap();
    until("the Response arrives", || {
        !world.seen.responses.lock().unwrap().is_empty()
    })
    .await;
    assert_eq!(
        world.seen.responses.lock().unwrap().as_slice(),
        [(
            format!("account/{first}"),
            "t2".to_owned(),
            Some(RequestError::Handler("-5 is not an amount".into()))
        )]
    );
    assert_eq!(read(&two, &second).await.balance, 0);
    assert_eq!(read(&one, &first).await.pending, 1);
}

/// A message's limit reaches the node that runs it, for a handler's message, and the Response says how it ended.
#[tokio::test(flavor = "multi_thread")]
async fn a_requests_limit_ends_a_stuck_handler_on_the_other_node() {
    let world = World::new("limit");
    let ((one, first), (_two, second)) = two_nodes(&world).await;
    one.actor::<Account>(&first)
        .send(AskStuck { to: second })
        .await
        .unwrap();
    until("the Response arrives", || {
        !world.seen.stuck.lock().unwrap().is_empty()
    })
    .await;
    let stuck = world.seen.stuck.lock().unwrap();
    assert!(
        matches!(stuck.as_slice(), [RequestError::Handler(_)]),
        "{stuck:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_calls_limit_ends_a_stuck_handler() {
    let world = World::new("call-limit");
    let one = world.node(1);
    let error = one
        .actor::<Account>("a")
        .send(Stuck {})
        .retrying()
        .await
        .unwrap_err();
    assert!(matches!(error, CallError::Handler(_)), "{error:?}");
}

/// A node takes its limit on a message from its own settings, so a reply over it fails its handler there, and nothing is saved.
#[tokio::test(flavor = "multi_thread")]
async fn a_reply_over_the_nodes_limit_fails_its_handler_and_rolls_back() {
    const LIMIT: usize = 16 * 1024;
    let world = World::new("reply-limit");
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut messaging = MessagingOptions::new(listener, world.authority.node());
    messaging.config.max_message_bytes = LIMIT;
    let one = world
        .builder(1)
        .messaging(messaging)
        .register::<Account>()
        .start()
        .unwrap();
    let error = one
        .actor::<Account>("a")
        .send(Sized {
            reply_bytes: LIMIT as u64,
        })
        .retrying()
        .await
        .unwrap_err();
    assert!(
        matches!(&error, CallError::Handler(why) if why.contains("over the limit")),
        "{error:?}"
    );
    assert_eq!(read(&one, "a").await.balance, 0);
    let fits = (LIMIT - REPLY_ROOM - 3) as u64;
    let filled = one
        .actor::<Account>("a")
        .send(Sized { reply_bytes: fits })
        .retrying()
        .await
        .unwrap();
    assert_eq!(filled.fill.len() as u64, fits);
    assert_eq!(read(&one, "a").await.balance, 1);
}

/// A message from a release that knows more is refused before any handler, on real nodes. Step 4 found this read as `Handler`.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_this_node_has_no_handler_for_is_refused_and_says_no_handler_ran() {
    let world = World::new("unknown");
    let old = world.node(1);
    let new = world
        .builder(2)
        .register::<newer::Account>()
        .start()
        .unwrap();
    let actor = old.actor::<Account>("a");
    actor.send(Deposit { amount: 7 }).retrying().await.unwrap();

    let error = new
        .actor::<newer::Account>("a")
        .send(newer::Close {})
        .await
        .unwrap_err();
    assert_eq!(
        error,
        CallError::NeverRan(NeverRan::Refused(RefuseReason::WrongRelease))
    );
    assert_eq!(
        old.unknown_names(),
        UnknownNames {
            messages: 0,
            timers: 0,
            types: 0
        },
        "nothing reached a dispatcher"
    );

    // Nothing changed.
    assert_eq!(actor.send(Read {}).await.unwrap().balance, 7);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_this_node_cannot_make_says_so_and_sends_nothing() {
    let world = World::new("cannot");
    let one = world.node(1);
    assert_eq!(
        one.actor::<Stranger>("a").send(Read {}).await.unwrap_err(),
        CallError::NotRegistered("stranger".into())
    );
    let no_system = ActorRef::<Account>::new("a")
        .send(Read {})
        .await
        .unwrap_err();
    assert!(
        matches!(&no_system, CallError::NotRegistered(e) if e.contains("came from no `System`")),
        "{no_system:?}"
    );
    let long = "k".repeat(MAX_ADDRESS_BYTES);
    assert_eq!(
        one.actor::<Account>(&long).send(Read {}).await.unwrap_err(),
        CallError::NeverRan(NeverRan::TooLarge)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_timeout_ends_the_wait_and_the_message_still_runs() {
    let world = World::new("timeout");
    let one = world.node(1);
    let actor = one.actor::<Account>("a");
    actor.send(Read {}).retrying().await.unwrap();
    assert_eq!(
        actor
            .send(Slow { ms: 2_000 })
            .timeout(Duration::from_millis(200))
            .await
            .unwrap_err(),
        CallError::TimedOut
    );
    // The handler is still running, and its actor serves one message at a time.
    let began = Instant::now();
    actor.send(Read {}).await.unwrap();
    assert!(began.elapsed() >= Duration::from_millis(500));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_does_nothing_until_it_is_polled() {
    let world = World::new("polled");
    let one = world.node(1);
    let actor = one.actor::<Account>("a");
    actor.send(Deposit { amount: 1 }).retrying().await.unwrap();
    drop(actor.send(Deposit { amount: 100 }));
    assert_eq!(actor.send(Read {}).await.unwrap().balance, 1);
}

/// At production's 300 s an actor would stay loaded for the whole test, so a second activation shows the setting arrived.
#[tokio::test(flavor = "multi_thread")]
async fn a_builders_idle_time_reaches_the_node() {
    let world = World::new("idle");
    let one = world
        .builder(1)
        .idle_after(Duration::from_millis(100))
        .register::<Account>()
        .start()
        .unwrap();
    let actor = one.actor::<Account>("a");
    actor.send(Deposit { amount: 3 }).retrying().await.unwrap();
    until("the idle actor unloads", || {
        world.seen.activations.load(Ordering::Relaxed) == 1
    })
    .await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(actor.send(Read {}).await.unwrap().balance, 3);
    assert_eq!(world.seen.activations.load(Ordering::Relaxed), 2);
}

/// A timer on an actor nobody has loaded comes due within the scan the builder set. Production's scan is 60 s.
#[tokio::test(flavor = "multi_thread")]
async fn a_builders_timer_scan_reaches_the_node() {
    let world = World::new("scan");
    let one = world
        .builder(1)
        .idle_after(Duration::from_millis(100))
        .timer_scan(TimerScan {
            every: Duration::from_millis(200),
            scanner_renew: Duration::from_millis(200),
            scanner_expiry: Duration::from_secs(2),
            rewake: Duration::from_millis(200),
            rewake_cap: Duration::from_secs(1),
        })
        .register::<Account>()
        .start()
        .unwrap();
    // The credit fails, so the transfer stays pending, its timer stays set, and the actor goes quiet and unloads.
    read(&one, "a").await;
    one.actor::<Account>("a")
        .send(Transfer {
            id: "t".into(),
            to: "b".into(),
            amount: -1,
        })
        .await
        .unwrap();
    let began = Instant::now();
    until("the timer fires", || {
        world.seen.firings.load(Ordering::Relaxed) > 0
    })
    .await;
    assert!(
        began.elapsed() < Duration::from_secs(40),
        "{:?}",
        began.elapsed()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_builders_threads_reach_the_node() {
    let world = World::new("threads");
    let one = world
        .builder(1)
        .threads(Threads {
            handlers: 2,
            ..Threads::default()
        })
        .register::<Account>()
        .start()
        .unwrap();
    let reads = (0..64).map(|key| {
        let actor = one.actor::<Account>(&key.to_string());
        async move { actor.send(Read {}).retrying().await.unwrap() }
    });
    for read in reads.map(tokio::spawn).collect::<Vec<_>>() {
        read.await.unwrap();
    }
    let threads = world.seen.threads.lock().unwrap().len();
    assert!((1..=2).contains(&threads), "{threads}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_builders_mailbox_limit_reaches_the_node() {
    let world = World::new("mailbox");
    let one = world
        .builder(1)
        .mailbox_limit(1)
        .register::<Account>()
        .start()
        .unwrap();
    let actor = one.actor::<Account>("a");
    read(&one, "a").await;
    let calls = (0..8).map(|_| {
        let call = actor.send(Slow { ms: 300 });
        tokio::spawn(async move { call.await })
    });
    let mut full = 0;
    for call in calls.collect::<Vec<_>>() {
        if call.await.unwrap()
            == Err(CallError::NeverRan(NeverRan::Refused(
                RefuseReason::MailboxFull,
            )))
        {
            full += 1;
        }
    }
    assert!(full > 0, "a limit of 1 refused none of 8");
}

/// One actor is loaded and busy. With a limit of one nothing can be put out to make room, and no other node has room, so a second
/// actor waits for the first to finish. An idle actor is put out at once.
#[tokio::test(flavor = "multi_thread")]
async fn a_builders_loaded_limit_reaches_the_node() {
    let world = World::new("loaded");
    let one = world
        .builder(1)
        .max_loaded_actors(1)
        .register::<Account>()
        .start()
        .unwrap();
    read(&one, "a").await;
    let began = std::time::Instant::now();
    let busy = one.actor::<Account>("a").send(Slow { ms: 2_000 });
    let busy = tokio::spawn(async move { busy.await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(read(&one, "b").await.node, 1);
    assert!(
        began.elapsed() >= Duration::from_secs(2),
        "the second actor ran beside the first after {:?}",
        began.elapsed()
    );
    busy.await.unwrap().unwrap();
    let began = std::time::Instant::now();
    assert_eq!(read(&one, "a").await.node, 1);
    assert!(began.elapsed() < Duration::from_secs(2));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_builders_storage_limit_fails_the_handler_that_passes_it() {
    let world = World::new("storage");
    let one = world
        .builder(1)
        .storage(Storage {
            max_actor_bytes: 1 << 20,
            ..Storage::default()
        })
        .register::<Account>()
        .start()
        .unwrap();
    let actor = one.actor::<Account>("a");
    actor.send(Grow { bytes: 1_000 }).retrying().await.unwrap();
    let error = actor.send(Grow { bytes: 2 << 20 }).await.unwrap_err();
    assert!(matches!(error, CallError::Handler(_)), "{error:?}");
    // The actor is as it was.
    assert_eq!(read(&one, "a").await.balance, 0);
}

#[test]
fn a_start_says_which_setting_it_lacks() {
    let world = World::new("settings");
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let options = MessagingOptions::new(listener, world.authority.node());
    let error = System::builder()
        .register::<Account>()
        .node(1)
        .messaging(options)
        .start()
        .unwrap_err();
    assert_eq!(error, StartError::Missing("`bucket`"));
    assert!(error.to_string().contains("bucket"));
}
