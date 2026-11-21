use core::time::Duration;

use temper_ir::limits::{Bytes, Milliseconds, REQUEST_BODY, REQUEST_HEAD, REQUEST_READ_WITHIN, REQUESTS_AT_ONCE};

use temper_kernel::outcome::FailureCode;

use crate::refusal::{Status, failed, refused, refused_past};
use crate::{ApiAnswer, ApiRequest};

const VERSION: &str = "HTTP/1.1";
const HEAD_ENDS: &[u8] = b"\r\n\r\n";
const LINE_ENDS: &str = "\r\n";
const LENGTH: &str = "content-length";
const CHUNKS: &str = "transfer-encoding";
const RETRY_AFTER: &str = "retry-after";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Framing {
    More,
    Whole(ApiRequest),
    Refused(ApiAnswer),
}

fn fits(limit: temper_ir::limits::Limit<Bytes>, length: usize) -> bool {
    limit.within(Bytes(u64::try_from(length).unwrap_or(u64::MAX))).is_ok()
}

fn past(status: Status, code: &str, limit: temper_ir::limits::Limit<Bytes>) -> Framing {
    Framing::Refused(refused_past(status, code, None, limit))
}

fn bad_request() -> Framing {
    Framing::Refused(refused(Status::Malformed, "malformed_request"))
}

struct Head {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    length: usize,
}

fn read_head(head: &[u8]) -> Option<Head> {
    let text = std::str::from_utf8(head).ok()?;
    let mut lines = text.split(LINE_ENDS).filter(|line| !line.is_empty());
    let mut words = lines.next()?.split(' ');
    let (method, path, version) = (words.next()?, words.next()?, words.next()?);
    if version != VERSION || words.next().is_some() {
        return None;
    }
    let mut headers = Vec::new();
    let mut length = None;
    for line in lines {
        let (name, value) = line.split_once(':')?;
        let value = value.trim();
        if name.is_empty() || name.ends_with(' ') || name.eq_ignore_ascii_case(CHUNKS) {
            return None;
        }
        if name.eq_ignore_ascii_case(LENGTH) && length.replace(value.parse::<usize>().ok()?).is_some() {
            return None;
        }
        headers.push((name.to_owned(), value.to_owned()));
    }
    Some(Head {
        method: method.to_owned(),
        path: path.to_owned(),
        headers,
        length: length.unwrap_or(0),
    })
}

pub fn frame(held: &[u8]) -> Framing {
    let ends = held.windows(HEAD_ENDS.len()).position(|window| window == HEAD_ENDS);
    let Some(body_at) = ends.and_then(|at| at.checked_add(HEAD_ENDS.len())) else {
        if fits(REQUEST_HEAD, held.len()) {
            return Framing::More;
        }
        return past(Status::HeadTooLong, "head_past_its_limit", REQUEST_HEAD);
    };
    if !fits(REQUEST_HEAD, body_at) {
        return past(Status::HeadTooLong, "head_past_its_limit", REQUEST_HEAD);
    }
    let Some(head) = held.get(..body_at).and_then(read_head) else {
        return bad_request();
    };
    if !fits(REQUEST_BODY, head.length) {
        return past(Status::BodyTooLong, "body_past_its_limit", REQUEST_BODY);
    }
    let Some(whole) = body_at.checked_add(head.length) else {
        return bad_request();
    };
    let Some(body) = held.get(body_at..whole) else {
        return Framing::More;
    };
    Framing::Whole(ApiRequest {
        method: head.method,
        path: head.path,
        headers: head.headers,
        body: body.to_vec(),
    })
}

pub fn framed(answer: &ApiAnswer) -> Vec<u8> {
    let mut out = format!("{VERSION} {} -{LINE_ENDS}connection: close{LINE_ENDS}", answer.status).into_bytes();
    for (name, value) in &answer.headers {
        out.extend_from_slice(format!("{name}: {value}{LINE_ENDS}").as_bytes());
    }
    out.extend_from_slice(format!("{LENGTH}: {}{LINE_ENDS}{LINE_ENDS}", answer.body.len()).as_bytes());
    out.extend_from_slice(&answer.body);
    out
}

/// The two probes a node's listener answers itself, which reach no actor: whether its process is up, and whether it is
/// ready to serve (S-CLUSTER-03).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    /// `/healthz`, answered while the process is up.
    Alive,
    /// `/readyz`, answered as unavailable until the node's start has ended, and after it by whether the bucket answers a
    /// listing.
    Ready,
}

/// The probe a request's path asks, if it asks one.
#[must_use]
pub fn probe_of(path: &str) -> Option<Probe> {
    match path {
        "/healthz" => Some(Probe::Alive),
        "/readyz" => Some(Probe::Ready),
        _ => None,
    }
}

/// What a listener answers a whole request it held to its deadline before its node was ready (S-CLUSTER-03): serve
/// frames it (`framed`), and the simulator's front gives it to its caller as it is.
pub fn not_ready() -> ApiAnswer {
    failed(FailureCode::Runtime)
}

pub fn busy() -> Vec<u8> {
    let mut answer = refused_past(Status::Unavailable, "busy", None, REQUESTS_AT_ONCE);
    let Milliseconds(within) = REQUEST_READ_WITHIN.value();
    let wait = Duration::from_millis(within);
    let seconds = wait.as_secs().saturating_add(u64::from(wait.subsec_nanos() > 0));
    answer.headers.push((String::from(RETRY_AFTER), seconds.to_string()));
    framed(&answer)
}
