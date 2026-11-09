//! What takes a connection (S-DOOR-06): the one way in. Whoever serves calls [`serve`] and names no socket.
//!
//! It opens the one listener its operator's configuration names, and nothing listens unless that says so. A name with
//! no host binds to loopback. It speaks only TLS, under the certificate that configuration names, with a deadline on
//! a whole request and on its answer, and a cap on a request's head, on its body and on connections at once. It reads
//! one HTTP/1.1 request a connection and closes after its answer. It decides nothing about a request but whether it
//! is one: what it means is for what it hands that to, and who sent it is that request's own credential.

use std::io::{self, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use temper_ir::limits::{
    Bytes, Count, Limit, Milliseconds, REQUEST_ANSWER_WITHIN, REQUEST_BODY, REQUEST_HEAD, REQUEST_READ_AT_ONCE,
    REQUEST_READ_WITHIN, REQUESTS_AT_ONCE,
};

use crate::IoFailure;

/// The host a listener's name with none binds to.
const LOOPBACK: &str = "127.0.0.1";

/// What an operator's configuration names of a listener.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListenerSettings {
    /// `host:port`, or `:port` for loopback.
    pub address: String,
    /// PEM files.
    pub certificate: String,
    pub key: String,
}

/// One request, as it came.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Incoming {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// Its answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outgoing {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// Why this is no request. It holds nothing the far side sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NoRequest {
    /// The connection ended, or its deadline passed.
    Gone,
    /// What came is no request this reads.
    Malformed,
    HeadTooLong,
    BodyTooLong,
}

fn failed(doing: &'static str) -> impl Fn(io::Error) -> IoFailure {
    move |error| IoFailure {
        doing,
        kind: error.kind(),
    }
}

fn within<A: temper_ir::limits::Amount>(limit: Limit<A>, amount: A) -> bool {
    limit.within(amount).is_ok()
}

fn duration(limit: Limit<Milliseconds>) -> Duration {
    let Milliseconds(ms) = limit.value();
    Duration::from_millis(ms)
}

/// The address to bind, which is loopback unless the configuration says otherwise.
pub fn bind_address(named: &str) -> String {
    match named.strip_prefix(':') {
        Some(port) => format!("{LOOPBACK}:{port}"),
        None => named.to_owned(),
    }
}

fn tls_config(settings: &ListenerSettings) -> Result<Arc<ServerConfig>, IoFailure> {
    let unreadable = |doing: &'static str| {
        move |_| IoFailure {
            doing,
            kind: ErrorKind::InvalidData,
        }
    };
    let chain = CertificateDer::pem_file_iter(&settings.certificate)
        .map_err(unreadable("reading a listener's certificate"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(unreadable("reading a listener's certificate"))?;
    let key = PrivateKeyDer::from_pem_file(&settings.key).map_err(unreadable("reading a listener's key"))?;
    let config = ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .map_err(|_| IoFailure {
            doing: "taking a listener's certificate and key",
            kind: ErrorKind::InvalidData,
        })?;
    Ok(Arc::new(config))
}

/// Takes connections for as long as this process lives, handing each request to `answer`, each on a thread of its own
/// with no more out at once than the cap. Comes back only if the listener can't start or stops taking connections.
pub fn serve(
    settings: &ListenerSettings,
    answer: Arc<dyn Fn(Incoming) -> Outgoing + Send + Sync>,
) -> Result<(), IoFailure> {
    let tls = tls_config(settings)?;
    let listener = TcpListener::bind(bind_address(&settings.address)).map_err(failed("binding a listener"))?;
    let out = Arc::new(AtomicU64::new(0));
    loop {
        let (stream, _) = listener.accept().map_err(failed("taking a connection"))?;
        // The far side pays for a refused connection only in its own connection.
        if !within(REQUESTS_AT_ONCE, Count(out.load(Ordering::SeqCst).saturating_add(1))) {
            continue;
        }
        out.fetch_add(1, Ordering::SeqCst);
        let (tls, answer, done) = (tls.clone(), answer.clone(), out.clone());
        let spawned = thread::Builder::new().spawn(move || {
            drop(one_connection(stream, tls, answer.as_ref()));
            done.fetch_sub(1, Ordering::SeqCst);
        });
        if spawned.is_err() {
            out.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// One connection: its handshake, its request and its answer, or what it heard instead.
fn one_connection(
    stream: TcpStream,
    tls: Arc<ServerConfig>,
    answer: &(dyn Fn(Incoming) -> Outgoing + Send + Sync),
) -> io::Result<()> {
    stream.set_read_timeout(Some(duration(REQUEST_READ_WITHIN)))?;
    stream.set_write_timeout(Some(duration(REQUEST_ANSWER_WITHIN)))?;
    let connection = ServerConnection::new(tls).map_err(|_| io::Error::from(ErrorKind::InvalidData))?;
    let mut secured = StreamOwned::new(connection, stream);
    let deadline = Instant::now().checked_add(duration(REQUEST_READ_WITHIN));
    let outgoing = match read_request(&mut secured, deadline) {
        Ok(incoming) => answer(incoming),
        Err(NoRequest::Gone) => return Ok(()),
        Err(NoRequest::Malformed) => refusal("400", "malformed_request"),
        Err(NoRequest::HeadTooLong) => refusal("431", "head_past_its_limit"),
        Err(NoRequest::BodyTooLong) => refusal("413", "body_past_its_limit"),
    };
    write_answer(&mut secured, &outgoing)
}

/// What a request that never reached anyone hears.
fn refusal(status: &str, code: &str) -> Outgoing {
    Outgoing {
        status: status.parse().unwrap_or(u16::MAX),
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: format!("{{\"code\":\"{code}\"}}").into_bytes(),
    }
}

/// More of what the far side sent, unless its deadline has passed or it has gone.
fn read_more(stream: &mut impl Read, deadline: Option<Instant>, held: &mut Vec<u8>) -> Result<(), NoRequest> {
    if deadline.is_none_or(|deadline| Instant::now() >= deadline) {
        return Err(NoRequest::Gone);
    }
    let Bytes(most) = REQUEST_READ_AT_ONCE.value();
    let mut chunk = vec![0; usize::try_from(most).unwrap_or(usize::MAX)];
    match stream.read(&mut chunk) {
        Ok(0) | Err(_) => Err(NoRequest::Gone),
        Ok(read) => {
            held.extend_from_slice(chunk.get(..read).ok_or(NoRequest::Gone)?);
            Ok(())
        }
    }
}

/// Where a request's head ends, if it has.
fn end_of_head(held: &[u8]) -> Option<usize> {
    held.windows(HEAD_ENDS.len())
        .position(|window| window == HEAD_ENDS)
        .and_then(|at| at.checked_add(HEAD_ENDS.len()))
}

const HEAD_ENDS: &[u8] = b"\r\n\r\n";

fn read_request(stream: &mut impl Read, deadline: Option<Instant>) -> Result<Incoming, NoRequest> {
    let mut held = Vec::new();
    let head_length = loop {
        if let Some(end) = end_of_head(&held) {
            break end;
        }
        let length = u64::try_from(held.len()).unwrap_or(u64::MAX);
        if !within(REQUEST_HEAD, Bytes(length)) {
            return Err(NoRequest::HeadTooLong);
        }
        read_more(stream, deadline, &mut held)?;
    };
    let head = held.get(..head_length).ok_or(NoRequest::Malformed)?;
    if !within(REQUEST_HEAD, Bytes(u64::try_from(head.len()).unwrap_or(u64::MAX))) {
        return Err(NoRequest::HeadTooLong);
    }
    let Head {
        method,
        path,
        headers,
        length,
    } = read_head(head)?;
    if !within(REQUEST_BODY, Bytes(length)) {
        return Err(NoRequest::BodyTooLong);
    }
    let whole = usize::try_from(length)
        .ok()
        .and_then(|length| length.checked_add(head_length))
        .ok_or(NoRequest::BodyTooLong)?;
    while held.len() < whole {
        read_more(stream, deadline, &mut held)?;
    }
    let body = held.get(head_length..whole).ok_or(NoRequest::Malformed)?.to_vec();
    Ok(Incoming {
        method,
        path,
        headers,
        body,
    })
}

/// What a request's head says.
struct Head {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    /// How long its body says it is.
    length: u64,
}

/// A request's head. A body has one length, or it is no request this reads, since a request two readers would frame two
/// ways is how one smuggles another.
fn read_head(head: &[u8]) -> Result<Head, NoRequest> {
    let text = std::str::from_utf8(head).map_err(|_| NoRequest::Malformed)?;
    let mut lines = text.split("\r\n").filter(|line| !line.is_empty());
    let first = lines.next().ok_or(NoRequest::Malformed)?;
    let [method, path, "HTTP/1.1"] = first.split(' ').collect::<Vec<_>>()[..] else {
        return Err(NoRequest::Malformed);
    };
    let mut headers = Vec::new();
    let mut length = None;
    for line in lines {
        let (name, value) = line.split_once(':').ok_or(NoRequest::Malformed)?;
        let value = value.trim();
        if name.is_empty() || name.ends_with(' ') || name.eq_ignore_ascii_case("transfer-encoding") {
            return Err(NoRequest::Malformed);
        }
        if name.eq_ignore_ascii_case("content-length") {
            let said: u64 = value.parse().map_err(|_| NoRequest::Malformed)?;
            if length.replace(said).is_some() {
                return Err(NoRequest::Malformed);
            }
        }
        headers.push((name.to_owned(), value.to_owned()));
    }
    Ok(Head {
        method: method.to_owned(),
        path: path.to_owned(),
        headers,
        length: length.unwrap_or(0),
    })
}

fn write_answer(stream: &mut (impl Read + Write), outgoing: &Outgoing) -> io::Result<()> {
    let mut head = format!("HTTP/1.1 {} -\r\nconnection: close\r\n", outgoing.status);
    for (name, value) in &outgoing.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str(&format!("content-length: {}\r\n\r\n", outgoing.body.len()));
    stream.write_all(head.as_bytes())?;
    stream.write_all(&outgoing.body)?;
    stream.flush()
}
