//! Spans of what a program spent its time on, sent to an OpenTelemetry collector and read back by nothing.
//!
//! A program names a stage with [`begin`], and the span ends when what `begin` returned is dropped. A [`Span`] holds
//! nothing its holder can read: its one field is private, and it has no method and no trait but `Drop`. So nothing a
//! program computes can depend on it, and admission's verdict stays as clock-free with spans as without them
//! (S-VERIFY-07). [`note`], [`count`] and [`failed`] put values in, and nothing comes out. [`send`], once at the
//! program's end, posts every span that ended as OTLP/HTTP JSON.
//!
//! It is on only when the standard variable `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT` or `OTEL_EXPORTER_OTLP_ENDPOINT`
//! names a collector. With neither set, `begin` reads no clock and keeps nothing, and `send` sends nothing. Beside them
//! it reads, as OpenTelemetry's specification names them: `TRACEPARENT`, which makes the spans part of the caller's
//! trace; `OTEL_EXPORTER_OTLP_HEADERS`; `OTEL_SERVICE_NAME`; and `OTEL_RESOURCE_ATTRIBUTES`. A program run by the I/O
//! crate is given none of them (`ran_under` clears its environment).
//!
//! It speaks plain `http://` only, to a collector beside the program, where OTLP's default endpoint is. TLS would put a
//! TLS library under admission, which links nothing past the core and this crate. A failure to send is one line on
//! standard error. It changes no exit code and no output.

use std::cell::RefCell;
use std::env;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// OTLP's default export timeout (the specification's `OTEL_EXPORTER_OTLP_TIMEOUT` default, 10 s), for connecting,
/// writing and reading the answer, so a collector that went away holds a program's end for no longer than that.
const WAIT: Duration = Duration::from_secs(10);
/// Spans in one request. An OTLP/HTTP receiver refuses a body past its limit (the collector's default is 20 MiB), and a
/// span here is well under 1 KiB, so 1,000 a request keeps every body far below it.
const SPANS_A_REQUEST: usize = 1000;

/// A stage being timed, ended when it is dropped. Nothing can be read from it.
pub struct Span(Option<Open>);

/// What a span was told, for passing a parent to another thread. Nothing can be read from it.
#[derive(Clone, Copy)]
pub struct Carried(Option<[u8; 8]>);

struct Open {
    name: &'static str,
    id: [u8; 8],
    parent: Option<[u8; 8]>,
    start_unix: u128,
    start: Instant,
    attributes: Vec<(&'static str, Attribute)>,
    failed: bool,
}

enum Attribute {
    Text(String),
    Number(u64),
}

struct Ended {
    open: Open,
    end_unix: u128,
}

struct Setup {
    target: Result<Target, &'static str>,
    url: String,
    headers: Vec<(String, String)>,
    trace: [u8; 16],
    parent: Option<[u8; 8]>,
    seed: u64,
}

struct Target {
    host: String,
    path: String,
}

static ENDED: Mutex<Vec<Ended>> = Mutex::new(Vec::new());
/// The run's first span. Every span begun with no parent open where it began is its child, so a run is one trace with
/// one root, and no span stands apart from it.
static ROOT: OnceLock<[u8; 8]> = OnceLock::new();
static NEXT: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static OPEN: RefCell<Vec<[u8; 8]>> = const { RefCell::new(Vec::new()) };
}

fn variable(name: &str) -> Option<String> {
    env::var_os(name)?
        .into_string()
        .ok()
        .filter(|value| !value.trim().is_empty())
}

fn setup() -> Option<&'static Setup> {
    static SETUP: OnceLock<Option<Setup>> = OnceLock::new();
    SETUP.get_or_init(read_setup).as_ref()
}

fn read_setup() -> Option<Setup> {
    let url = match variable("OTEL_EXPORTER_OTLP_TRACES_ENDPOINT") {
        Some(url) => url.trim().to_string(),
        None => format!(
            "{}/v1/traces",
            variable("OTEL_EXPORTER_OTLP_ENDPOINT")?.trim().trim_end_matches('/')
        ),
    };
    let drawn = drawn();
    let (trace, parent) = match variable("TRACEPARENT").as_deref().and_then(of_traceparent) {
        Some((trace, parent)) => (trace, Some(parent)),
        None => (drawn, None),
    };
    let mut seed = [0_u8; 8];
    seed.copy_from_slice(drawn.get(8..).unwrap_or(&[0; 8]));
    Some(Setup {
        target: target_of(&url),
        url,
        headers: pairs(variable("OTEL_EXPORTER_OTLP_HEADERS").as_deref().unwrap_or("")),
        trace,
        parent,
        seed: u64::from_le_bytes(seed),
    })
}

/// The host and path of a plain-HTTP address, or why it is none.
fn target_of(url: &str) -> Result<Target, &'static str> {
    let rest = url
        .strip_prefix("http://")
        .ok_or("the endpoint is not http://, the one scheme this sends to")?;
    let (host, path) = match rest.split_once('/') {
        Some((host, path)) => (host, format!("/{path}")),
        None => (rest, "/".to_string()),
    };
    let bad = |text: &str| text.is_empty() || text.bytes().any(|byte| byte.is_ascii_control() || byte == b' ');
    if bad(host) || bad(&path) {
        return Err("the endpoint names no host, or holds a space or a control character");
    }
    Ok(Target {
        host: host.to_string(),
        path,
    })
}

/// `key=value` pairs, comma-separated, as the specification writes headers and resource attributes. A pair with a
/// control character in it is left out, so no header can end early and start another.
fn pairs(text: &str) -> Vec<(String, String)> {
    let pair = |item: &str| {
        let (key, value) = item.split_once('=')?;
        let (key, value) = (key.trim(), value.trim());
        let clean = |text: &str| !text.is_empty() && !text.bytes().any(|byte| byte.is_ascii_control());
        (clean(key) && clean(value)).then(|| (key.to_string(), value.to_string()))
    };
    text.split(',').filter_map(pair).collect()
}

/// A W3C `traceparent`: version 00, a trace id and a parent id, neither all zeros.
fn of_traceparent(text: &str) -> Option<([u8; 16], [u8; 8])> {
    let mut parts = text.trim().split('-');
    let (version, trace, parent, _flags) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    if version != "00" || parts.next().is_some() {
        return None;
    }
    let (mut trace_id, mut parent_id) = ([0_u8; 16], [0_u8; 8]);
    unhex(trace, &mut trace_id)?;
    unhex(parent, &mut parent_id)?;
    (trace_id != [0; 16] && parent_id != [0; 8]).then_some((trace_id, parent_id))
}

fn unhex(text: &str, into: &mut [u8]) -> Option<()> {
    if text.len() != into.len().checked_mul(2)? {
        return None;
    }
    for (byte, pair) in into.iter_mut().zip(text.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(core::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(())
}

/// Sixteen bytes no other run shares, for the trace and the span ids: the kernel's randomness, or the clock where
/// there is none to read.
fn drawn() -> [u8; 16] {
    let mut bytes = [0_u8; 16];
    let read = File::open("/dev/urandom").and_then(|mut file| file.read_exact(&mut bytes));
    if read.is_err() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        bytes = nanos.to_le_bytes();
    }
    bytes
}

fn next_id(seed: u64) -> [u8; 8] {
    // splitmix64 over a counter: distinct ids for every span of a run, from the run's own draw.
    let count = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut mixed = seed.wrapping_add(count.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    mixed ^= mixed >> 31;
    (if mixed == 0 { 1 } else { mixed }).to_be_bytes()
}

fn now_unix() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos())
}

/// Starts timing a stage, a child of the span open on this thread, or of what [`within`] carried here, or else of the
/// run's first span. The first span is the child of the caller's `TRACEPARENT`, if one. With no collector named, it reads no clock and keeps nothing.
pub fn begin(name: &'static str) -> Span {
    let Some(setup) = setup() else {
        return Span(None);
    };
    let id = next_id(setup.seed);
    let parent = OPEN.with(|open| {
        let mut open = open.borrow_mut();
        let parent = open.last().copied();
        open.push(id);
        parent
    });
    let parent = parent.or_else(|| {
        let root = *ROOT.get_or_init(|| id);
        if root == id { setup.parent } else { Some(root) }
    });
    Span(Some(Open {
        name,
        id,
        parent,
        start_unix: now_unix(),
        start: Instant::now(),
        attributes: Vec::new(),
        failed: false,
    }))
}

/// Gives a span a text attribute.
pub fn note(span: &mut Span, key: &'static str, value: &str) {
    if let Some(open) = &mut span.0 {
        open.attributes.push((key, Attribute::Text(value.to_string())));
    }
}

/// Gives a span a number attribute.
pub fn count(span: &mut Span, key: &'static str, value: u64) {
    if let Some(open) = &mut span.0 {
        open.attributes.push((key, Attribute::Number(value)));
    }
}

/// Marks a span's stage as one that failed: OTLP's error status.
pub fn failed(span: &mut Span) {
    if let Some(open) = &mut span.0 {
        open.failed = true;
    }
}

/// The span open on this thread, for [`within`] on another.
pub fn carried() -> Carried {
    if setup().is_none() {
        return Carried(None);
    }
    Carried(OPEN.with(|open| open.borrow().last().copied()))
}

/// Runs work with what [`carried`] took as the parent of the spans this thread begins in it.
pub fn within<R>(carried: Carried, work: impl FnOnce() -> R) -> R {
    let Carried(Some(parent)) = carried else {
        return work();
    };
    OPEN.with(|open| open.borrow_mut().push(parent));
    let answer = work();
    OPEN.with(|open| {
        let mut open = open.borrow_mut();
        if let Some(at) = open.iter().rposition(|id| *id == parent) {
            open.remove(at);
        }
    });
    answer
}

impl Drop for Span {
    fn drop(&mut self) {
        let Some(open) = self.0.take() else {
            return;
        };
        let elapsed = open.start.elapsed().as_nanos();
        OPEN.with(|stack| {
            let mut stack = stack.borrow_mut();
            if let Some(at) = stack.iter().rposition(|id| *id == open.id) {
                stack.remove(at);
            }
        });
        let end_unix = open.start_unix.saturating_add(elapsed);
        ENDED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Ended { open, end_unix });
    }
}

/// Sends every span that has ended, under this service name unless `OTEL_SERVICE_NAME` names another. A program calls
/// it once, at its end, after its own output.
pub fn send(service: &'static str) {
    let Some(setup) = setup() else {
        return;
    };
    let ended = std::mem::take(&mut *ENDED.lock().unwrap_or_else(PoisonError::into_inner));
    if ended.is_empty() {
        return;
    }
    let target = match &setup.target {
        Ok(target) => target,
        Err(why) => {
            say_on_errors(&format!(
                "telemetry: {} spans not sent to {}: {why}",
                ended.len(),
                setup.url
            ));
            return;
        }
    };
    let resource = resource_json(service);
    for chunk in ended.chunks(SPANS_A_REQUEST) {
        let body = body_json(setup, &resource, chunk);
        if let Err(why) = post(target, &setup.headers, &body) {
            say_on_errors(&format!(
                "telemetry: {} spans not sent to {}: {why}",
                chunk.len(),
                setup.url
            ));
        }
    }
}

fn say_on_errors(line: &str) {
    let mut errors = io::stderr().lock();
    drop(errors.write_all(line.as_bytes()).and_then(|()| errors.write_all(b"\n")));
}

fn post(target: &Target, headers: &[(String, String)], body: &str) -> Result<(), String> {
    let address = target
        .host
        .to_socket_addrs()
        .map_err(|error| format!("no address for {}: {}", target.host, error.kind()))?
        .next()
        .ok_or_else(|| format!("no address for {}", target.host))?;
    let mut stream =
        TcpStream::connect_timeout(&address, WAIT).map_err(|error| format!("connecting: {}", error.kind()))?;
    drop(stream.set_write_timeout(Some(WAIT)));
    drop(stream.set_read_timeout(Some(WAIT)));
    let mut request = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        target.path,
        target.host,
        body.len()
    );
    for (name, value) in headers {
        drop(write!(request, "{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    request.push_str(body);
    stream
        .write_all(request.as_bytes())
        .map_err(|error| format!("sending: {}", error.kind()))?;
    let mut answer = Vec::new();
    drop(stream.take(4096).read_to_end(&mut answer));
    let status_line = String::from_utf8_lossy(&answer);
    let status = status_line.split(' ').nth(1).unwrap_or("no answer");
    if status.starts_with('2') {
        Ok(())
    } else {
        Err(format!("the collector answered {status}"))
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        drop(write!(text, "{byte:02x}"));
        text
    })
}

fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if control.is_control() => drop(write!(out, "\\u{:04x}", u32::from(control))),
            other => out.push(other),
        }
    }
    out
}

fn text_attribute(key: &str, value: &str) -> String {
    format!(
        r#"{{"key":"{}","value":{{"stringValue":"{}"}}}}"#,
        escaped(key),
        escaped(value)
    )
}

fn resource_json(service: &'static str) -> String {
    let service = variable("OTEL_SERVICE_NAME").unwrap_or_else(|| service.to_string());
    let version = temper_ir::built_from::stamped().map_or("development", |from| from.commit);
    let mut attributes = vec![
        text_attribute("service.name", &service),
        text_attribute("service.version", version),
    ];
    let given = pairs(variable("OTEL_RESOURCE_ATTRIBUTES").as_deref().unwrap_or(""));
    let ours = ["service.name", "service.version"];
    attributes.extend(
        given
            .iter()
            .filter(|(key, _)| !ours.contains(&key.as_str()))
            .map(|(key, value)| text_attribute(key, value)),
    );
    format!(r#"{{"attributes":[{}]}}"#, attributes.join(","))
}

fn body_json(setup: &Setup, resource: &str, ended: &[Ended]) -> String {
    let trace = hex(&setup.trace);
    let spans: Vec<String> = ended.iter().map(|one| span_json(&trace, one)).collect();
    format!(
        r#"{{"resourceSpans":[{{"resource":{resource},"scopeSpans":[{{"scope":{{"name":"temper-v2"}},"spans":[{}]}}]}}]}}"#,
        spans.join(",")
    )
}

fn span_json(trace: &str, ended: &Ended) -> String {
    let Ended { open, end_unix } = ended;
    let attributes: Vec<String> = open
        .attributes
        .iter()
        .map(|(key, value)| match value {
            Attribute::Text(text) => text_attribute(key, text),
            Attribute::Number(number) => {
                format!(r#"{{"key":"{}","value":{{"intValue":"{number}"}}}}"#, escaped(key))
            }
        })
        .collect();
    let parent = open
        .parent
        .map_or(String::new(), |parent| format!(r#""parentSpanId":"{}","#, hex(&parent)));
    let status = if open.failed { r#","status":{"code":2}"# } else { "" };
    format!(
        r#"{{"traceId":"{trace}","spanId":"{}",{parent}"name":"{}","kind":1,"startTimeUnixNano":"{}","endTimeUnixNano":"{end_unix}","attributes":[{}]{status}}}"#,
        hex(&open.id),
        escaped(open.name),
        open.start_unix,
        attributes.join(",")
    )
}
