//! `bank node` runs one node. `bank call` sends one message through a node. `bank certs` makes the
//! certificates. See `README.md`.
//!
//! Nothing in temperd lets a program that is not a node reach an actor, so each node has a client port on
//! loopback, with no TLS, that speaks one line of text each way:
//!
//!     CALL <tag> <budget_ms> <actor> <message>
//!     END <tag> OK <reply> | END <tag> HANDLER <error> | END <tag> NEVERRAN <why> | END <tag> UNKNOWN <why>
use aws_sdk_s3::config::{Builder as S3Config, Credentials, Region};
use bank::{Account, Sabotage, Settings, configure};
use rcgen::{
    BasicConstraints, CertificateParams, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose,
};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use temperd_execution::Config;
use temperd_messaging::SendError;
use temperd_messaging::retry::send_with_budget;
use temperd_ownership::Process;
use temperd_runtime::store_choice::{StoreChoice, open_store};
use temperd_runtime::{Event, MessagingOptions, Options, Runtime, TLS_NAME, Threads, Tls};
use temperd_s3::Bucket;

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
    /// A setting that keeps its production value unless a flag names another.
    fn or(&self, name: &str, otherwise: u64) -> Result<u64> {
        if self.named.contains_key(name) {
            self.number(name)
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

/// What the node's one loop waits for. `Runtime` holds a `Receiver`, so it is not `Sync`, and this one
/// thread owns it and takes everything from one channel.
enum Feed {
    Call {
        reply_to: Arc<Mutex<TcpStream>>,
        tag: String,
        budget_ms: u64,
        actor: String,
        message: String,
    },
    Event(Event),
    Tick,
}

fn serve_client(stream: TcpStream, feed: &Sender<Feed>) {
    let Ok(writer) = stream.try_clone() else {
        return;
    };
    let _ = writer.set_write_timeout(Some(Duration::from_secs(5)));
    let reply_to = Arc::new(Mutex::new(writer));
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { return };
        let words: Vec<&str> = line.splitn(5, ' ').collect();
        let ["CALL", tag, budget_ms, actor, message] = words.as_slice() else {
            answer(
                &reply_to,
                "?",
                "HANDLER",
                "expected CALL <tag> <budget_ms> <actor> <message>",
            );
            continue;
        };
        let Ok(budget_ms) = budget_ms.parse() else {
            answer(&reply_to, tag, "HANDLER", "a bad budget");
            continue;
        };
        let call = Feed::Call {
            reply_to: reply_to.clone(),
            tag: (*tag).to_owned(),
            budget_ms,
            actor: (*actor).to_owned(),
            message: (*message).to_owned(),
        };
        if feed.send(call).is_err() {
            return;
        }
    }
}

fn answer(reply_to: &Mutex<TcpStream>, tag: &str, kind: &str, text: &str) {
    if let Ok(mut stream) = reply_to.lock() {
        let text = text.replace('\n', " ");
        let _ = writeln!(stream, "END {tag} {kind} {text}");
    }
}

fn node(flags: &Flags) -> Result {
    let choice = StoreChoice::from_flags(
        flags.named.get("store").map(String::as_str),
        flags.named.get("postgres-url").map(String::as_str),
        flags.named.get("postgres-commit").map(String::as_str),
    )?;
    let id = flags.number("node")?;
    let sabotage = Sabotage::parse(&flags.text("sabotage").unwrap_or_else(|_| "none".to_owned()))?;
    configure(Settings { node: id, sabotage });

    let defaults = Config::default();
    let mut execution = Config {
        idle_ms: flags.or("idle-ms", defaults.idle_ms)?,
        ..defaults
    };
    let timers = &mut execution.timers;
    timers.scan_ms = flags.or("scan-ms", timers.scan_ms)?;
    timers.scanner_renew_ms = flags.or("scanner-renew-ms", timers.scanner_renew_ms)?;
    timers.scanner_expiry_ms = flags.or("scanner-expiry-ms", timers.scanner_expiry_ms)?;
    timers.rewake_ms = flags.or("rewake-ms", timers.rewake_ms)?;
    timers.rewake_cap_ms = flags.or("rewake-cap-ms", timers.rewake_cap_ms)?;

    let tls_dir = flags.text("tls-dir")?;
    let read = |name: String| {
        fs::read(Path::new(&tls_dir).join(&name)).map_err(|e| format!("{name}: {e}"))
    };
    let tls = Tls {
        authority: read("ca.pem".to_owned())?,
        certificate: read(format!("node-{id}.pem"))?,
        key: read(format!("node-{id}.key"))?,
    };

    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    let address = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .to_string();
    let options = Options {
        process: Process {
            node: id,
            boot: flags.or("boot", 1)?,
        },
        address: address.clone(),
        root: flags.text("root")?,
        execution,
        storage: temperd_storage::Config::default(),
        threads: Threads::default(),
        record: false,
        // This bank's actors take what they need from a global, so there is nothing to share.
        shared: Arc::new(()),
    };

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

    let mut runtime = Runtime::<Account>::start_with_messaging(
        options,
        store,
        MessagingOptions::new(listener, tls),
    )
    .map_err(|e| e.to_string())?;

    let (feed, fed) = mpsc::channel();
    let events = runtime
        .take_events()
        .ok_or("the events are already taken")?;
    let to_loop = feed.clone();
    thread::spawn(move || {
        while let Ok(event) = events.recv() {
            if to_loop.send(Feed::Event(event)).is_err() {
                return;
            }
        }
    });
    let to_loop = feed.clone();
    thread::spawn(move || {
        while to_loop.send(Feed::Tick).is_ok() {
            thread::sleep(Duration::from_secs(2));
        }
    });
    let clients = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    let client_port = clients.local_addr().map_err(|e| e.to_string())?.port();
    let to_loop = feed;
    thread::spawn(move || {
        for stream in clients.incoming().flatten() {
            let feed = to_loop.clone();
            thread::spawn(move || serve_client(stream, &feed));
        }
    });
    println!("READY node={id} messaging={address} client_port={client_port}");

    let mut waiting: BTreeMap<u64, (Arc<Mutex<TcpStream>>, String)> = BTreeMap::new();
    let mut next_call = 0;
    for item in fed {
        match item {
            Feed::Call {
                reply_to,
                tag,
                budget_ms,
                actor,
                message,
            } => {
                next_call += 1;
                waiting.insert(next_call, (reply_to, tag));
                runtime.call(send_with_budget(
                    next_call,
                    actor,
                    message.into_bytes(),
                    None,
                    budget_ms,
                ));
            }
            Feed::Event(Event::Finished { call, result }) => {
                if let Some((reply_to, tag)) = waiting.remove(&call) {
                    let (kind, text) = describe(result);
                    answer(&reply_to, &tag, kind, &text);
                }
            }
            Feed::Event(Event::DeliveryEnded {
                from,
                message,
                result,
                // Only for a caller that keeps a value with its send, and this bank keeps none.
                kept: _,
            }) => {
                let (kind, text) = describe(result);
                if kind != "OK" {
                    let text = text.replace(' ', "_");
                    println!("EV delivery from={from} message={message} ended={kind} why={text}");
                }
            }
            Feed::Event(Event::Stopped(reason)) => {
                // This node would answer `Refused(Fenced)` from now on. Parked: a stopped node stays
                // stopped until restarted, so it goes away, and its clients find another node.
                println!("EV stopped node={id} reason={}", reason.replace(' ', "_"));
                std::process::exit(3);
            }
            Feed::Event(_) => {}
            Feed::Tick => {
                let c = runtime.messaging_counts().unwrap_or_default();
                let w = runtime.wake_counts();
                println!(
                    "COUNTS node={id} lookup_reads={} lease_reads={} handler_send_errors={} refusal_limit_ended={} wakes_taken={} wakes_dropped={} wakes_too_many={} longest_step_ms={}",
                    c.lookup_reads,
                    c.lease_reads,
                    c.handler_send_errors,
                    c.refusal_limit_ended,
                    w.taken,
                    w.dropped,
                    w.too_many_waiting,
                    runtime.longest_step_ms(),
                );
            }
        }
    }
    Ok(())
}

/// How a send ended, as the client port says it.
fn describe(result: std::result::Result<Vec<u8>, SendError>) -> (&'static str, String) {
    match result {
        Ok(reply) => ("OK", String::from_utf8_lossy(&reply).into_owned()),
        Err(SendError::Handler(error)) => ("HANDLER", error),
        Err(SendError::NeverRan(why)) => ("NEVERRAN", format!("{why:?}")),
        Err(SendError::Unknown(why)) => ("UNKNOWN", why),
    }
}

fn call(flags: &Flags) -> Result {
    let port = flags.number("port")?;
    let stream = TcpStream::connect(("127.0.0.1", port as u16)).map_err(|e| e.to_string())?;
    let mut writer = stream.try_clone().map_err(|e| e.to_string())?;
    let line = format!(
        "CALL 1 {} {} {}",
        flags.or("budget-ms", 30_000)?,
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
        eprintln!("bank {command}: {error}");
        std::process::exit(2);
    }
}
