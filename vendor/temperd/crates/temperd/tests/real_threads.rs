//! The plan's transfer through `System`, on real threads, real files and gRPC with mutual TLS, with a node's process killed by
//! SIGKILL at a point the test chooses. A killed node is a process of its own, which this binary starts as `node_process`, and
//! the other nodes run here. Handlers keep a journal on disk, which outlives a kill, and hold a credit back while a file exists.
//!
//! `apps/bank-actor` kills a node at a time its script does not choose, under load, against LocalStack, and reads the outcome from
//! rows. These choose the moment, and read what each handler saw.
//!
//! The rest is the node's identity: what a start costs, and what two processes with one node number do to each other.
#[path = "authority/mod.rs"]
mod authority;
#[path = "bank/mod.rs"]
mod bank;
use authority::Authority;
use bank::*;
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use temperd::*;
use temperd_loopback::{Store, client};
use temperd_ownership::boot::boot_key;
use temperd_ownership::store::{Condition, Operation, Response as StoreResponse};
use temperd_ownership::{Lease, Owner, Process, lease_key, owner_key};
use temperd_runtime::spawn;
use tokio::sync::oneshot;

// ---- What the author writes ----

/// Asks an actor what it holds and where it runs.
#[derive(Clone, PartialEq, prost::Message)]
struct Read {}
#[derive(Clone, PartialEq, prost::Message)]
struct Holdings {
    #[prost(int64, tag = "1")]
    balance: i64,
    #[prost(uint64, tag = "2")]
    pending: u64,
    #[prost(uint64, tag = "3")]
    applied: u64,
    #[prost(uint64, tag = "4")]
    node: u64,
}
impl prost::Name for Read {
    const NAME: &'static str = "Read";
    const PACKAGE: &'static str = "bank";
}
impl Message for Read {
    type Reply = Holdings;
}

/// Which node a context is on, and which process of it.
struct Here {
    node: u64,
    process: String,
}
/// How long a transfer waits before it sends its credit again.
struct RetryAfter(Duration);

/// A folder that outlives any one node.
struct Folder(PathBuf);
impl Folder {
    fn note(&self, line: &str) -> Result<()> {
        let mut journal = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.0.join("journal"))
            .map_err(|e| e.to_string())?;
        journal
            .write_all(format!("{line}\n").as_bytes())
            .map_err(|e| e.to_string())
    }
    fn held(&self, id: &str) -> bool {
        self.0.join(format!("hold-{id}")).exists()
    }
}

#[actor(name = "account", state_version = 1, handles(
    Deposit, Read, Transfer, Credit, Response<Credit>, Timer<RetryCredit>
))]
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
        let here = ctx.dep::<Here>()?;
        ctx.dep::<Folder>()?
            .note(&format!("deposit {} {}", here.node, here.process))?;
        Ok(Balance {
            amount: self.state.balance,
        })
    }
}

impl Handler<Read> for Account {
    async fn handle(&mut self, _: Read, ctx: &mut Ctx<Self>) -> Result<Holdings> {
        Ok(Holdings {
            balance: self.state.balance,
            pending: self.state.pending.len() as u64,
            applied: self.state.applied.len() as u64,
            node: ctx.dep::<Here>()?.node,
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
        let after = ctx.dep::<RetryAfter>()?.0;
        ctx.set_timer(&msg.id, ctx.now() + after, retry, 3)?;
        Ok(Empty {})
    }
}

impl Handler<Credit> for Account {
    async fn handle(&mut self, msg: Credit, ctx: &mut Ctx<Self>) -> Result<Credited> {
        let node = ctx.dep::<Here>()?.node;
        let folder = ctx.dep::<Folder>()?;
        folder.note(&format!("credit-began {node} {}", msg.transfer_id))?;
        while folder.held(&msg.transfer_id) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let kind = if self
            .state
            .applied
            .insert(msg.transfer_id.clone(), true)
            .is_none()
        {
            self.state.balance += msg.amount;
            ctx.kv().put("state", &self.state)?;
            "new"
        } else {
            "repeat"
        };
        folder.note(&format!("credit-ended {node} {} {kind}", msg.transfer_id))?;
        Ok(Credited {
            transfer_id: msg.transfer_id,
        })
    }
}

impl Handler<Response<Credit>> for Account {
    async fn handle(&mut self, response: Response<Credit>, ctx: &mut Ctx<Self>) -> Result<()> {
        let how = match &response.result {
            Ok(_) => "reply",
            Err(RequestError::Handler(_)) => "handler",
            Err(RequestError::NeverRan(_)) => "never-ran",
            Err(RequestError::Unknown(_)) => "unknown",
            Err(RequestError::BadReply(_)) => "bad-reply",
        };
        ctx.dep::<Folder>()?.note(&format!(
            "response {} {} {how}",
            ctx.dep::<Here>()?.node,
            response.label
        ))?;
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
        let retry = timer.payload;
        ctx.dep::<Folder>()?.note(&format!(
            "fired {} {}",
            ctx.dep::<Here>()?.node,
            retry.transfer_id
        ))?;
        let Some(&amount) = self.state.pending.get(&retry.transfer_id) else {
            return Ok(());
        };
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
        let after = ctx.dep::<RetryAfter>()?.0;
        ctx.set_timer(&name, ctx.now() + after, retry, 3)
    }
}

// ---- A cluster of threads and processes ----

/// How a node is set up, in this process or another.
struct Setup {
    node: u64,
    process: String,
    folder: PathBuf,
    endpoint: String,
    data: PathBuf,
    tls: Tls,
    retry_after: Duration,
}
impl Setup {
    fn builder(self) -> Builder {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        System::builder()
            .node(self.node)
            .bucket(client(&self.endpoint))
            .messaging(MessagingOptions::new(listener, self.tls))
            .data_dir(self.data)
            .timer_scan(TimerScan {
                every: Duration::from_millis(500),
                scanner_renew: Duration::from_millis(500),
                scanner_expiry: Duration::from_secs(3),
                rewake: Duration::from_secs(1),
                rewake_cap: Duration::from_secs(3),
            })
            .provide(Here {
                node: self.node,
                process: self.process,
            })
            .provide(Folder(self.folder))
            .provide(RetryAfter(self.retry_after))
            .register::<Account>()
    }
}

const RETRY_AFTER: Duration = Duration::from_secs(4);
/// How long a step may take on a busy machine before the test calls it lost.
const PATIENCE: Duration = Duration::from_secs(90);

/// A loopback bucket, a folder and an authority, which outlive the nodes.
struct World {
    dir: PathBuf,
    endpoint: String,
    authority: Authority,
    store: Store,
    stop: Option<oneshot::Sender<()>>,
    server: Option<JoinHandle<()>>,
}
impl World {
    fn new(name: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("real-threads-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let store = Store::default();
        let serving = store.clone();
        let (stop, stopped) = oneshot::channel();
        let server = spawn::thread("loopback".into(), move || {
            serving.serve_blocking(listener, stopped);
        })
        .unwrap();
        Self {
            dir,
            endpoint,
            authority: Authority::new(),
            store,
            stop: Some(stop),
            server: Some(server),
        }
    }
    fn setup(&self, node: u64, process: &str, data: &str, tls: Tls) -> Setup {
        Setup {
            node,
            process: process.to_owned(),
            folder: self.dir.clone(),
            endpoint: self.endpoint.clone(),
            data: self.dir.join(data),
            tls,
            retry_after: RETRY_AFTER,
        }
    }
    /// A node on threads in this process.
    fn node(&self, node: u64) -> System {
        let process = format!("here-{node}");
        self.setup(node, &process, &process, self.authority.node())
            .builder()
            .start()
            .unwrap()
    }
    /// A node in a process of its own, with files of its own or shared with another.
    fn process(&self, node: u64, name: &str, data: &str) -> NodeProcess {
        NodeProcess::start(self, node, name, data)
    }
    fn journal(&self) -> Vec<String> {
        fs::read_to_string(self.dir.join("journal"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
    fn hold(&self, id: &str) {
        fs::write(self.dir.join(format!("hold-{id}")), b"").unwrap();
    }
    fn release(&self, id: &str) {
        fs::remove_file(self.dir.join(format!("hold-{id}"))).unwrap();
    }
    async fn get<T: serde::de::DeserializeOwned>(&self, key: &str) -> Option<T> {
        match client(&self.endpoint).execute(&Operation::get(key)).await {
            StoreResponse::Found { bytes, .. } => Some(serde_json::from_slice(&bytes).unwrap()),
            StoreResponse::Missing => None,
            other => panic!("{key}: {other:?}"),
        }
    }
    async fn boots(&self, node: u64) -> u64 {
        let counter: serde_json::Value = self.get(&boot_key(node)).await.unwrap();
        counter["boot"].as_u64().unwrap()
    }
    /// Who holds the lease of a node right now.
    async fn lease(&self, node: u64) -> Lease {
        self.get(&lease_key(node)).await.unwrap()
    }
    /// How a request reached the store, for one key.
    fn requests_for(&self, key: &str) -> Vec<String> {
        self.store
            .requests()
            .into_iter()
            .filter(|l| l.key == key)
            .map(|l| l.method.to_string())
            .collect()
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
        let _ = fs::remove_dir_all(&self.dir);
    }
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !done() {
        assert!(Instant::now() < deadline, "{what}: not within {PATIENCE:?}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Reads an actor through this node until the condition holds. A read can end as never-ran while an actor moves.
async fn read_until(
    system: &System,
    key: &str,
    what: &str,
    done: impl Fn(&Holdings) -> bool,
) -> Holdings {
    let deadline = Instant::now() + PATIENCE;
    loop {
        let read = system.actor::<Account>(key).send(Read {}).retrying().await;
        if let Ok(holdings) = &read
            && done(holdings)
        {
            return holdings.clone();
        }
        assert!(
            Instant::now() < deadline,
            "{what}: not within {PATIENCE:?}, last read {read:?}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// A key whose actor lives on this node. The first load decides where an actor lives, so ask from the node it should stay on.
/// Wait for a node to be ready, and fail rather than hang if it never says so.
async fn ready(system: &System) -> std::result::Result<(), Stopped> {
    tokio::time::timeout(PATIENCE, system.ready())
        .await
        .expect("the node never said it was ready")
}

async fn key_on(system: &System, node: u64, prefix: &str) -> String {
    ready(system).await.unwrap();
    for n in 0..500 {
        let key = format!("{prefix}{n}");
        let read = system.actor::<Account>(&key).send(Read {}).retrying().await;
        if read.is_ok_and(|holdings| holdings.node == node) {
            return key;
        }
    }
    panic!("no actor landed on node {node}");
}

const PROCESS: &str = "TEMPERD_TEST_NODE";

/// A node in another process, which this test binary is. It takes a command on each line, and ends when the input ends.
struct NodeProcess {
    child: Child,
    input: ChildStdin,
    lines: Arc<Mutex<Vec<String>>>,
    node: u64,
}
impl NodeProcess {
    fn start(world: &World, node: u64, name: &str, data: &str) -> Self {
        let tls = world.authority.node();
        let tls_file = |ending: &str, bytes: &[u8]| {
            let path = world.dir.join(format!("{name}.{ending}"));
            fs::write(&path, bytes).unwrap();
            path
        };
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "node_process",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(
                PROCESS,
                [
                    node.to_string(),
                    name.to_owned(),
                    world.dir.display().to_string(),
                    world.endpoint.clone(),
                    world.dir.join(data).display().to_string(),
                    tls_file("ca", &tls.authority).display().to_string(),
                    tls_file("pem", &tls.certificate).display().to_string(),
                    tls_file("key", &tls.key).display().to_string(),
                ]
                .join("\n"),
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let lines: Arc<Mutex<Vec<String>>> = Arc::default();
        let input = child.stdin.take().unwrap();
        let gather = |from: Box<dyn std::io::Read + Send>| {
            let lines = lines.clone();
            spawn::thread("output".into(), move || {
                for line in BufReader::new(from).lines() {
                    let Ok(line) = line else { return };
                    lines.lock().unwrap().push(line);
                }
            })
            .unwrap();
        };
        gather(Box::new(child.stdout.take().unwrap()));
        gather(Box::new(child.stderr.take().unwrap()));
        Self {
            child,
            input,
            lines,
            node,
        }
    }
    fn says(&self, text: &str) -> Option<String> {
        self.lines
            .lock()
            .unwrap()
            .iter()
            .find(|line| line.contains(text))
            .cloned()
    }
    async fn wait_for(&self, text: &str) -> String {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if let Some(line) = self.says(text) {
                return line;
            }
            if Instant::now() >= deadline {
                let lines = self.lines.lock().unwrap().clone();
                panic!("{text:?} not within {PATIENCE:?}: {lines:?}");
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
    /// Ask this process to find a key whose actor lives on it.
    async fn key_here(&mut self, prefix: &str) -> String {
        writeln!(self.input, "key {prefix}").unwrap();
        let line = self.wait_for(&format!("KEY {prefix}")).await;
        line.rsplit(' ').next().unwrap().to_owned()
    }
    /// Ask this process to read an actor through its own node, and say how the call ended.
    async fn read_here(&mut self, key: &str) -> String {
        writeln!(self.input, "read {key}").unwrap();
        self.wait_for(&format!("READ {key} ")).await
    }
    /// SIGKILL.
    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
    /// Stop every thread of this process where it is, or let them go on, with its clocks still running.
    fn freeze(&self, frozen: bool) {
        let signal = if frozen { "-STOP" } else { "-CONT" };
        let sent = Command::new("kill")
            .args([signal, &self.child.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success(), "kill {signal}: {sent:?}");
    }
    fn boot(&self) -> u64 {
        let line = self
            .says(&format!("temperd: node {} boot ", self.node))
            .expect("a start logs its boot number");
        line.split(' ').nth(4).unwrap().parse().unwrap()
    }
}
impl Drop for NodeProcess {
    fn drop(&mut self) {
        self.kill();
    }
}

/// What runs in a node's own process. Ignored, because only `NodeProcess` means to run it.
#[test]
#[ignore = "a node's process, which the other tests here start"]
fn node_process() {
    let Ok(settings) = std::env::var(PROCESS) else {
        return;
    };
    let settings: Vec<&str> = settings.lines().collect();
    let [node, name, folder, endpoint, data, ca, certificate, key] = settings.as_slice() else {
        panic!("{settings:?}");
    };
    let node: u64 = node.parse().unwrap();
    let setup = Setup {
        node,
        process: (*name).to_owned(),
        folder: folder.into(),
        endpoint: (*endpoint).to_owned(),
        data: data.into(),
        tls: Tls {
            authority: fs::read(ca).unwrap(),
            certificate: fs::read(certificate).unwrap(),
            key: fs::read(key).unwrap(),
        },
        retry_after: RETRY_AFTER,
    };
    let system = setup.builder().start().unwrap();
    let tasks = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let waiting = system.clone();
    tasks.spawn(async move {
        if waiting.ready().await.is_ok() {
            println!("READY");
        }
    });
    let listening = system.clone();
    tasks.spawn(async move {
        println!("HEARD {}", listening.stopped().await);
    });
    for line in BufReader::new(std::io::stdin()).lines() {
        let line = line.unwrap();
        let words: Vec<&str> = line.split(' ').collect();
        match words.as_slice() {
            ["key", prefix] => {
                let key = tasks.block_on(key_on(&system, node, prefix));
                println!("KEY {prefix} {key}");
            }
            ["read", key] => {
                let read =
                    tasks.block_on(async { system.actor::<Account>(key).send(Read {}).await });
                println!("READ {key} {read:?}");
            }
            other => panic!("{other:?}"),
        }
    }
    // The input ended, so whoever started this process has gone, and nothing stays behind it.
    std::process::exit(0);
}

fn count(journal: &[String], line: &str) -> usize {
    journal.iter().filter(|l| *l == line).count()
}

/// Nothing in the journal says a Response or a firing came from this node after it died, and a Response came elsewhere.
fn settled_elsewhere(journal: &[String], dead: u64, id: &str) {
    assert!(
        journal
            .iter()
            .any(|l| l.starts_with("response ") && l.ends_with(&format!(" {id} reply"))),
        "no Response with a reply for {id}: {journal:#?}"
    );
    assert!(
        !journal.contains(&format!("response {dead} {id} reply")),
        "{journal:#?}"
    );
}

// ---- The transfer, with a node killed ----

/// The sender's node dies with its credit running on another node. The credit finishes and its answer has nobody to reach. The
/// actor moves, its timer fires on a node that was never told about the request, and the repeat is recognised.
#[tokio::test(flavor = "multi_thread")]
async fn the_senders_node_is_killed_with_its_credit_running() {
    let world = World::new("sender");
    let mut victim = world.process(1, "victim", "victim");
    let (two, three) = (world.node(2), world.node(3));
    let from = victim.key_here("from").await;
    let to = key_on(&two, 2, "to").await;
    two.actor::<Account>(&from)
        .send(Deposit { amount: 100 })
        .retrying()
        .await
        .unwrap();

    world.hold("t1");
    two.actor::<Account>(&from)
        .send(Transfer {
            id: "t1".into(),
            to: to.clone(),
            amount: 10,
        })
        .await
        .unwrap();
    until("the credit starts on node 2", || {
        world.journal().contains(&"credit-began 2 t1".to_owned())
    })
    .await;
    victim.kill();
    world.release("t1");

    let sender = read_until(&three, &from, "the transfer settles", |h| h.pending == 0).await;
    let receiver = read_until(&three, &to, "the receiver answers", |_| true).await;
    assert_ne!(sender.node, 1);
    assert_eq!((sender.balance, sender.pending), (90, 0));
    assert_eq!((receiver.balance, receiver.applied), (10, 1));

    let journal = world.journal();
    println!("{journal:#?}");
    assert_eq!(count(&journal, "credit-ended 2 t1 new"), 1, "{journal:#?}");
    assert!(
        journal
            .iter()
            .any(|l| l.starts_with("credit-ended") && l.ends_with("t1 repeat")),
        "the timer's request found the credit already applied: {journal:#?}"
    );
    assert!(
        journal
            .iter()
            .any(|l| l.starts_with("fired ") && l.ends_with(" t1") && !l.starts_with("fired 1 ")),
        "the timer fired on a node that lived: {journal:#?}"
    );
    settled_elsewhere(&journal, 1, "t1");
    // No Response came from the forgotten request, only from the timer's.
    assert_eq!(
        three.request_counts().responses_lost + two.request_counts().responses_lost,
        0
    );
}

/// The receiver's node dies with the credit running and nothing saved. The sender hears unknown, and only its timer can finish the
/// transfer, once the receiver has moved. The first credit left nothing, so the second is new.
#[tokio::test(flavor = "multi_thread")]
async fn the_receivers_node_is_killed_with_its_credit_running() {
    let world = World::new("receiver");
    let mut victim = world.process(1, "victim", "victim");
    let (two, three) = (world.node(2), world.node(3));
    let to = victim.key_here("to").await;
    let from = key_on(&two, 2, "from").await;
    two.actor::<Account>(&from)
        .send(Deposit { amount: 100 })
        .await
        .unwrap();

    world.hold("t2");
    three
        .actor::<Account>(&from)
        .send(Transfer {
            id: "t2".into(),
            to: to.clone(),
            amount: 10,
        })
        .retrying()
        .await
        .unwrap();
    until("the credit starts on node 1", || {
        world.journal().contains(&"credit-began 1 t2".to_owned())
    })
    .await;
    victim.kill();
    world.release("t2");

    let sender = read_until(&three, &from, "the transfer settles", |h| h.pending == 0).await;
    let receiver = read_until(&three, &to, "the receiver answers", |_| true).await;
    assert_ne!(receiver.node, 1);
    assert_eq!((sender.balance, sender.pending, sender.node), (90, 0, 2));
    assert_eq!((receiver.balance, receiver.applied), (10, 1));

    let journal = world.journal();
    println!("{journal:#?}");
    let responses: Vec<&String> = journal
        .iter()
        .filter(|l| l.starts_with("response 2 t2"))
        .collect();
    assert_eq!(
        responses.first().map(|l| l.as_str()),
        Some("response 2 t2 unknown"),
        "a kill with the handler running can only say a handler may have run: {journal:#?}"
    );
    assert_eq!(
        responses.last().map(|l| l.as_str()),
        Some("response 2 t2 reply")
    );
    assert_eq!(
        journal
            .iter()
            .filter(|l| l.starts_with("credit-ended") && l.ends_with("t2 new"))
            .count(),
        1,
        "{journal:#?}"
    );
    assert!(!journal.contains(&"credit-ended 1 t2 new".to_owned()));
}

/// The receiver's node dies after its credit committed on its own disk, with its upload held back by the bucket. The sender never
/// hears a reply for a credit that was not durable. The new owner restores without it, so the timer's credit is new again, and
/// the money arrives once.
#[tokio::test(flavor = "multi_thread")]
async fn the_receivers_node_is_killed_with_its_credit_committed_and_not_saved() {
    let world = World::new("unsaved");
    let mut victim = world.process(1, "victim", "victim");
    let (two, three) = (world.node(2), world.node(3));
    let to = victim.key_here("to").await;
    let from = key_on(&two, 2, "from").await;
    two.actor::<Account>(&from)
        .send(Deposit { amount: 100 })
        .await
        .unwrap();
    // Hold back this actor's uploads. Its record was written long ago, and its next write is the new owner's, after these go.
    world
        .store
        .delay(Some("PUT"), &format!("account%2F{to}"), 120_000);

    two.actor::<Account>(&from)
        .send(Transfer {
            id: "t3".into(),
            to: to.clone(),
            amount: 10,
        })
        .await
        .unwrap();
    until("the credit runs on node 1", || {
        world
            .journal()
            .contains(&"credit-ended 1 t3 new".to_owned())
    })
    .await;
    // Long enough for a commit on the node's own disk, and for a reply if one could leave.
    tokio::time::sleep(Duration::from_millis(1_000)).await;
    assert!(
        !world.journal().iter().any(|l| l.starts_with("response ")),
        "a reply left before its credit was durable: {:#?}",
        world.journal()
    );
    victim.kill();
    world.store.no_delays();

    let sender = read_until(&three, &from, "the transfer settles", |h| h.pending == 0).await;
    let receiver = read_until(&three, &to, "the receiver answers", |h| h.applied == 1).await;
    assert_eq!((sender.balance, sender.pending), (90, 0));
    assert_eq!((receiver.balance, receiver.applied), (10, 1));
    assert_ne!(receiver.node, 1);

    let journal = world.journal();
    println!("{journal:#?}");
    assert_eq!(
        journal
            .iter()
            .filter(|l| l.starts_with("credit-ended") && l.ends_with("t3 new"))
            .count(),
        2,
        "the first credit was lost with its node, and the timer's ran as new: {journal:#?}"
    );
}

/// A killed node starts again with its number and its disk, with a higher boot number, and has its lease back with no wait. Its
/// transfer's timer finishes the transfer.
#[tokio::test(flavor = "multi_thread")]
async fn a_killed_node_restarts_with_a_higher_boot_number_and_its_transfer_settles() {
    let world = World::new("restart");
    let mut victim = world.process(1, "first", "disk");
    let two = world.node(2);
    let from = victim.key_here("from").await;
    let to = key_on(&two, 2, "to").await;
    two.actor::<Account>(&from)
        .send(Deposit { amount: 100 })
        .retrying()
        .await
        .unwrap();
    assert_eq!(victim.boot(), 1);

    world.hold("t4");
    two.actor::<Account>(&from)
        .send(Transfer {
            id: "t4".into(),
            to: to.clone(),
            amount: 10,
        })
        .await
        .unwrap();
    until("the credit starts on node 2", || {
        world.journal().contains(&"credit-began 2 t4".to_owned())
    })
    .await;
    victim.kill();
    let dead_lease = world.lease(1).await;
    assert_eq!(dead_lease.holder.boot, 1);

    let began = Instant::now();
    let again = world.process(1, "second", "disk");
    again.wait_for("READY").await;
    assert_eq!(world.lease(1).await.holder.boot, 2);
    println!("the lease was taken {:?} after the start", began.elapsed());
    // Far less than the 10 s a dead lease has left, because a restart does not wait for its own node's lease.
    assert!(
        began.elapsed() < Duration::from_secs(8),
        "{:?}",
        began.elapsed()
    );
    assert_eq!(again.boot(), 2);
    assert_eq!(
        world.requests_for(&boot_key(1)),
        ["GET", "PUT", "GET", "PUT"]
    );
    assert_eq!(world.boots(1).await, 2);
    world.release("t4");

    let sender = read_until(&two, &from, "the transfer settles", |h| h.pending == 0).await;
    let receiver = read_until(&two, &to, "the receiver answers", |_| true).await;
    assert_eq!((sender.balance, sender.pending), (90, 0));
    assert_eq!((receiver.balance, receiver.applied), (10, 1));
}

/// Sets up a request whose credit is running on node 2, and hands off the actor that asked. Returns the nodes and its two keys.
async fn handed_off_with_a_credit_running(
    world: &World,
    retry_after: Duration,
) -> (System, System, System, String, String) {
    let start = |node| {
        let process = format!("here-{node}");
        let mut setup = world.setup(node, &process, &process, world.authority.node());
        setup.retry_after = retry_after;
        setup.builder().start().unwrap()
    };
    let (one, two, three) = (start(1), start(2), start(3));
    let from = key_on(&one, 1, "from").await;
    let to = key_on(&two, 2, "to").await;
    one.actor::<Account>(&from)
        .send(Deposit { amount: 100 })
        .await
        .unwrap();
    world.hold("t5");
    one.actor::<Account>(&from)
        .send(Transfer {
            id: "t5".into(),
            to: to.clone(),
            amount: 10,
        })
        .await
        .unwrap();
    until("the credit starts on node 2", || {
        world.journal().contains(&"credit-began 2 t5".to_owned())
    })
    .await;
    one.shutdown();
    let deadline = Instant::now() + PATIENCE;
    loop {
        let owner: Owner = world
            .get(&owner_key(&format!("account/{from}")))
            .await
            .unwrap();
        if owner.holder.is_none() {
            break;
        }
        assert!(Instant::now() < deadline, "the handoff did not finish");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    (one, two, three, from, to)
}

/// A `Response` is an ordinary message to an address. The actor that asked moved to node 3 while its credit ran, and the node it
/// left, which is shutting down, still carries the answer there. The timer is far away, so nothing else could finish this.
#[tokio::test(flavor = "multi_thread")]
async fn a_response_follows_an_actor_a_planned_shutdown_moved() {
    let world = World::new("moved");
    let (one, _two, three, from, _to) =
        handed_off_with_a_credit_running(&world, Duration::from_secs(600)).await;
    let moved = read_until(&three, &from, "the actor moves to node 3", |_| true).await;
    assert_eq!((moved.node, moved.pending), (3, 1));
    world.release("t5");
    let sender = read_until(&three, &from, "the Response settles it", |h| h.pending == 0).await;
    assert_eq!((sender.balance, sender.node), (90, 3));
    let journal = world.journal();
    println!("{journal:#?}");
    assert_eq!(count(&journal, "response 3 t5 reply"), 1, "{journal:#?}");
    assert_eq!(count(&journal, "credit-ended 2 t5 new"), 1, "{journal:#?}");
    assert!(
        !journal.iter().any(|l| l.starts_with("fired ")),
        "{journal:#?}"
    );
    assert_eq!(one.request_counts().responses_delivered, 1);
}

/// If nothing moves the actor first, the node it left goes to another node once it has refused the `Response` itself. The timer is far
/// away, so nothing else could finish this. A deploy goes through this path every time.
#[tokio::test(flavor = "multi_thread")]
async fn a_response_to_an_actor_nobody_has_picked_up_goes_to_another_node() {
    let world = World::new("lost-in-handoff");
    let (one, _two, three, from, _to) =
        handed_off_with_a_credit_running(&world, Duration::from_secs(600)).await;
    world.release("t5");
    let began = Instant::now();
    while one.request_counts().responses_delivered == 0 {
        assert!(
            one.request_counts().responses_lost == 0 && began.elapsed() < PATIENCE,
            "{:?}",
            one.request_counts()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    println!(
        "delivered {:?} after the credit ended: {:?}",
        began.elapsed(),
        one.request_counts()
    );
    let sender = read_until(&three, &from, "the Response settles it", |h| h.pending == 0).await;
    assert_eq!(sender.balance, 90);
    assert_ne!(sender.node, 1);
    // Long enough for a second copy, if there were one, to have shown up behind the first.
    tokio::time::sleep(Duration::from_secs(1)).await;
    let journal = world.journal();
    println!("{journal:#?}");
    let responses: Vec<&String> = journal
        .iter()
        .filter(|l| l.starts_with("response "))
        .collect();
    assert_eq!(
        responses,
        [&format!("response {} t5 reply", sender.node)],
        "one handler on one node: {journal:#?}"
    );
    assert_eq!(count(&journal, "credit-ended 2 t5 new"), 1, "{journal:#?}");
    assert!(
        !journal.iter().any(|l| l.starts_with("fired ")),
        "{journal:#?}"
    );
    assert_eq!(one.request_counts().responses_lost, 0);
}

/// The transport has no plain-text path and checks both sides, so a node holding a certificate from another authority cannot reach
/// a cluster that shares its bucket, and the call says it never ran.
#[tokio::test(flavor = "multi_thread")]
async fn a_node_from_another_authority_cannot_reach_a_node() {
    let world = World::new("authority");
    let one = world.node(1);
    let key = key_on(&one, 1, "a").await;
    one.actor::<Account>(&key)
        .send(Deposit { amount: 3 })
        .await
        .unwrap();
    let stranger = world
        .setup(2, "stranger", "stranger", Authority::new().node())
        .builder()
        .start()
        .unwrap();
    let mut ended = None;
    let deadline = Instant::now() + PATIENCE;
    while ended.is_none() && Instant::now() < deadline {
        match stranger
            .actor::<Account>(&key)
            .send(Deposit { amount: 100 })
            .await
        {
            // Its lease is not up yet.
            Err(CallError::NeverRan(NeverRan::Refused(_))) => {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            other => ended = Some(other),
        }
    }
    assert_eq!(
        ended,
        Some(Err(CallError::NeverRan(NeverRan::NoConnection)))
    );
    let holdings = one.actor::<Account>(&key).send(Read {}).await.unwrap();
    assert_eq!(holdings.balance, 3);
}

/// Who can reach the second process while the stopped first process still runs. A node with an open connection to the number,
/// a node with none, and the second process itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_process_keeps_no_peer_from_the_process_that_replaced_it() {
    let world = World::new("zombie");
    let mut first = world.process(7, "first", "first");
    let nine = world.node(9);
    let key = first.key_here("k").await;
    nine.actor::<Account>(&key)
        .send(Deposit { amount: 5 })
        .retrying()
        .await
        .unwrap();
    let mut second = world.process(7, "second", "second");
    first.wait_for("temperd: node 7 boot 1 stopped").await;

    let itself = second.read_here(&key).await;
    println!("the second process, through itself: {itself}");
    assert!(itself.contains("balance: 5"), "{itself}");
    let ten = world.node(10);
    let through_ten = read_until(&ten, &key, "a node with no connection", |h| h.balance == 5).await;
    assert_eq!(through_ten.node, 7);
    let through_nine = nine.actor::<Account>(&key).send(Read {}).retrying().await;
    println!("node 9, which had a connection: {through_nine:?}");
    assert!(through_nine.is_ok(), "{through_nine:?}");
    // The first process is still alive, and has let go of everything.
    assert!(first.says("temperd: node 7 boot 1 started").is_some());
    let refused = first.read_here(&key).await;
    assert!(refused.contains("NeverRan"), "{refused}");
}

// ---- What a start costs, and what can stop one ----

#[tokio::test(flavor = "multi_thread")]
async fn each_start_raises_the_number_with_one_read_and_one_write() {
    let world = World::new("costs");
    for expected in 1..=3 {
        let node = world.node(5);
        assert_eq!(node.boot(), expected);
        // Its first answer means it finished its own start, and a node dropped sooner may not have.
        node.actor::<Account>("a")
            .send(Read {})
            .retrying()
            .await
            .unwrap();
        drop(node);
    }
    assert_eq!(
        world.requests_for("boots/5.json"),
        ["GET", "PUT", "GET", "PUT", "GET", "PUT"]
    );
    assert_eq!(world.boots(5).await, 3);
    // Each start leaves a probe of its own. This is why a boot number must not come back.
    for boot in 1..=3 {
        let probe = client(&world.endpoint)
            .execute(&Operation::get(format!("probes/5/{boot}")))
            .await;
        assert!(matches!(probe, StoreResponse::Found { .. }), "{probe:?}");
    }
}

/// Eight starts race for the counter over real HTTP. No two hold one number, and a start that loses a write reads again.
#[tokio::test(flavor = "multi_thread")]
async fn starts_that_race_never_hold_one_number() {
    let world = World::new("race");
    let builders: Vec<Builder> = (0..8)
        .map(|i| {
            let name = format!("racer-{i}");
            world
                .setup(6, &name, &name, world.authority.node())
                .builder()
        })
        .collect();
    let starts = builders
        .into_iter()
        .map(|builder| std::thread::spawn(move || builder.start()));
    let mut boots = BTreeMap::new();
    let mut gave_up = 0;
    let mut systems = vec![];
    for start in starts.collect::<Vec<_>>() {
        match start.join().unwrap() {
            Ok(system) => {
                *boots.entry(system.boot()).or_insert(0) += 1;
                systems.push(system);
            }
            // Eight racing for one record can use up five tries, and this says so instead of guessing.
            Err(StartError::NoBootNumber(why)) => {
                assert!(why.contains("another start wrote"), "{why}");
                gave_up += 1;
            }
            Err(other) => panic!("{other:?}"),
        }
    }
    println!("{boots:?}, {gave_up} gave up");
    assert!(boots.values().all(|&holders| holders == 1), "{boots:?}");
    assert!(!boots.is_empty());
    assert_eq!(world.boots(6).await, *boots.keys().max().unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_that_cannot_reach_its_bucket_does_not_start() {
    let world = World::new("unreachable");
    let unused = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut setup = world.setup(1, "a", "a", world.authority.node());
    setup.endpoint = format!("http://{}", unused.local_addr().unwrap());
    drop(unused);
    let error = setup.builder().start().unwrap_err();
    assert!(matches!(error, StartError::NoBootNumber(_)), "{error:?}");
    assert!(error.to_string().contains("boots/1.json"), "{error}");
    assert!(world.store.requests().is_empty());
    // A bucket that never answers ends the same way, within each request's limit.
    world.store.delay(Some("GET"), "boots/", 600_000);
    let began = Instant::now();
    let error = world
        .setup(1, "b", "b", world.authority.node())
        .builder()
        .start()
        .unwrap_err();
    assert!(matches!(error, StartError::NoBootNumber(_)), "{error:?}");
    assert!(
        began.elapsed() < Duration::from_secs(30),
        "{:?}",
        began.elapsed()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_setting_that_stops_a_start_spends_no_number() {
    let world = World::new("spends");
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let error = System::builder()
        .node(1)
        .bucket(client(&world.endpoint))
        .messaging(MessagingOptions::new(listener, world.authority.node()))
        .register::<Account>()
        .start()
        .unwrap_err();
    assert_eq!(error, StartError::Missing("`data_dir`"));
    let error = world
        .setup(1, "a", "a", world.authority.node())
        .builder()
        .mailbox_limit(0)
        .start()
        .unwrap_err();
    assert!(matches!(error, StartError::BadSetting(_)), "{error:?}");
    assert!(world.store.requests().is_empty());
}

/// A record nobody can read stops the start. Guessing a number could reuse one.
#[tokio::test(flavor = "multi_thread")]
async fn a_counter_nobody_can_read_stops_the_start() {
    let world = World::new("unreadable");
    let stored = client(&world.endpoint)
        .execute(&Operation::put(
            boot_key(1),
            temperd_ownership::store::Condition::Absent,
            b"not a counter".to_vec(),
        ))
        .await;
    assert!(matches!(stored, StoreResponse::Stored { .. }), "{stored:?}");
    let error = world
        .setup(1, "a", "a", world.authority.node())
        .builder()
        .start()
        .unwrap_err();
    assert!(matches!(error, StartError::NoBootNumber(_)), "{error:?}");
}

// ---- Two processes with one node number ----

/// The second start looks like a restart. It takes the lease, the first stops within a renewal, and what was acknowledged is there.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_process_with_one_number_stops_the_first_and_loses_nothing() {
    let world = World::new("twins");
    let mut first = world.process(7, "first", "first");
    let nine = world.node(9);
    let key = first.key_here("k").await;
    let amount = nine
        .actor::<Account>(&key)
        .send(Deposit { amount: 5 })
        .retrying()
        .await
        .unwrap();
    assert_eq!(amount.amount, 5);
    assert_eq!(first.boot(), 1);

    let began = Instant::now();
    let second = world.process(7, "second", "second");
    first.wait_for("temperd: node 7 boot 1 stopped").await;
    println!(
        "the first stopped {:?} after the second started: {:?}",
        began.elapsed(),
        first.says("stopped")
    );
    assert_eq!(second.boot(), 2);
    assert!(
        second
            .wait_for("temperd: node 7 boot 2 started")
            .await
            .contains("boot 2"),
    );
    let lease = world.lease(7).await;
    assert_eq!(lease.holder.boot, 2);
    assert_eq!(second.says("stopped"), None);

    // The stopped process serves nothing, and says it never ran.
    let refused = first.read_here(&key).await;
    println!("{refused}");
    assert!(refused.contains("NeverRan"), "{refused}");

    // Node 9 finds the actor on the second process, with what the first acknowledged.
    let holdings = read_until(&nine, &key, "the actor moves over", |h| h.balance == 5).await;
    assert_eq!(holdings.node, 7);
    let amount = nine
        .actor::<Account>(&key)
        .send(Deposit { amount: 1 })
        .retrying()
        .await
        .unwrap();
    assert_eq!(amount.amount, 6);
    assert!(count(&world.journal(), "deposit 7 second") == 1);
    assert_eq!(second.says("stopped"), None);
}

#[derive(Clone, Default)]
struct Calls {
    acknowledged: BTreeMap<String, i64>,
    unknown: BTreeMap<String, i64>,
    never_ran: u64,
    handler_failed: u64,
}

impl Calls {
    fn count(&mut self, key: &str, ended: &std::result::Result<Balance, CallError>) {
        match ended {
            Ok(_) => *self.acknowledged.entry(key.to_owned()).or_default() += 1,
            Err(CallError::NeverRan(_)) => self.never_ran += 1,
            Err(CallError::Handler(_)) => self.handler_failed += 1,
            Err(_) => *self.unknown.entry(key.to_owned()).or_default() += 1,
        }
    }
}

/// A supervisor restarts whichever process stopped, and the two fight over the lease. A client keeps depositing through another
/// node. It stays safe: each actor ends with every acknowledged deposit, and none that a call said never ran or failed.
async fn fight(world: &World, shared_disk: bool) {
    const ROUNDS: usize = 6;
    let disk = |slot: &str| {
        if shared_disk {
            "shared".to_owned()
        } else {
            format!("disk-{slot}")
        }
    };
    let nine = Arc::new(world.node(9));
    let mut older = world.process(7, "start-0", &disk("a"));
    let keys = {
        let mut keys = vec![];
        for n in 0..4 {
            keys.push(older.key_here(&format!("k{n}-")).await);
        }
        keys
    };
    let calls = Arc::new(Mutex::new(Calls::default()));
    let stopping = Arc::new(AtomicBool::new(false));
    let mut clients = vec![];
    for key in keys.clone() {
        let (nine, calls) = (nine.clone(), calls.clone());
        let stopping = stopping.clone();
        clients.push(tokio::spawn(async move {
            while !stopping.load(Ordering::Relaxed) {
                let ended = nine
                    .actor::<Account>(&key)
                    .send(Deposit { amount: 1 })
                    .timeout(Duration::from_secs(5))
                    .await;
                calls.lock().unwrap().count(&key, &ended);
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }));
    }
    let began = Instant::now();
    let mut newer = world.process(7, "start-1", &disk("b"));
    let mut starts = 2;
    let mut highest = newer_boot(&newer).await;
    let mut slot_is_a = true;
    for _ in 0..ROUNDS {
        // The older process has lost the lease to the newer one, and stops.
        older.wait_for("stopped").await;
        println!(
            "{:?}: {}, then {}",
            began.elapsed(),
            older.says("stopped").unwrap(),
            newer.says("started").unwrap()
        );
        older.kill();
        // The supervisor starts it again, as a restart of the same node, on the disk it had.
        let name = format!("start-{starts}");
        let slot = if slot_is_a { "a" } else { "b" };
        slot_is_a = !slot_is_a;
        let restarted = world.process(7, &name, &disk(slot));
        starts += 1;
        let boot = newer_boot(&restarted).await;
        assert!(boot > highest, "{boot} after {highest}");
        highest = boot;
        older = std::mem::replace(&mut newer, restarted);
    }
    stopping.store(true, Ordering::Relaxed);
    for client in clients {
        client.await.unwrap();
    }
    assert_eq!(world.boots(7).await, starts);
    older.kill();
    newer.kill();

    // One process now, on an empty disk, so everything below comes from the bucket.
    let last = world.process(7, "last", "empty");
    last.wait_for("READY").await;
    let calls = calls.lock().unwrap().clone();
    let journal = world.journal();
    let mut processes: BTreeMap<&str, u64> = BTreeMap::new();
    for line in &journal {
        if let Some(rest) = line.strip_prefix("deposit 7 ") {
            *processes.entry(rest).or_default() += 1;
        }
    }
    println!(
        "{starts} starts, acknowledged {:?}, unknown {:?}, {} never ran, {} failed, handlers ran on {processes:?}",
        calls.acknowledged, calls.unknown, calls.never_ran, calls.handler_failed
    );
    assert!(
        processes.len() >= 3,
        "deposits ran on more than a couple of the processes: {processes:?}"
    );
    for key in &keys {
        let holdings = read_until(&nine, key, "the actor answers", |_| true).await;
        let acknowledged = calls.acknowledged.get(key).copied().unwrap_or(0);
        let unknown = calls.unknown.get(key).copied().unwrap_or(0);
        println!(
            "{key}: balance {}, acknowledged {acknowledged}, unknown {unknown}",
            holdings.balance
        );
        assert!(acknowledged > 0, "{key} made no progress");
        assert!(
            holdings.balance >= acknowledged,
            "{key}: {} of {acknowledged} acknowledged deposits survive",
            holdings.balance
        );
        assert!(
            holdings.balance <= acknowledged + unknown,
            "{key}: balance {} over {acknowledged} acknowledged and {unknown} unknown, so a call that said it never ran did",
            holdings.balance
        );
    }
}

/// A call on a node when it stops has no answer coming and may have run. Its handler is abandoned, and commits nothing. A later call
/// says at once that it never ran. This node is on threads here, so its calls can be watched.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_running_when_its_node_stops_ends_unknown_and_commits_nothing() {
    let world = World::new("stops-under-a-call");
    let first = world.node(7);
    let key = key_on(&first, 7, "k").await;
    world.hold("t6");
    let running = first.actor::<Account>(&key).send(Credit {
        transfer_id: "t6".into(),
        amount: 10,
    });
    let running = tokio::spawn(async move { running.await });
    until("the credit starts", || {
        world.journal().contains(&"credit-began 7 t6".to_owned())
    })
    .await;

    let second = world.process(7, "second", "second");
    let ended = tokio::time::timeout(PATIENCE, running)
        .await
        .expect("the call ends when its node stops")
        .unwrap();
    assert!(matches!(ended, Err(CallError::Unknown(_))), "{ended:?}");
    assert_eq!(first.boot(), 1);
    let refused = first.actor::<Account>(&key).send(Read {}).await;
    assert!(
        matches!(
            refused,
            Err(CallError::NeverRan(NeverRan::Refused(
                RefuseReason::ShuttingDown
            )))
        ),
        "{refused:?}"
    );
    // Stopping twice does no harm.
    first.shutdown();

    world.release("t6");
    tokio::time::sleep(Duration::from_millis(200)).await;
    let nine = world.node(9);
    let holdings = read_until(&nine, &key, "the actor moves over", |_| true).await;
    assert_eq!((holdings.balance, holdings.applied), (0, 0));
    drop(second);
}

/// A call still looking up where its actor lives when the node stops ends with what the node said of it, that it never ran. A lookup
/// that gets no answer also gives up on its own after a request's time, so calls follow one another until the stop falls inside one.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_in_a_lookup_when_its_node_stops_ends_as_never_ran() {
    let world = World::new("stops-under-a-lookup");
    let first = world.node(7);
    let key = "parked";
    ready(&first).await.unwrap();
    world
        .store
        .delay(Some("GET"), &owner_key(&format!("account/{key}")), 10_000);
    let second = world.process(7, "second", "second");
    let ended = loop {
        let call = first.actor::<Account>(key).send(Read {});
        let ended = tokio::time::timeout(PATIENCE, call)
            .await
            .expect("the call ends when its node stops");
        println!("{ended:?}");
        if !matches!(ended, Err(CallError::NeverRan(NeverRan::NoConnection))) {
            break ended;
        }
    };
    assert!(
        matches!(
            ended,
            Err(CallError::NeverRan(NeverRan::Refused(
                RefuseReason::ShuttingDown
            )))
        ),
        "{ended:?}"
    );
    drop(second);
}

/// Calls that reach the node in the moment it stops, after the core has failed what it held and before it is closed, get no answer
/// from anyone. None of them may wait forever.
#[tokio::test(flavor = "multi_thread")]
async fn calls_racing_a_nodes_stop_all_end() {
    let world = World::new("calls-race-a-stop");
    let first = Arc::new(world.node(7));
    let key = key_on(&first, 7, "k").await;
    let mut callers = vec![];
    for _ in 0..32 {
        let (first, key) = (first.clone(), key.clone());
        callers.push(tokio::spawn(async move {
            let mut calls = 0_u64;
            loop {
                calls += 1;
                let call = first.actor::<Account>(&key).send(Read {});
                let ended = tokio::time::timeout(PATIENCE, call)
                    .await
                    .expect("a call hung on a stopped node");
                if matches!(
                    ended,
                    Err(CallError::NeverRan(NeverRan::Refused(
                        RefuseReason::ShuttingDown
                    )))
                ) {
                    return calls;
                }
            }
        }));
    }
    let second = world.process(7, "second", "second");
    let mut calls = 0;
    for caller in callers {
        calls += caller.await.unwrap();
    }
    println!("{calls} calls");
    drop(second);
}

/// Deleted, the counter starts again from 1, and the startup probe of that number is still in the bucket, so the start stops rather
/// than run under a number that already ran. Each such start raises the counter, so restarts get past the old numbers and one runs.
#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_counter_makes_a_start_stop_rather_than_reuse_a_number() {
    let world = World::new("deleted-counter");
    let mut first = world.process(7, "first", "first");
    first.wait_for("READY").await;
    first.kill();
    let mut second = world.process(7, "second", "second");
    second.wait_for("READY").await;
    second.kill();
    assert_eq!(world.boots(7).await, 2);

    assert_eq!(
        client(&world.endpoint)
            .execute(&Operation::delete(boot_key(7)))
            .await,
        StoreResponse::Deleted
    );

    // Boot 1 again, whose probe is there.
    let reused = world.process(7, "reused", "reused");
    let line = reused.wait_for("temperd: node 7 boot 1 stopped").await;
    println!("{line}");
    assert_eq!(world.boots(7).await, 1);
    // So is boot 2's. The first number past them runs.
    let again = world.process(7, "again", "again");
    println!("{}", again.wait_for("temperd: node 7 boot 2 stopped").await);
    let mut running = world.process(7, "running", "running");
    running.wait_for("READY").await;
    let key = running.key_here("k").await;
    let nine = world.node(9);
    let holdings = read_until(&nine, &key, "the node serves", |_| true).await;
    assert_eq!(holdings.node, 7);
    assert_eq!(running.says("stopped"), None);
}

// ---- What an application hears ----

async fn heard(system: &System) -> Stopped {
    tokio::time::timeout(PATIENCE, system.stopped())
        .await
        .expect("the application heard no stop")
}

/// The application hears who stopped and why, once the node has closed, and it can ask again.
#[tokio::test(flavor = "multi_thread")]
async fn an_application_hears_that_another_process_took_its_lease() {
    let world = World::new("hears-a-takeover");
    let first = world.node(7);
    let key = key_on(&first, 7, "k").await;
    let port = world.lease(7).await.address;
    let second = world.node(7);
    let stopped = heard(&first).await;
    // The listener goes on a thread of its own, so this allows it a moment.
    let heard_at = Instant::now();
    while TcpStream::connect(&port).is_ok() {
        assert!(
            heard_at.elapsed() < Duration::from_secs(2),
            "the application heard of the stop with the port still open"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    println!("the port was closed {:?} after", heard_at.elapsed());
    assert_eq!(
        stopped,
        Stopped {
            node: 7,
            boot: 1,
            reason: "could not establish the node lease".to_owned()
        }
    );
    assert_eq!(
        stopped.to_string(),
        "node 7 boot 1 stopped: could not establish the node lease"
    );
    assert_eq!(heard(&first).await, stopped);
    // It was ready, and it isn't now.
    assert_eq!(ready(&first).await, Err(stopped));
    // By now it has closed.
    let refused = first.actor::<Account>(&key).send(Read {}).await;
    assert!(
        matches!(
            refused,
            Err(CallError::NeverRan(NeverRan::Refused(
                RefuseReason::ShuttingDown
            )))
        ),
        "{refused:?}"
    );
    // The process that took over hears nothing.
    assert!(
        tokio::time::timeout(Duration::from_millis(300), second.stopped())
            .await
            .is_err()
    );
}

/// A node that can't reach its lease for longer than the lease lasts stops, with nobody having taken it. The store still answers
/// everything else.
#[tokio::test(flavor = "multi_thread")]
async fn an_application_hears_that_its_lease_expired() {
    let world = World::new("hears-an-expiry");
    let system = world.node(7);
    key_on(&system, 7, "k").await;
    let began = Instant::now();
    world.store.delay(None, &lease_key(7), 600_000);
    let stopped = heard(&system).await;
    println!("{stopped} after {:?}", began.elapsed());
    assert_eq!(stopped.reason, "lease expired");
    // A renewal had up to 3.3 s of the 10 s behind it when the store went quiet.
    assert!(
        (Duration::from_secs(6)..Duration::from_secs(15)).contains(&began.elapsed()),
        "{:?}",
        began.elapsed()
    );
    // Nobody else has its lease, and it still let go.
    assert_eq!(world.boots(7).await, 1);
}

/// Someone rewrites the record under a running node, keeping its name on it, with a revision that has nowhere to go. The node's next
/// renewal fails its condition, it reads back what looks like its own write, and it takes that revision.
#[tokio::test(flavor = "multi_thread")]
async fn an_application_hears_that_its_lease_revision_ran_out() {
    let world = World::new("hears-a-revision");
    let system = world.node(7);
    ready(&system).await.unwrap();
    let bucket = client(&world.endpoint);
    loop {
        let StoreResponse::Found { bytes, etag } =
            bucket.execute(&Operation::get(lease_key(7))).await
        else {
            panic!("the node holds its lease");
        };
        let mut lease: Lease = serde_json::from_slice(&bytes).unwrap();
        lease.revision = u64::MAX;
        let wrote = bucket
            .execute(&Operation::put(
                lease_key(7),
                Condition::Matches(etag),
                serde_json::to_vec(&lease).unwrap(),
            ))
            .await;
        if matches!(wrote, StoreResponse::Stored { .. }) {
            break;
        }
    }
    let stopped = heard(&system).await;
    println!("{stopped}");
    assert_eq!(stopped.reason, "lease revision exhausted");
    assert_eq!(stopped.boot, 1);
    assert_eq!(ready(&system).await, Err(stopped));
}

/// A node's first lease write is on its way when its whole process freezes, as it would in a long pause or under a debugger. The
/// write lands, and the node wakes past the time that lease was good for, with nobody else having touched it. It can't keep what it
/// won: others may have seen the lease run out. It has no lease yet, so no timer of its own gets there first.
#[tokio::test(flavor = "multi_thread")]
async fn an_application_hears_a_lease_answer_that_came_after_expiry() {
    let world = World::new("hears-a-late-answer");
    world
        .store
        .delay(Some("PUT"), &lease_key(7), LANDS_DURING_THE_FREEZE);
    let victim = world.process(7, "victim", "victim");
    // Its read of the record comes just before its write, and the store logs a write only once it lands.
    until("the node reads for its first lease", || {
        world
            .requests_for(&lease_key(7))
            .contains(&"GET".to_owned())
    })
    .await;
    // On a busy machine the freeze can come after the write's 2 s limit, so the read that follows it has to wait as well.
    world
        .store
        .delay(Some("GET"), &lease_key(7), LANDS_DURING_THE_FREEZE);
    tokio::time::sleep(Duration::from_millis(1_000)).await;
    victim.freeze(true);
    world.store.no_delays();
    tokio::time::sleep(Duration::from_millis(temperd_ownership::LEASE_MS + 1_000)).await;
    victim.freeze(false);
    let heard = victim.wait_for("HEARD ").await;
    println!("{heard}");
    assert!(
        heard.ends_with("node 7 boot 1 stopped: lease response arrived after expiry"),
        "{heard}"
    );
    assert_eq!(victim.says("READY"), None, "it never held a lease");
    // Waking, it hears the write's answer or reads the record back, and either way it writes nothing more.
    let requests = world.requests_for(&lease_key(7));
    assert_eq!(
        requests.iter().filter(|method| *method == "PUT").count(),
        1,
        "{requests:?}"
    );
}

/// How long the store holds a frozen node's first lease write: past when the node stopped running, and well before it wakes.
const LANDS_DURING_THE_FREEZE: u64 = 4_000;

/// What a start can run into before it holds a lease. The application hears of each, and is never told the node is ready.
async fn a_start_that_fails(
    name: &str,
    prepare: impl AsyncFnOnce(&World),
) -> (World, System, Stopped) {
    let world = World::new(name);
    prepare(&world).await;
    let system = world.node(7);
    let ended = ready(&system).await;
    let stopped = heard(&system).await;
    println!("{name}: {stopped}");
    assert_eq!(ended, Err(stopped.clone()), "it must not report ready");
    (world, system, stopped)
}

fn someone_elses_lease() -> Lease {
    Lease {
        address: "elsewhere".to_owned(),
        loaded_actors: 0,
        actor_types: vec![],
        holder: Process { node: 8, boot: 1 },
        revision: 1,
        expires_ms: u64::MAX,
        revoked: false,
    }
}

async fn put(world: &World, key: &str, bytes: &[u8]) {
    let wrote = client(&world.endpoint)
        .execute(&Operation::put(key, Condition::Absent, bytes.to_vec()))
        .await;
    assert!(matches!(wrote, StoreResponse::Stored { .. }), "{wrote:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_application_hears_a_lease_record_that_names_another_node() {
    let (_world, _system, stopped) =
        a_start_that_fails("hears-another-node", async |world: &World| {
            let lease = serde_json::to_vec(&someone_elses_lease()).unwrap();
            put(world, &lease_key(7), &lease).await;
        })
        .await;
    assert_eq!(stopped.reason, "the lease record names another node");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_application_hears_a_lease_record_it_cannot_read() {
    let (_world, _system, stopped) =
        a_start_that_fails("hears-a-bad-lease", async |world: &World| {
            put(world, &lease_key(7), b"not a lease").await;
        })
        .await;
    assert!(!stopped.reason.is_empty());
    assert_eq!(stopped.boot, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_application_hears_a_probe_that_fails() {
    let (_world, _system, stopped) = a_start_that_fails("hears-a-probe", async |world: &World| {
        put(world, "probes/7/1", b"left by an earlier run").await;
    })
    .await;
    // This tree's probe says which of its writes failed and what it was told.
    assert_eq!(
        stopped.reason,
        "S3 startup conditional-write probe failed: Create was told Conflict"
    );
}

/// The first write of the lease gets no answer in time, and when the node reads it back it isn't there.
#[tokio::test(flavor = "multi_thread")]
async fn an_application_hears_a_first_lease_that_cannot_be_written() {
    let (world, _system, stopped) = a_start_that_fails("hears-no-lease", async |world: &World| {
        world.store.delay(Some("PUT"), &lease_key(7), 600_000);
    })
    .await;
    assert_eq!(stopped.reason, "could not establish the node lease");
    assert!(world.get::<Lease>(&lease_key(7)).await.is_none());
}

// ---- A node saying it is ready ----

/// How long a lease write stays in the store's hands, and how soon a test looks for an early answer.
const SLOW_LEASE: u64 = 1_500;
const TOO_SOON: Duration = Duration::from_millis(300);

/// `start` has returned and the lease write hasn't landed, so nothing is ready. Once `ready` answers, the lease is in the bucket, in
/// this process's name, and a first call needs no retry.
#[tokio::test(flavor = "multi_thread")]
async fn ready_comes_after_the_lease_is_held_and_the_first_call_needs_no_retry() {
    let world = World::new("ready");
    world.store.delay(Some("PUT"), &lease_key(7), SLOW_LEASE);
    let system = world.node(7);
    assert!(
        tokio::time::timeout(TOO_SOON, system.ready())
            .await
            .is_err(),
        "ready before the lease was written"
    );
    assert!(world.get::<Lease>(&lease_key(7)).await.is_none());

    ready(&system).await.unwrap();
    assert_eq!(
        world.lease(7).await.holder,
        Process {
            node: 7,
            boot: system.boot()
        }
    );
    world.store.no_delays();
    let holdings = system.actor::<Account>("k").send(Read {}).await.unwrap();
    assert_eq!(holdings.node, 7);
    // Asking again answers at once.
    tokio::time::timeout(Duration::ZERO, system.ready())
        .await
        .unwrap()
        .unwrap();
}

/// A lease in the bucket isn't enough: a restart's own write has to land, while the record still names the process before it.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_is_not_ready_on_the_lease_of_the_process_before_it() {
    let world = World::new("ready-restart");
    let first = world.node(7);
    ready(&first).await.unwrap();
    world.store.delay(Some("PUT"), &lease_key(7), SLOW_LEASE);
    let second = world.node(7);
    assert!(
        tokio::time::timeout(TOO_SOON, second.ready())
            .await
            .is_err(),
        "ready on another process's lease"
    );
    assert_eq!(world.lease(7).await.holder.boot, 1);
    ready(&second).await.unwrap();
    assert_eq!(world.lease(7).await.holder.boot, second.boot());
}

// ---- Two releases, on real nodes ----

/// The old release's `till`, and what a new release adds to it: a message on it, and an actor type of its own.
mod two_releases {
    use super::*;

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Stay {
        #[prost(string, tag = "1")]
        pub id: String,
    }
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Close {}
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Note {
        #[prost(uint64, tag = "1")]
        pub sweep_after_ms: u64,
    }
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Sweep {}
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Ran {
        #[prost(uint64, tag = "1")]
        pub node: u64,
    }
    macro_rules! named {
        ($($t:ident)*) => {$(impl prost::Name for $t {
            const NAME: &'static str = stringify!($t);
            const PACKAGE: &'static str = "two_releases";
        })*};
    }
    named!(Stay Close Note Sweep);
    impl Message for Stay {
        type Reply = Ran;
    }
    impl Message for Close {
        type Reply = Ran;
    }
    impl Message for Note {
        type Reply = Ran;
    }
    impl Payload for Sweep {}

    /// Runs until the test lets it go, so its actor holds its node's room.
    async fn stay(id: &str, here: u64, folder: &Folder) -> Result<Ran> {
        folder.note(&format!("stay {here} {id}"))?;
        while folder.held(id) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        Ok(Ran { node: here })
    }

    #[actor(name = "till", state_version = 1, handles(Stay))]
    pub struct OldTill;
    impl Actor for OldTill {
        async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
            Ok(Self)
        }
    }
    impl Handler<Stay> for OldTill {
        async fn handle(&mut self, msg: Stay, ctx: &mut Ctx<Self>) -> Result<Ran> {
            stay(&msg.id, ctx.dep::<Here>()?.node, &*ctx.dep::<Folder>()?).await
        }
    }

    #[actor(name = "till", state_version = 1, handles(Stay, Close))]
    pub struct NewTill;
    impl Actor for NewTill {
        async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
            Ok(Self)
        }
    }
    impl Handler<Stay> for NewTill {
        async fn handle(&mut self, msg: Stay, ctx: &mut Ctx<Self>) -> Result<Ran> {
            stay(&msg.id, ctx.dep::<Here>()?.node, &*ctx.dep::<Folder>()?).await
        }
    }
    impl Handler<Close> for NewTill {
        async fn handle(&mut self, _: Close, ctx: &mut Ctx<Self>) -> Result<Ran> {
            let node = ctx.dep::<Here>()?.node;
            ctx.dep::<Folder>()?.note(&format!("close {node}"))?;
            Ok(Ran { node })
        }
    }

    #[actor(name = "ledger", state_version = 1, handles(Note, Timer<Sweep>))]
    pub struct Ledger;
    impl Actor for Ledger {
        async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
            Ok(Self)
        }
    }
    impl Handler<Note> for Ledger {
        async fn handle(&mut self, msg: Note, ctx: &mut Ctx<Self>) -> Result<Ran> {
            let node = ctx.dep::<Here>()?.node;
            ctx.dep::<Folder>()?.note(&format!("note {node}"))?;
            if msg.sweep_after_ms > 0 {
                let at = ctx.now() + Duration::from_millis(msg.sweep_after_ms);
                ctx.set_timer("sweep", at, Sweep {}, 3)?;
            }
            Ok(Ran { node })
        }
    }
    impl Handler<Timer<Sweep>> for Ledger {
        async fn handle(&mut self, _: Timer<Sweep>, ctx: &mut Ctx<Self>) -> Result<()> {
            let node = ctx.dep::<Here>()?.node;
            ctx.dep::<Folder>()?.note(&format!("sweep {node}"))
        }
    }

    /// A node on threads here, with room for two actors, on one release or the other.
    pub fn node(world: &World, node: u64, name: &str, new: bool) -> System {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let builder = System::builder()
            .node(node)
            .bucket(client(&world.endpoint))
            .messaging(MessagingOptions::new(listener, world.authority.node()))
            .data_dir(world.dir.join(name))
            .max_loaded_actors(2)
            .timer_scan(TimerScan {
                every: Duration::from_millis(500),
                scanner_renew: Duration::from_millis(500),
                scanner_expiry: Duration::from_secs(3),
                rewake: Duration::from_secs(1),
                rewake_cap: Duration::from_secs(3),
            })
            .provide(Here {
                node,
                process: name.to_owned(),
            })
            .provide(Folder(world.dir.clone()));
        let builder = if new {
            builder.register::<NewTill>().register::<Ledger>()
        } else {
            builder.register::<OldTill>()
        };
        builder.start().unwrap()
    }
}

/// `CannotRun` crossing gRPC, the picker's filter and its skip, a give-up, and a wake an old scanner sends to a new node. All of these
/// had run only on the simulator. `System` can't send a type its own node lacks, so a full new node is what reaches an old one here.
/// Each picker's choice below is one a sender makes wrongly with its rule gone, and then a call with no budget says it never ran.
#[tokio::test(flavor = "multi_thread")]
async fn two_releases_refuse_give_up_pick_and_route_wakes_on_real_nodes() {
    use two_releases::*;
    /// Runs `Stay` on this node's own actor, which stays until the test lets it go.
    async fn fill<A>(system: &System, world: &World, node: u64, key: &str)
    where
        A: Registered + Accepts<Stay>,
    {
        world.hold(key);
        let call = system.actor::<A>(key).send(Stay { id: key.to_owned() });
        tokio::spawn(async move {
            let _ = call.await;
        });
        let began = format!("stay {node} {key}");
        until(&began.clone(), || world.journal().contains(&began)).await;
    }
    /// The node's lease says this many actors are loaded, so a sender reading it now sees that.
    async fn loaded(world: &World, node: u64, count: usize) {
        let deadline = Instant::now() + PATIENCE;
        while world.lease(node).await.loaded_actors != count {
            assert!(Instant::now() < deadline, "node {node}'s lease");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    async fn owner_of(world: &World, address: &str) -> Option<u64> {
        let owner: Owner = world.get(&owner_key(address)).await?;
        owner.holder.map(|holder| holder.node)
    }

    let world = World::new("two-releases");
    // The old node starts alone, so it is the one that scans for due timers.
    let old = node(&world, 1, "old-1", false);
    ready(&old).await.unwrap();
    let deadline = Instant::now() + PATIENCE;
    while world
        .get::<temperd_timers::core::ScannerRecord>("wake/scanner.json")
        .await
        .is_none_or(|record| record.holder.node != 1)
    {
        assert!(Instant::now() < deadline, "the old node never scanned");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let other_old = node(&world, 2, "old-2", false);
    let full = node(&world, 3, "new-3", true);
    let free = node(&world, 4, "new-4", true);
    for system in [&other_old, &full, &free] {
        ready(system).await.unwrap();
    }
    fill::<NewTill>(&full, &world, 3, "full-1").await;
    fill::<NewTill>(&full, &world, 3, "full-2").await;
    loaded(&world, 3, 2).await;

    // The filter. Both old nodes show room and come first, and neither lists the type, so the sender's one try goes to node 4.
    let ran = full
        .actor::<Ledger>("one")
        .send(Note::default())
        .await
        .expect("the picker left out the nodes that lack the type");
    assert_eq!(ran.node, 4);
    assert_eq!(owner_of(&world, "ledger/one").await, Some(4));

    // `CannotRun` over gRPC. Node 2 is full now, so of the nodes with room node 1 comes first, and it lists the type and lacks the
    // message. The actor is free, so it can't stay the owner: it refuses, the sender skips it, and node 4 runs the message.
    fill::<OldTill>(&other_old, &world, 2, "old-full-1").await;
    fill::<OldTill>(&other_old, &world, 2, "old-full-2").await;
    loaded(&world, 2, 2).await;
    loaded(&world, 1, 0).await;
    let ran = full
        .actor::<NewTill>("free")
        .send(Close {})
        .await
        .expect("a refusal that says another node can run it");
    assert_eq!(ran.node, 4);
    assert_eq!(count(&world.journal(), "close 4"), 1);
    assert_eq!(owner_of(&world, "till/free").await, Some(4));
    assert_eq!(
        old.unknown_names(),
        UnknownNames::default(),
        "nothing reached node 1's dispatcher"
    );
    // The sender's read, node 1's and node 4's. Only here does anything show that the message crossed to node 1.
    let reads = world.requests_for(&owner_key("till/free"));
    assert!(
        reads.iter().filter(|method| *method == "GET").count() >= 3,
        "{reads:?}"
    );

    // A give-up. Node 4 comes back on the old release while the record names it, and its lease says it is live, so a message goes
    // there. It gives up what it can never run, and says so, and the sender runs the message itself.
    let back = node(&world, 4, "back-4", false);
    assert_eq!(heard(&free).await.node, 4);
    ready(&back).await.unwrap();
    assert_eq!(owner_of(&world, "ledger/one").await, Some(4));
    world.release("full-1");
    world.release("full-2");
    let before: Owner = world.get(&owner_key("ledger/one")).await.unwrap();
    let ran = full
        .actor::<Ledger>("one")
        .send(Note::default())
        .await
        .expect("the named node gave the record up, so the sender could claim it");
    assert_eq!(ran.node, 3);
    let after: Owner = world.get(&owner_key("ledger/one")).await.unwrap();
    assert_eq!(after.holder.map(|holder| holder.node), Some(3));
    // Only a claim raises the epoch, so a give-up and one claim raise it by one.
    assert_eq!(after.epoch, before.epoch + 1);
    assert_eq!(back.unknown_names(), UnknownNames::default());

    // A wake. Node 3 sets a timer and hands off, and a new process takes its number, so nothing names the actor when it comes due.
    // Only old node 1 scans. It can't run the type, so it reads the leases and sends the wake across, to the one node that can.
    let ran = full
        .actor::<Ledger>("two")
        .send(Note {
            sweep_after_ms: 1_500,
        })
        .await
        .unwrap();
    assert_eq!(ran.node, 3);
    full.shutdown();
    let deadline = Instant::now() + PATIENCE;
    while owner_of(&world, "ledger/two").await.is_some() {
        assert!(Instant::now() < deadline, "the handoff did not finish");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let again = node(&world, 3, "new-3-again", true);
    ready(&again).await.unwrap();
    until("the old scanner's wake runs the timer on node 3", || {
        world.journal().contains(&"sweep 3".to_owned())
    })
    .await;
    assert_eq!(owner_of(&world, "ledger/two").await, Some(3));
    let scanner: temperd_timers::core::ScannerRecord =
        world.get("wake/scanner.json").await.unwrap();
    assert_eq!(scanner.holder.node, 1, "the scanner stayed on the old node");
    assert_eq!(old.unknown_names(), UnknownNames::default());
    println!("{:#?}", world.journal());
    world.release("old-full-1");
    world.release("old-full-2");
}

async fn newer_boot(process: &NodeProcess) -> u64 {
    process.wait_for("READY").await;
    process.boot()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_supervisor_that_restarts_both_keeps_the_two_fighting_and_nothing_acknowledged_is_lost() {
    fight(&World::new("fight"), false).await;
}

/// Worse: both processes on one machine, on one data directory.
#[tokio::test(flavor = "multi_thread")]
async fn the_same_fight_on_one_data_directory_loses_nothing_either() {
    fight(&World::new("fight-shared"), true).await;
}
