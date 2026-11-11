//! A request's HTTP/1.1 frame, and its answer's. It decides nothing of what they mean: it reads one request from the
//! bytes as they come, and refuses what it can't frame one way. A request two readers would frame two ways is how one
//! smuggles another, so a body has one length, and chunks are refused. HTTP's framing is the only thing here; whoever
//! moves the bytes also holds the connection.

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

/// What the bytes so far come to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Framing {
    /// More is needed.
    More,
    Whole(ApiRequest),
    /// It is no request this reads, and this is what its sender hears.
    Refused(ApiAnswer),
}

fn fits(limit: temper_ir::limits::Limit<Bytes>, length: usize) -> bool {
    limit.within(Bytes(u64::try_from(length).unwrap_or(u64::MAX))).is_ok()
}

/// What its sender hears of a request past this limit.
fn past(status: Status, code: &str, limit: temper_ir::limits::Limit<Bytes>) -> Framing {
    Framing::Refused(refused_past(status, code, None, limit))
}

fn bad_request() -> Framing {
    Framing::Refused(refused(Status::Malformed, "malformed_request"))
}

/// What a head says.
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

/// What these bytes, all that came so far, come to.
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

/// An answer as the wire takes it, which closes its connection.
pub fn framed(answer: &ApiAnswer) -> Vec<u8> {
    let mut out = format!("{VERSION} {} -{LINE_ENDS}connection: close{LINE_ENDS}", answer.status).into_bytes();
    for (name, value) in &answer.headers {
        out.extend_from_slice(format!("{name}: {value}{LINE_ENDS}").as_bytes());
    }
    out.extend_from_slice(format!("{LENGTH}: {}{LINE_ENDS}{LINE_ENDS}", answer.body.len()).as_bytes());
    out.extend_from_slice(&answer.body);
    out
}

/// What a caller hears whose whole request waited for its node to be ready past the time a listener gives a whole
/// request (S-CLUSTER-03, DST-FINDINGS 169): what a call that never ran hears, a 503 `unavailable` that nothing of it
/// committed, so a caller may ask again under its key (S-COMMIT-02). Then its connection is closed.
pub fn not_ready() -> Vec<u8> {
    framed(&failed(FailureCode::Runtime))
}

/// What a caller hears whose connection came past how many a node's listener takes at once (S-TENANT-04, decision
/// 155): a 503 `busy` that names that limit and the reason written for it, and when to ask again, which is once every
/// connection out now has had the whole of its request's time. Then its connection is closed.
pub fn busy() -> Vec<u8> {
    let mut answer = refused_past(Status::Unavailable, "busy", None, REQUESTS_AT_ONCE);
    let Milliseconds(within) = REQUEST_READ_WITHIN.value();
    let wait = Duration::from_millis(within);
    let seconds = wait.as_secs().saturating_add(u64::from(wait.subsec_nanos() > 0));
    answer.headers.push((String::from(RETRY_AFTER), seconds.to_string()));
    framed(&answer)
}
