//! What the LocalStack tests share: a bucket on LocalStack, a proxy that records and can sabotage each
//! request, the nodes and Docker's faults.
//!
//! Every test does nothing unless `TEMPERD_LOCALSTACK_ENDPOINT` named an endpoint at build time, in the
//! way `crates/s3/tests/real_s3.rs` reads its bucket, because the determinism lints reject reading the
//! environment at run time. Credentials are dummies and the endpoint must be on loopback.
//!
//! LocalStack imitates S3. A pass here does not show that AWS behaves the same, and a time measured here
//! says nothing about real storage.
#![allow(dead_code)]
use aws_sdk_s3::config::{Builder as S3Config, Credentials, Region};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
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
use temperd_ownership::store::{Condition, Operation, Response};
use temperd_ownership::{Now, Process};
use temperd_runtime::{Event, MessagingOptions, Options, Runtime, Threads, Tls, spawn};
use temperd_s3::Bucket;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::{Builder, Handle, Runtime as Tokio};
use tokio::sync::watch;

pub const ENDPOINT: Option<&str> = option_env!("TEMPERD_LOCALSTACK_ENDPOINT");
pub const CONTAINER: Option<&str> = option_env!("TEMPERD_LOCALSTACK_CONTAINER");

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

// ---- The recording proxy ----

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
    pub status: Option<u16>,
}

/// What the proxy does to requests that match.
#[derive(Clone, Debug, Default)]
pub struct Rules {
    /// A request whose `METHOD key` contains one of these waits until it is lifted.
    pub hold: Vec<String>,
    /// A request whose `METHOD key` contains this gets this status and S3 error, without reaching the
    /// server. The count says how many more to answer so. Zero leaves the rule in place doing nothing.
    pub fail: Vec<Failure>,
    /// Remove `If-Match` and `If-None-Match`, as a store that ignores conditions would.
    pub strip_conditions: bool,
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
pub struct Recorder {
    pub address: SocketAddr,
    client: u64,
    upstream: SocketAddr,
    log: Arc<Mutex<Vec<Logged>>>,
    rules: Arc<Mutex<Rules>>,
    changed: watch::Sender<u64>,
    cut: watch::Sender<u64>,
    down: Arc<AtomicBool>,
}
impl Recorder {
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
        let mut log = self.log.lock().unwrap();
        log[index].took_ms = Some(now_ms() - at_ms);
        log[index].status = Some(status);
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

/// A bucket of its own on LocalStack for one test.
pub struct Cloud {
    pub bucket: String,
    upstream: String,
    pub threads: Tokio,
    admin: Bucket,
    log: Arc<Mutex<Vec<Logged>>>,
}

fn adapter(name: &str, endpoint: &str) -> Bucket {
    let config = S3Config::new()
        .region(Region::new("us-east-1"))
        .credentials_provider(Credentials::new("test", "test", None, None, "dummy"));
    Bucket::new(config, name, Some(endpoint))
}

impl Cloud {
    /// `None`, and the test does nothing, when no endpoint was named at build time.
    pub fn new(test: &str) -> Option<Self> {
        let Some(endpoint) = ENDPOINT else {
            println!("skipped: TEMPERD_LOCALSTACK_ENDPOINT was not set at build time");
            return None;
        };
        assert!(
            endpoint.starts_with("http://127.0.0.1:") || endpoint.starts_with("http://localhost:"),
            "these tests only ever talk to a local endpoint, not {endpoint}"
        );
        let threads = Builder::new_multi_thread()
            .worker_threads(4)
            .thread_name("localstack-proxy")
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
        let admin = adapter(&bucket, endpoint);
        Some(Self {
            bucket,
            upstream: endpoint.to_owned(),
            threads,
            admin,
            log: Arc::default(),
        })
    }
    fn upstream_address(&self) -> SocketAddr {
        let host = self
            .upstream
            .trim_start_matches("http://")
            .replace("localhost", "127.0.0.1");
        host.trim_end_matches('/').parse().unwrap()
    }
    /// A proxy for one client, with the client that goes through it.
    pub fn client(&self, client: u64) -> (Bucket, Recorder) {
        let recorder = Recorder::start(
            self.threads.handle(),
            client,
            self.upstream_address(),
            self.log.clone(),
        );
        let url = format!("http://{}", recorder.address);
        (adapter(&self.bucket, &url), recorder)
    }
    /// A client with nothing between it and LocalStack.
    pub fn direct(&self) -> Bucket {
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

/// A running node, with or without Messaging, that goes through its own recording proxy.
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
        let (client, recorder) = cloud.client(options.process.node);
        let runtime = Runtime::start(options.clone(), client).unwrap();
        Self::around(runtime, recorder, &options)
    }
    /// A node with nothing between its client and LocalStack. Its recorder is there and unused.
    pub fn start_direct(cloud: &Cloud, options: Options) -> Self {
        let (_, recorder) = cloud.client(options.process.node);
        let runtime = Runtime::start(options.clone(), cloud.direct()).unwrap();
        Self::around(runtime, recorder, &options)
    }
    /// A node with Messaging. It listens on loopback and says so in its lease.
    pub fn start_with_messaging(cloud: &Cloud, mut options: Options, tls: Tls) -> Self {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        options.address = listener.local_addr().unwrap().to_string();
        let (client, recorder) = cloud.client(options.process.node);
        let runtime = Runtime::start_with_messaging(
            options.clone(),
            client,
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
            | Event::Confirmed { .. } => {}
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
    CONTAINER.expect("TEMPERD_LOCALSTACK_CONTAINER must name the container at build time")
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
