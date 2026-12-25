use core::time::Duration;

use temper_ir::limits::{Bytes, Milliseconds, REQUEST_BODY, REQUEST_HEAD, REQUEST_READ_WITHIN, REQUESTS_AT_ONCE};

use temper_kernel::outcome::FailureCode;

use crate::refusal::{Status, failed, refused, refused_past};
use crate::route::{Route, route_of};
use crate::{ApiAnswer, ApiRequest};

const VERSION: &str = "HTTP/1.1";
const HEAD_ENDS: &[u8] = b"\r\n\r\n";
const LINE_ENDS: &str = "\r\n";
const LENGTH: &str = "content-length";
const CHUNKS: &str = "transfer-encoding";
const CHUNKED: &str = "chunked";
const EXPECT: &str = "expect";
const CONTINUE_VALUE: &str = "100-continue";
const RETRY_AFTER: &str = "retry-after";

/// Interim 100 Continue response sent before streaming a `PUT /$value` body when the client asked for it and passed
/// head auth, budget, and policy checks (S-READ-08).
pub const CONTINUE_100: &[u8] = b"HTTP/1.1 100 Continue\r\n\r\n";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Framing {
    More,
    Whole(ApiRequest),
    Refused(ApiAnswer),
}

/// How a streamed upload request's body is framed on the wire (S-READ-08).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyFraming {
    Length(u64),
    Chunked,
}

/// A parsed HTTP head for a streamed `PUT /$value` upload whose body has not yet been read off the socket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamHead {
    pub request: ApiRequest,
    /// Offset in the connection's read buffer where body bytes begin (right after `\r\n\r\n`).
    pub body_at: usize,
    pub framing: BodyFraming,
    pub expects_continue: bool,
}

/// Result of framing an incoming HTTP request when streaming uploads are enabled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeadFraming {
    More,
    Whole(ApiRequest),
    Stream(StreamHead),
    Refused(ApiAnswer),
}

fn fits(limit: temper_ir::limits::Limit<Bytes>, length: usize) -> bool {
    limit.within(Bytes(u64::try_from(length).unwrap_or(u64::MAX))).is_ok()
}

fn fits_u64(limit: temper_ir::limits::Limit<Bytes>, length: u64) -> bool {
    limit.within(Bytes(length)).is_ok()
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
    length: Option<u64>,
    chunked: bool,
    expects_continue: bool,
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
    let mut chunked = false;
    let mut expects_continue = false;
    for line in lines {
        let (name, value) = line.split_once(':')?;
        let value = value.trim();
        if name.is_empty() || name.ends_with(' ') {
            return None;
        }
        if name.eq_ignore_ascii_case(CHUNKS) {
            if chunked || !value.eq_ignore_ascii_case(CHUNKED) {
                return None;
            }
            chunked = true;
        }
        if name.eq_ignore_ascii_case(LENGTH) {
            if !value.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            if length.replace(value.parse::<u64>().ok()?).is_some() {
                return None;
            }
        }
        if name.eq_ignore_ascii_case(EXPECT) && value.eq_ignore_ascii_case(CONTINUE_VALUE) {
            expects_continue = true;
        }
        headers.push((name.to_owned(), value.to_owned()));
    }
    if chunked && length.is_some() {
        return None;
    }
    Some(Head {
        method: method.to_owned(),
        path: path.to_owned(),
        headers,
        length,
        chunked,
        expects_continue,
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
    if head.chunked {
        return bad_request();
    }
    let body_len = head.length.unwrap_or(0);
    if !fits_u64(REQUEST_BODY, body_len) {
        return past(Status::BodyTooLong, "body_past_its_limit", REQUEST_BODY);
    }
    let Some(body_len) = usize::try_from(body_len).ok() else {
        return bad_request();
    };
    let Some(whole) = body_at.checked_add(body_len) else {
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

/// Frames an incoming HTTP request, streaming `PUT /$value` uploads from their head alone without buffering the body
/// into memory while keeping `REQUEST_BODY` strictly enforced on every non-upload request (S-READ-08, S-DOOR-06).
pub fn frame_head(held: &[u8]) -> HeadFraming {
    let ends = held.windows(HEAD_ENDS.len()).position(|window| window == HEAD_ENDS);
    let Some(body_at) = ends.and_then(|at| at.checked_add(HEAD_ENDS.len())) else {
        if fits(REQUEST_HEAD, held.len()) {
            return HeadFraming::More;
        }
        return HeadFraming::Refused(refused_past(
            Status::HeadTooLong,
            "head_past_its_limit",
            None,
            REQUEST_HEAD,
        ));
    };
    if !fits(REQUEST_HEAD, body_at) {
        return HeadFraming::Refused(refused_past(
            Status::HeadTooLong,
            "head_past_its_limit",
            None,
            REQUEST_HEAD,
        ));
    }
    let Some(head) = held.get(..body_at).and_then(read_head) else {
        return HeadFraming::Refused(refused(Status::Malformed, "malformed_request"));
    };
    if matches!(route_of(&head.method, &head.path), Some(Route::Upload { .. })) {
        let framing = if head.chunked {
            BodyFraming::Chunked
        } else {
            BodyFraming::Length(head.length.unwrap_or(0))
        };
        return HeadFraming::Stream(StreamHead {
            request: ApiRequest {
                method: head.method,
                path: head.path,
                headers: head.headers,
                body: Vec::new(),
            },
            body_at,
            framing,
            expects_continue: head.expects_continue,
        });
    }
    if head.chunked {
        return HeadFraming::Refused(refused(Status::Malformed, "malformed_request"));
    }
    let body_len = head.length.unwrap_or(0);
    if !fits_u64(REQUEST_BODY, body_len) {
        return HeadFraming::Refused(refused_past(
            Status::BodyTooLong,
            "body_past_its_limit",
            None,
            REQUEST_BODY,
        ));
    }
    let Some(body_len) = usize::try_from(body_len).ok() else {
        return HeadFraming::Refused(refused(Status::Malformed, "malformed_request"));
    };
    let Some(whole) = body_at.checked_add(body_len) else {
        return HeadFraming::Refused(refused(Status::Malformed, "malformed_request"));
    };
    let Some(body) = held.get(body_at..whole) else {
        return HeadFraming::More;
    };
    HeadFraming::Whole(ApiRequest {
        method: head.method,
        path: head.path,
        headers: head.headers,
        body: body.to_vec(),
    })
}

/// Outcome of feeding bytes to [`ChunkedDecoder`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChunkStep {
    More,
    Done,
    TooLarge,
    Malformed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChunkState {
    SizeLine,
    Data(u64),
    DataCr,
    DataLf,
    TrailerLine,
    Done,
}

/// Pure incremental RFC 9112 chunked transfer-encoding decoder for streamed `PUT /$value` uploads (S-READ-08).
#[derive(Clone, Debug)]
pub struct ChunkedDecoder {
    state: ChunkState,
    line: Vec<u8>,
    trailer_bytes: u64,
    decoded: u64,
}

impl Default for ChunkedDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl ChunkedDecoder {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: ChunkState::SizeLine,
            line: Vec::new(),
            trailer_bytes: 0,
            decoded: 0,
        }
    }

    /// Feeds raw wire bytes, emitting decoded body slices to `on_data` and enforcing `limit` before emitting.
    pub fn feed<E>(
        &mut self,
        mut input: &[u8],
        limit: Bytes,
        on_data: &mut impl FnMut(&[u8]) -> Result<(), E>,
    ) -> Result<ChunkStep, E> {
        while !input.is_empty() {
            match self.state {
                ChunkState::Done => return Ok(ChunkStep::Done),
                ChunkState::SizeLine | ChunkState::TrailerLine => {
                    let Some(lf) = input.iter().position(|byte| *byte == b'\n') else {
                        if !fits(REQUEST_HEAD, self.line.len().saturating_add(input.len())) {
                            return Ok(ChunkStep::Malformed);
                        }
                        self.line.extend_from_slice(input);
                        return Ok(ChunkStep::More);
                    };
                    let after = lf.saturating_add(1);
                    let part = input.get(..after).unwrap_or_default();
                    input = input.get(after..).unwrap_or_default();
                    if !fits(REQUEST_HEAD, self.line.len().saturating_add(part.len())) {
                        return Ok(ChunkStep::Malformed);
                    }
                    self.line.extend_from_slice(part);
                    let Some(line) = self.line.strip_suffix(b"\r\n") else {
                        return Ok(ChunkStep::Malformed);
                    };
                    if self.state == ChunkState::SizeLine {
                        let Some(size) = parse_chunk_size(line) else {
                            return Ok(ChunkStep::Malformed);
                        };
                        self.line.clear();
                        if size == 0 {
                            self.state = ChunkState::TrailerLine;
                        } else {
                            if self.decoded.saturating_add(size) > limit.0 {
                                return Ok(ChunkStep::TooLarge);
                            }
                            self.state = ChunkState::Data(size);
                        }
                    } else {
                        self.trailer_bytes = self
                            .trailer_bytes
                            .saturating_add(u64::try_from(self.line.len()).unwrap_or(u64::MAX));
                        if !fits_u64(REQUEST_HEAD, self.trailer_bytes) {
                            return Ok(ChunkStep::Malformed);
                        }
                        let empty = line.is_empty();
                        self.line.clear();
                        if empty {
                            self.state = ChunkState::Done;
                            return Ok(ChunkStep::Done);
                        }
                    }
                }
                ChunkState::Data(left) => {
                    let take = usize::try_from(left).unwrap_or(usize::MAX).min(input.len());
                    let slice = input.get(..take).unwrap_or_default();
                    let count = u64::try_from(take).unwrap_or(u64::MAX);
                    let next_decoded = self.decoded.saturating_add(count);
                    if next_decoded > limit.0 {
                        return Ok(ChunkStep::TooLarge);
                    }
                    on_data(slice)?;
                    self.decoded = next_decoded;
                    input = input.get(take..).unwrap_or_default();
                    let remaining = left.saturating_sub(count);
                    self.state = if remaining == 0 {
                        ChunkState::DataCr
                    } else {
                        ChunkState::Data(remaining)
                    };
                }
                ChunkState::DataCr => {
                    let Some((first, rest)) = input.split_first() else {
                        return Ok(ChunkStep::More);
                    };
                    if *first != b'\r' {
                        return Ok(ChunkStep::Malformed);
                    }
                    input = rest;
                    self.state = ChunkState::DataLf;
                }
                ChunkState::DataLf => {
                    let Some((first, rest)) = input.split_first() else {
                        return Ok(ChunkStep::More);
                    };
                    if *first != b'\n' {
                        return Ok(ChunkStep::Malformed);
                    }
                    input = rest;
                    self.state = ChunkState::SizeLine;
                }
            }
        }
        Ok(if self.state == ChunkState::Done {
            ChunkStep::Done
        } else {
            ChunkStep::More
        })
    }
}

fn parse_chunk_size(line: &[u8]) -> Option<u64> {
    let digits = line.split(|byte| *byte == b';').next()?;
    let text = core::str::from_utf8(digits).ok()?.trim_ascii_end();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(text, 16).ok()
}

pub fn framed(answer: &ApiAnswer) -> Vec<u8> {
    framed_for("", answer)
}

/// Frames an HTTP/1.1 response for `method`, preserving an explicit `content-length` header when present and omitting
/// the message body for `HEAD` replies per RFC 9110 section 9.3.2 (including probes and early refusals).
pub fn framed_for(method: &str, answer: &ApiAnswer) -> Vec<u8> {
    let mut out = format!("{VERSION} {} -{LINE_ENDS}connection: close{LINE_ENDS}", answer.status).into_bytes();
    let has_length = answer.headers.iter().any(|(name, _)| name.eq_ignore_ascii_case(LENGTH));
    for (name, value) in &answer.headers {
        out.extend_from_slice(format!("{name}: {value}{LINE_ENDS}").as_bytes());
    }
    if !has_length && answer.status != Status::NoContent.http_status() {
        out.extend_from_slice(format!("{LENGTH}: {}{LINE_ENDS}", answer.body.len()).as_bytes());
    }
    out.extend_from_slice(LINE_ENDS.as_bytes());
    if method != "HEAD" && answer.status != Status::NoContent.http_status() {
        out.extend_from_slice(&answer.body);
    }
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
