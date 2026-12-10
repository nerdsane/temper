//! `bank-actor node` runs one node. `bank-actor call` sends one message through a node. `bank-actor certs` makes the
//! certificates. See `README.md`.
//!
//! `System`'s calls run inside a node, so each node has a client port on loopback, with no TLS, that speaks one line of text
//! each way, as `apps/bank` does. It turns a line into a typed call and the typed reply back into a line:
//!
//!     CALL <tag> <timeout_ms> <actor> <message>         A timeout of 0 means none.
//!     END <tag> OK <reply> | HANDLER <error> | NEVERRAN <why> | UNKNOWN <why> | TIMEDOUT | NOTREGISTERED <why> | BADREPLY <why>
use aws_sdk_s3::config::{Builder as S3Config, Credentials, Region};
use bank_actor::{
    Account, AccountState, Balance, Credit, Deposit, Dump, Sabotage, Settings, State, Transfer,
};
use rcgen::{
    BasicConstraints, CertificateParams, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose,
};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use temperd::{
    Bucket, Call, CallError, Delivery, Message, MessagingOptions, StoreChoice, System, TLS_NAME,
    TimerScan, Tls, open_store,
};
use tokio::runtime::Handle;

type Result<T = ()> = std::result::Result<T, String>;

/// `--name value` pairs, then whatever is left.
struct Flags {
    named: BTreeMap<String, String>,
    rest: Vec<String>,
}
impl Flags {
    fn parse(args: impl Iterator<Item = String>) -> Result<Self> {
        let mut named = BTreeMap::new();
        let mut rest = vec![];
        let mut args = args.peekable();
        while let Some(arg) = args.next() {
            match arg.strip_prefix("--") {
                Some(name) => {
                    let value = args
                        .next()
                        .ok_or_else(|| format!("--{name} needs a value"))?;
                    named.insert(name.to_owned(), value);
                }
                None => {
                    rest.push(arg);
                    rest.extend(args.by_ref());
                }
            }
        }
        Ok(Self { named, rest })
    }
    fn text(&self, name: &str) -> Result<String> {
        self.named
            .get(name)
            .cloned()
            .ok_or_else(|| format!("--{name} is required"))
    }
    fn number(&self, name: &str) -> Result<u64> {
        self.text(name)?
            .parse()
            .map_err(|e| format!("--{name}: {e}"))
    }
    /// A number that keeps this value unless a flag names another.
    fn or(&self, name: &str, otherwise: u64) -> Result<u64> {
        if self.named.contains_key(name) {
            self.number(name)
        } else {
            Ok(otherwise)
        }
    }
    /// A time in milliseconds that keeps its production value unless a flag names another.
    fn ms(&self, name: &str, otherwise: Duration) -> Result<Duration> {
        if self.named.contains_key(name) {
            Ok(Duration::from_millis(self.number(name)?))
        } else {
            Ok(otherwise)
        }
    }
}

fn certs(flags: &Flags) -> Result {
    let dir = flags.text("dir")?;
    let dir = Path::new(&dir);
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let failed = |e: rcgen::Error| e.to_string();
    let mut authority = CertificateParams::new(Vec::<String>::new()).map_err(failed)?;
    authority.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    authority.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let authority_key = KeyPair::generate().map_err(failed)?;
    let pem = authority.self_signed(&authority_key).map_err(failed)?.pem();
    let write =
        |name: String, text: String| fs::write(dir.join(name), text).map_err(|e| e.to_string());
    write("ca.pem".to_owned(), pem)?;
    let issuer = Issuer::from_params(&authority, &authority_key);
    for node in flags.text("nodes")?.split(',') {
        // Every node carries one name, because the authority is what a peer has to prove.
        let mut params = CertificateParams::new(vec![TLS_NAME.to_owned()]).map_err(failed)?;
        params.extended_key_usages = vec![
            ExtendedKeyUsagePurpose::ServerAuth,
            ExtendedKeyUsagePurpose::ClientAuth,
        ];
        let key = KeyPair::generate().map_err(failed)?;
        let certificate = params.signed_by(&key, &issuer).map_err(failed)?;
        write(format!("node-{node}.pem"), certificate.pem())?;
        write(format!("node-{node}.key"), key.serialize_pem())?;
    }
    Ok(())
}

/// How a call ended, as the client port says it.
fn describe<R>(
    ended: std::result::Result<R, CallError>,
    text: impl FnOnce(R) -> String,
) -> (&'static str, String) {
    match ended {
        Ok(reply) => ("OK", text(reply)),
        Err(CallError::Handler(error)) => ("HANDLER", error),
        Err(CallError::NeverRan(why)) => ("NEVERRAN", format!("{why:?}")),
        Err(CallError::Unknown(why)) => ("UNKNOWN", why),
        Err(CallError::TimedOut) => ("TIMEDOUT", String::new()),
        Err(CallError::BadReply(why)) => ("BADREPLY", why),
        Err(CallError::NotRegistered(why)) => ("NOTREGISTERED", why),
    }
}

/// Waits out a node without its lease or an account on the move, up to the node's budget, and no longer than the timeout.
fn bounded<M: Message + Delivery>(call: Call<M>, timeout_ms: u64) -> Call<M> {
    let call = call.retrying();
    if timeout_ms == 0 {
        call
    } else {
        call.timeout(Duration::from_millis(timeout_ms))
    }
}

/// Every row, on one line, in `apps/bank`'s format, so that the script's checks read the same text.
fn dump_line(state: AccountState) -> String {
    let mut words = vec![format!("balance={}", state.balance)];
    for (id, row) in &state.deposits {
        words.push(format!("dep/{id}={}:{}", row.amount, row.node));
    }
    for (id, row) in &state.out {
        words.push(format!(
            "out/{id}={}:{}:{}:{}",
            row.to,
            row.amount,
            state_word(row.state()),
            row.node
        ));
    }
    for (id, row) in &state.credits {
        words.push(format!(
            "in/{id}={}:{}:{}:{}",
            row.from, row.amount, row.times, row.node
        ));
    }
    for (id, row) in &state.fired {
        words.push(format!(
            "fired/{id}={}:{}:{}",
            row.times, row.node, row.resends
        ));
    }
    words.join(" ")
}

const fn state_word(state: State) -> &'static str {
    match state {
        State::Pending => "pending",
        State::Settled => "settled",
        State::Declined => "declined",
    }
}

/// The request handler: one line of text to one typed call, and the reply to one line of text.
async fn serve(
    system: &System,
    timeout_ms: u64,
    actor: &str,
    line: &str,
) -> (&'static str, String) {
    let Some(key) = actor.strip_prefix("account/") else {
        return ("HANDLER", format!("not an account: {actor}"));
    };
    let account = system.actor::<Account>(key);
    let words: Vec<&str> = line.split(' ').collect();
    let number = |word: &str| word.parse::<u64>().unwrap_or(0);
    let key_of = |address: &str| {
        address
            .strip_prefix("account/")
            .unwrap_or(address)
            .to_owned()
    };
    match words.as_slice() {
        ["deposit", id, amount] => {
            let message = Deposit {
                id: number(id),
                amount: number(amount),
            };
            describe(bounded(account.send(message), timeout_ms).await, |r| {
                format!("{} {}", if r.repeat { "repeat" } else { "ok" }, r.balance)
            })
        }
        ["balance"] => describe(bounded(account.send(Balance {}), timeout_ms).await, |r| {
            r.amount.to_string()
        }),
        [
            "transfer",
            id,
            to,
            amount,
            check_ms,
            first @ ("hold" | "send"),
        ] => {
            let message = Transfer {
                id: number(id),
                to: key_of(to),
                amount: number(amount),
                check_ms: number(check_ms),
                hold: *first == "hold",
            };
            describe(bounded(account.send(message), timeout_ms).await, |r| {
                let word = state_word(r.state());
                match (r.repeat, r.state()) {
                    (true, _) => format!("repeat {word} {}", r.balance),
                    (false, State::Declined) => format!("declined {}", r.balance),
                    (false, _) => format!("ok {}", r.balance),
                }
            })
        }
        ["credit", id, from, amount] => {
            let message = Credit {
                transfer_id: number(id),
                from: (*from).to_owned(),
                amount: number(amount),
            };
            describe(bounded(account.send(message), timeout_ms).await, |r| {
                format!("ok {}", r.balance)
            })
        }
        ["dump"] => describe(bounded(account.send(Dump {}), timeout_ms).await, dump_line),
        _ => ("HANDLER", format!("not a message: {line}")),
    }
}

fn serve_client(stream: TcpStream, system: &System, tasks: &Handle) {
    let Ok(writer) = stream.try_clone() else {
        return;
    };
    let _ = writer.set_write_timeout(Some(Duration::from_secs(5)));
    let reply_to = Arc::new(Mutex::new(writer));
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { return };
        let words: Vec<&str> = line.splitn(4, ' ').collect();
        let ["CALL", tag, timeout_ms, rest] = words.as_slice() else {
            answer(
                &reply_to,
                "?",
                "HANDLER",
                "expected CALL <tag> <timeout_ms> <actor> <message>",
            );
            continue;
        };
        let (Ok(timeout_ms), Some((actor, message))) = (timeout_ms.parse(), rest.split_once(' '))
        else {
            answer(&reply_to, tag, "HANDLER", "a bad call");
            continue;
        };
        let (system, reply_to) = (system.clone(), reply_to.clone());
        let (tag, actor, message) = ((*tag).to_owned(), actor.to_owned(), message.to_owned());
        tasks.spawn(async move {
            let (kind, text) = serve(&system, timeout_ms, &actor, &message).await;
            answer(&reply_to, &tag, kind, &text);
        });
    }
}

fn answer(reply_to: &Mutex<TcpStream>, tag: &str, kind: &str, text: &str) {
    if let Ok(mut stream) = reply_to.lock() {
        let text = text.replace('\n', " ");
        // One write. `writeln!` on a bare stream makes one per piece, and with no `TCP_NODELAY` the rest then waits for the
        // first piece's delayed acknowledgement, about 40 ms, on every answer.
        let _ = stream.write_all(format!("END {tag} {kind} {text}\n").as_bytes());
    }
}

/// A port to bind on loopback. Without the flag, whichever port is free. `System` publishes what its listener is bound to, so a
/// node with `--port` is reached at `127.0.0.1:<port>` from every machine that forwards that port.
fn port(flags: &Flags, name: &str) -> Result<u16> {
    u16::try_from(flags.or(name, 0)?).map_err(|e| format!("--{name}: {e}"))
}

fn node(flags: &Flags) -> Result {
    let choice = StoreChoice::from_flags(
        flags.named.get("store").map(String::as_str),
        flags.named.get("postgres-url").map(String::as_str),
        flags.named.get("postgres-commit").map(String::as_str),
    )?;
    let id = flags.number("node")?;
    let sabotage = Sabotage::parse(&flags.text("sabotage").unwrap_or_else(|_| "none".to_owned()))?;

    let scan = TimerScan::default();
    let scan = TimerScan {
        every: flags.ms("scan-ms", scan.every)?,
        scanner_renew: flags.ms("scanner-renew-ms", scan.scanner_renew)?,
        scanner_expiry: flags.ms("scanner-expiry-ms", scan.scanner_expiry)?,
        rewake: flags.ms("rewake-ms", scan.rewake)?,
        rewake_cap: flags.ms("rewake-cap-ms", scan.rewake_cap)?,
    };
    let idle = Duration::from_millis(flags.or("idle-ms", 300_000)?);

    let tls_dir = flags.text("tls-dir")?;
    let read = |name: String| {
        fs::read(Path::new(&tls_dir).join(&name)).map_err(|e| format!("{name}: {e}"))
    };
    let tls = Tls {
        authority: read("ca.pem".to_owned())?,
        certificate: read(format!("node-{id}.pem"))?,
        key: read(format!("node-{id}.key"))?,
    };
    let listener =
        TcpListener::bind(("127.0.0.1", port(flags, "port")?)).map_err(|e| e.to_string())?;
    let address = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .to_string();

    let store = open_store(&choice, || {
        let env = |name: &str| std::env::var(name).map_err(|_| format!("{name} is not set"));
        let s3 = S3Config::new()
            .region(Region::new(env("AWS_REGION")?))
            .credentials_provider(Credentials::new(
                env("AWS_ACCESS_KEY_ID")?,
                env("AWS_SECRET_ACCESS_KEY")?,
                None,
                None,
                "environment",
            ));
        let endpoint = flags.named.get("s3-endpoint").map(String::as_str);
        let bucket = Bucket::new(s3, flags.text("bucket")?, endpoint);
        Ok(Arc::new(bucket))
    })?;

    let system = System::builder()
        .node(id)
        .bucket(store)
        .messaging(MessagingOptions::new(listener, tls))
        .data_dir(flags.text("root")?)
        .idle_after(idle)
        .timer_scan(scan)
        .provide(Settings { node: id, sabotage })
        .register::<Account>()
        .start()
        .map_err(|e| e.to_string())?;

    let tasks = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let handle = tasks.handle().clone();
    let clients =
        TcpListener::bind(("127.0.0.1", port(flags, "client-port")?)).map_err(|e| e.to_string())?;
    let client_port = clients.local_addr().map_err(|e| e.to_string())?.port();
    let system_handle = system.clone();
    thread::spawn(move || {
        for stream in clients.incoming().flatten() {
            let (system, handle) = (system_handle.clone(), handle.clone());
            thread::spawn(move || serve_client(stream, &system, &handle));
        }
    });
    // A stopped node won't run again, so this process has nothing left to do, and a supervisor can start it again.
    let watching = system.clone();
    let on_stop = tasks.handle().clone();
    thread::spawn(move || {
        let stopped = on_stop.block_on(watching.stopped());
        eprintln!("bank-actor node: {stopped}. Exiting.");
        std::process::exit(EXIT_NODE_STOPPED);
    });
    // If the node stops first, the thread above ends the process.
    if tasks.block_on(system.ready()).is_ok() {
        println!("READY node={id} messaging={address} client_port={client_port}");
    }

    loop {
        thread::sleep(Duration::from_secs(2));
        let c = system.request_counts();
        let u = system.unknown_names();
        println!(
            "COUNTS node={id} responses_sent={} responses_delivered={} responses_lost={} replies_too_large={} sends_lost={} bad_kept={} unknown_messages={} unknown_timers={}",
            c.responses_sent,
            c.responses_delivered,
            c.responses_lost,
            c.replies_too_large,
            c.sends_lost,
            c.bad_kept,
            u.messages,
            u.timers,
        );
    }
}

/// How this process exits when its node stops by itself. A bad flag or a failed start exits with 2.
const EXIT_NODE_STOPPED: i32 = 3;

fn call(flags: &Flags) -> Result {
    let port = flags.number("port")?;
    let stream = TcpStream::connect(("127.0.0.1", port as u16)).map_err(|e| e.to_string())?;
    let mut writer = stream.try_clone().map_err(|e| e.to_string())?;
    let line = format!(
        "CALL 1 {} {} {}",
        flags.or("timeout-ms", 0)?,
        flags.text("actor")?,
        flags.rest.join(" "),
    );
    writeln!(writer, "{line}").map_err(|e| e.to_string())?;
    let mut answer = String::new();
    BufReader::new(stream)
        .read_line(&mut answer)
        .map_err(|e| e.to_string())?;
    print!("{answer}");
    Ok(())
}

fn main() {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    let done = Flags::parse(args).and_then(|flags| match command.as_str() {
        "node" => node(&flags),
        "certs" => certs(&flags),
        "call" => call(&flags),
        other => Err(format!("expected node, call or certs, not {other:?}")),
    });
    if let Err(error) = done {
        eprintln!("bank-actor {command}: {error}");
        std::process::exit(2);
    }
}
