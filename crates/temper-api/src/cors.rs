//! Browser origin parsing and CORS headers for declared `PUT /$value` upload routes (S-DOOR-06, S-READ-08).
//!
//! Origins are parsed strictly as `<scheme>://<host>[:<port>]` (`http` or `https`, no wildcard, no `null`, no userinfo,
//! path, query, or fragment). `Access-Control-Allow-Credentials` is never emitted.

use temper_ir::limits::UPLOAD_PREFLIGHT_CACHE;

use crate::refusal::{Status, refused};
use crate::{ApiAnswer, ApiRequest};

const ORIGIN_HEADER: &str = "origin";
const REQUEST_METHOD_HEADER: &str = "access-control-request-method";

const ALLOW_ORIGIN: &str = "access-control-allow-origin";
const ALLOW_METHODS: &str = "access-control-allow-methods";
const ALLOW_HEADERS: &str = "access-control-allow-headers";
const EXPOSE_HEADERS: &str = "access-control-expose-headers";
const PREFLIGHT_CACHE_HEADER: &str = "access-control-max-age";
const VARY: &str = "vary";

/// Exact headers a browser upload (`PUT /$value`) may send (S-DOOR-06 + S-READ-08 upload headers).
pub const UPLOAD_ALLOW_HEADERS: &str = "Authorization, Content-Type, X-Tenant-Id, Idempotency-Key, traceparent, tracestate, X-Temper-Action, X-Temper-Input, If-Match";
/// Exact headers exposed back to browser callers (S-DOOR-06).
pub const UPLOAD_EXPOSE_HEADERS: &str = "Idempotency-Key";
const UPLOAD_ALLOW_METHODS: &str = "PUT";

/// A single validated browser origin (`<scheme>://<host>[:<port>]`), canonicalized with lowercase scheme and host
/// (S-DOOR-06). Rejects wildcards, `"null"`, userinfo, paths, queries, fragments, and non-HTTP(S) schemes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BrowserOrigin(String);

impl BrowserOrigin {
    /// Parses `raw` as a strict `<scheme>://<host>[:<port>]` origin, returning `None` on any wildcard, `null`, path,
    /// query, fragment, userinfo, control/whitespace char, or invalid port.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        if raw.is_empty()
            || raw.eq_ignore_ascii_case("null")
            || raw.bytes().any(|b| b.is_ascii_whitespace() || b.is_ascii_control())
        {
            return None;
        }
        let (scheme_raw, rest) = raw.split_once("://")?;
        let scheme = if scheme_raw.eq_ignore_ascii_case("https") {
            "https"
        } else if scheme_raw.eq_ignore_ascii_case("http") {
            "http"
        } else {
            return None;
        };
        // Reject userinfo, path, query, fragment, or wildcards anywhere in authority.
        if rest.is_empty()
            || rest
                .bytes()
                .any(|b| matches!(b, b'/' | b'?' | b'#' | b'@' | b'*' | b'\\'))
        {
            return None;
        }
        let (host_raw, port_raw) = if let Some(after_open) = rest.strip_prefix('[') {
            let (v6, after_close) = after_open.split_once(']')?;
            if v6.is_empty() || !v6.bytes().all(|b| b.is_ascii_hexdigit() || matches!(b, b':' | b'.')) {
                return None;
            }
            let port = if after_close.is_empty() {
                None
            } else {
                Some(after_close.strip_prefix(':')?)
            };
            (format!("[{}]", v6.to_ascii_lowercase()), port)
        } else {
            let (host, port) = match rest.split_once(':') {
                Some((h, p)) => (h, Some(p)),
                None => (rest, None),
            };
            if !valid_host(host) {
                return None;
            }
            (host.to_ascii_lowercase(), port)
        };
        let canonical = if let Some(port_text) = port_raw {
            if port_text.is_empty() || port_text.starts_with('0') || !port_text.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let port: u16 = port_text.parse().ok()?;
            if port == 0 {
                return None;
            }
            format!("{scheme}://{host_raw}:{port}")
        } else {
            format!("{scheme}://{host_raw}")
        };
        Some(Self(canonical))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn valid_host(host: &str) -> bool {
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') || host.contains("..") {
        return false;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

/// Parses the single `Origin` header on `request`, if present and valid. Multiple `Origin` headers fail closed.
#[must_use]
pub fn origin_of(request: &ApiRequest) -> Option<BrowserOrigin> {
    let mut found = None;
    for (name, value) in &request.headers {
        if name.eq_ignore_ascii_case(ORIGIN_HEADER) {
            if found.is_some() {
                return None;
            }
            found = Some(value.trim());
        }
    }
    BrowserOrigin::parse(found?)
}

/// Validates `Access-Control-Request-Method` on an upload preflight: absent or `PUT` (case-insensitive) passes.
#[must_use]
pub fn preflight_method_allowed(request: &ApiRequest) -> bool {
    let mut found = None;
    for (name, value) in &request.headers {
        if name.eq_ignore_ascii_case(REQUEST_METHOD_HEADER) {
            if found.is_some() {
                return false;
            }
            found = Some(value.trim());
        }
    }
    found.is_none_or(|method| method.eq_ignore_ascii_case(UPLOAD_ALLOW_METHODS))
}

/// Builds a `204 No Content` CORS preflight reply for an allowed origin on a declared upload route (S-DOOR-06).
#[must_use]
pub fn preflight_allowed(origin: &BrowserOrigin) -> ApiAnswer {
    ApiAnswer {
        status: Status::NoContent.http_status(),
        headers: vec![
            (ALLOW_ORIGIN.to_owned(), origin.as_str().to_owned()),
            (VARY.to_owned(), "Origin".to_owned()),
            (ALLOW_METHODS.to_owned(), UPLOAD_ALLOW_METHODS.to_owned()),
            (ALLOW_HEADERS.to_owned(), UPLOAD_ALLOW_HEADERS.to_owned()),
            (EXPOSE_HEADERS.to_owned(), UPLOAD_EXPOSE_HEADERS.to_owned()),
            (
                PREFLIGHT_CACHE_HEADER.to_owned(),
                UPLOAD_PREFLIGHT_CACHE
                    .value()
                    .0
                    .checked_div(1_000)
                    .unwrap_or(0)
                    .to_string(),
            ),
        ],
        body: Vec::new(),
    }
}

/// Refusal for a disallowed upload preflight origin (emits NO `Access-Control-Allow-Origin` header).
#[must_use]
pub fn preflight_refused() -> ApiAnswer {
    refused(Status::NotAllowed, "origin_not_allowed")
}

/// Attaches `Access-Control-Allow-Origin`, `Vary: Origin`, and `Access-Control-Expose-Headers: Idempotency-Key` to an
/// upload (`PUT /$value`) response for an allowed browser origin (S-DOOR-06). Never sets credentials mode.
pub fn attach_upload_cors(origin: &BrowserOrigin, answer: &mut ApiAnswer) {
    if !answer
        .headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case(ALLOW_ORIGIN))
    {
        answer
            .headers
            .push((ALLOW_ORIGIN.to_owned(), origin.as_str().to_owned()));
    }
    if !answer.headers.iter().any(|(name, _)| name.eq_ignore_ascii_case(VARY)) {
        answer.headers.push((VARY.to_owned(), "Origin".to_owned()));
    }
    if !answer
        .headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case(EXPOSE_HEADERS))
    {
        answer
            .headers
            .push((EXPOSE_HEADERS.to_owned(), UPLOAD_EXPOSE_HEADERS.to_owned()));
    }
}
