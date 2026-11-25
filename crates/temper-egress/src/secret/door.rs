//! The egress door's crossing: every call's hops, and the one place a key's value is filled in. No other code outbound
//! opens a secret.
//!
//! A call's path, each header's value and its body are pieces. Text is sent as it is and never read for anything that
//! could name a key, so nothing a record holds can summon one. A key's piece is filled in with its value in the
//! piece's encoding, and an encoded run is joined and then written in its own (S-DOOR-10). Every hop is checked before
//! anything leaves, the same with keys or without: one to any other scheme, host or port than the destination's own,
//! as a redirect may ask, is refused, so a key never leaves to another host. What comes back holds nothing of any key
//! filled in, in any common encoding, whatever the far side chose to send: each such form reads as its key's handle
//! (S-DOOR-02).

use temper_ir::kinds::door::{self, Endpoint};
use temper_ir::limits::{Count, DESTINATION_DEADLINE_CEILING, REDIRECTS_A_CALL_FOLLOWS, REPLY_THROUGH_THE_DOOR};
use temper_kernel::module_call::{Encoding, Leaf, Piece, SecretPiece};

use super::Secret;
use crate::client::{
    Addresses, Bounds, Client, ClientError, ConnectRefused, Method, ParseRefused, Reply, Request, Scheme, Target,
};
use crate::door::{EffectDescriptor, Outcome, RefusedFor, refused};

const HEX: &[u8] = b"0123456789abcdef";
const BASE64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const BASE64_URL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
/// What URL escaping leaves as it is, besides letters and digits.
const UNRESERVED: &[u8] = b"-._~";
/// What can stand before a key inside a larger text, as `user:` does in `user:password`, for what base64 reads: none,
/// one byte or two.
const LEADS: [&[u8]; 3] = [&[], &[0], &[0, 0]];
/// What a key written raw may not hold, since it would end a header or start another.
const NOT_RAW: [u8; 3] = [b'\r', b'\n', 0];

/// What each hop of a call may cost and reach. Each step gets the most a destination may declare: holding a
/// whole call to its own deadline is S-WORK-07's.
const APP_BOUNDS: Bounds = Bounds {
    reply: REPLY_THROUGH_THE_DOOR,
    step: DESTINATION_DEADLINE_CEILING,
    addresses: Addresses::PublicOnly,
};
/// The escapes a far side may read as a dot or a separator, decoded or decoded again.
const READ_AS_PATH: &[(&str, &str)] = &[
    ("%25", "%"),
    ("%2e", "."),
    ("%2E", "."),
    ("%2f", "/"),
    ("%2F", "/"),
    ("%5c", "/"),
    ("%5C", "/"),
];

/// Sends one call to the destination `endpoint` reaches, through `client`, hop by hop, each hop checked before anything
/// leaves, with each key its pieces name filled in from `keys`, which the door has checked its destination lists and
/// its node has handed. A key whose piece the call names but `keys` does not hold, or one written raw whose value holds
/// a carriage return, a line feed or a NUL, sends nothing.
pub async fn send_with_keys(
    (client, cluster_api_names): (&Client, &[String]),
    endpoint: &Endpoint,
    descriptor: &EffectDescriptor<'_>,
    keys: &[&Secret],
) -> Outcome {
    let Some(path) = filled(descriptor.path_and_query, keys) else {
        return refused(0, RefusedFor::Header);
    };
    let mut headers = Vec::new();
    for (name, value) in descriptor.headers {
        // Only the client writes a `Host`, from the target, in any case and whatever the descriptor's holds (S-DOOR-08).
        if name.eq_ignore_ascii_case("host") {
            continue;
        }
        let Some(value) = filled(value, keys) else {
            return refused(0, RefusedFor::Header);
        };
        headers.push(((*name).to_owned(), String::from_utf8_lossy(&value).into_owned()));
    }
    let Some(body) = filled(descriptor.body, keys) else {
        return refused(0, RefusedFor::Header);
    };
    let own = match first_target(endpoint, &String::from_utf8_lossy(&path)) {
        Ok(own) => own,
        Err(parse) => return refused(0, RefusedFor::NoParse(parse)),
    };
    let headers: Vec<(&str, &str)> = headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let filled_in: Vec<&Secret> = keys
        .iter()
        .copied()
        .filter(|key| names(descriptor).any(|handle| handle == key.handle()))
        .collect();
    let (mut method, mut body) = (descriptor.method, body.as_slice());
    let mut target = own.clone();
    let mut hop = 0_u32;
    loop {
        if let Err(cause) = check(cluster_api_names, &own, &endpoint.path_prefix, &target) {
            return refused(hop, cause);
        }
        let request = Request {
            method,
            target: &target,
            headers: &headers,
            body,
        };
        let reply = match client.send(&request, APP_BOUNDS).await {
            Ok(reply) => scrubbed(reply, &filled_in),
            Err(error) => return ended_by(hop, error),
        };
        let Some((redirect, location)) = location_to_follow(&reply) else {
            return Outcome::Answered(reply);
        };
        hop = hop.saturating_add(1);
        if REDIRECTS_A_CALL_FOLLOWS.within(Count(u64::from(hop))).is_err() {
            return refused(hop, RefusedFor::TooManyRedirects);
        }
        (method, body) = after_redirect(redirect, method, body);
        target = match next_target(&target, location) {
            Ok(next) => next,
            Err(parse) => return refused(hop, RefusedFor::NoParse(parse)),
        };
    }
}

/// The handle of each key a descriptor's pieces name.
fn names<'a>(descriptor: &'a EffectDescriptor<'_>) -> impl Iterator<Item = &'a temper_ir::values::Name> {
    let headers = descriptor.headers.iter().flat_map(|(_, value)| value.iter());
    descriptor
        .path_and_query
        .iter()
        .chain(headers)
        .chain(descriptor.body)
        .flat_map(Piece::handles)
}

/// These pieces as the bytes they are sent as: text as it is, each key's value in its piece's encoding, and each encoded
/// run joined and then written in its own. None when a key is not among `keys`, or one written raw can't be.
fn filled(pieces: &[Piece], keys: &[&Secret]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Text(text) => out.extend_from_slice(text.as_bytes()),
            Piece::Secret(secret) => out.extend(written_key(secret, keys)?),
            Piece::Encoded { encoding, pieces } => {
                let mut run = Vec::new();
                for leaf in pieces {
                    match leaf {
                        Leaf::Text(text) => run.extend_from_slice(text.as_bytes()),
                        Leaf::Secret(secret) => run.extend(written_key(secret, keys)?),
                    }
                }
                out.extend(encoded(*encoding, &run));
            }
        }
    }
    Some(out)
}

/// A key's value in its piece's encoding.
fn written_key(piece: &SecretPiece, keys: &[&Secret]) -> Option<Vec<u8>> {
    let value = keys.iter().find(|key| *key.handle() == piece.handle)?.open();
    if piece.encoding == Encoding::Raw && value.iter().any(|byte| NOT_RAW.contains(byte)) {
        return None;
    }
    Some(encoded(piece.encoding, value))
}

/// These bytes in this encoding.
fn encoded(encoding: Encoding, bytes: &[u8]) -> Vec<u8> {
    match encoding {
        Encoding::Raw => bytes.to_vec(),
        Encoding::JsonString => {
            let text = json_text(&String::from_utf8_lossy(bytes));
            let inside = text.get(1..text.len().saturating_sub(1)).unwrap_or_default();
            inside.as_bytes().to_vec()
        }
        Encoding::Url => url_escaped(bytes, false),
        Encoding::Base64 => {
            let mut written = base64(bytes, BASE64);
            while written.len().checked_rem(4).is_some_and(|left| left != 0) {
                written.push(b'=');
            }
            written
        }
        Encoding::Hex => hex(bytes),
    }
}

/// The door's policy check, the same on every hop, on the value the connection then uses: a hop to any other scheme,
/// host or port than the destination's own is refused, so a key filled in for it never leaves to another.
fn check(cluster_api_names: &[String], own: &Target, prefix: &str, target: &Target) -> Result<(), RefusedFor> {
    if cluster_api_names.iter().any(|name| name == target.host()) {
        return Err(RefusedFor::ClusterApi);
    }
    let same_place = target.scheme() == own.scheme() && target.host() == own.host() && target.port() == own.port();
    if !same_place {
        return Err(RefusedFor::LeavesDestination);
    }
    if !stays_under(target, prefix) {
        return Err(RefusedFor::LeavesPrefix);
    }
    Ok(())
}

fn ended_by(hop: u32, error: ClientError) -> Outcome {
    match error {
        ClientError::Header => refused(hop, RefusedFor::Header),
        ClientError::Connect(ConnectRefused::Private(address)) => refused(hop, RefusedFor::PrivateAddress(address)),
        ClientError::Connect(connect) => refused(hop, RefusedFor::Connect(connect)),
        ClientError::NotConnected(_) => Outcome::Failed(error),
        ClientError::Lost(_) | ClientError::Reply(_) => Outcome::Unknown(error),
    }
}

/// The destination's fixed scheme, host and port, with what was supplied joined under its prefix with one
/// slash between, normalised once, the whole through the one parse.
fn first_target(endpoint: &Endpoint, supplied: &str) -> Result<Target, ParseRefused> {
    let scheme = match endpoint.scheme {
        door::Scheme::Http => Scheme::Http,
        door::Scheme::Https => Scheme::Https,
    };
    let prefix = endpoint.path_prefix.as_str();
    let path = if supplied.is_empty() || supplied.starts_with('?') {
        format!("{prefix}{supplied}")
    } else {
        let (prefix, rest) = (prefix.trim_end_matches('/'), supplied.trim_start_matches('/'));
        format!("{prefix}/{rest}")
    };
    Target::parse(&written(scheme, &endpoint.host, endpoint.port, &normalised(&path)))
}

/// Where a `Location` points from here, through the one parse. Only text that names no place of its own is
/// read against this target. The rest names its own, and the door's check then reads what that is.
fn next_target(from: &Target, location: &str) -> Result<Target, ParseRefused> {
    let whole = if let Some(rest) = location.strip_prefix("//") {
        format!("{}://{rest}", scheme_word(from.scheme()))
    } else if names_a_scheme(location) {
        location.to_owned()
    } else {
        let path = against(from.path_and_query(), location);
        return Target::parse(&written(from.scheme(), from.host(), from.port(), &normalised(&path)));
    };
    let place = Target::parse(&whole)?;
    let path = normalised(place.path_and_query());
    Target::parse(&written(place.scheme(), place.host(), place.port(), &path))
}

/// Does this say a scheme, before any path or query can start? What reads that way goes to the parse whole,
/// so a form it refuses is not read as a path.
fn names_a_scheme(location: &str) -> bool {
    let first = location.split(['/', '?']).next().unwrap_or_default();
    first.contains(':')
}

/// A path that names no place of its own, read against the path of the target it came from.
fn against(from: &str, location: &str) -> String {
    let (path, _) = in_two(from);
    if location.starts_with('/') {
        return location.to_owned();
    }
    if location.starts_with('?') {
        return format!("{path}{location}");
    }
    let directory = path.trim_end_matches(|letter| letter != '/');
    format!("{directory}{location}")
}

fn written(scheme: Scheme, host: &str, port: u16, path_and_query: &str) -> String {
    let scheme = scheme_word(scheme);
    if host.contains(':') {
        format!("{scheme}://[{host}]:{port}{path_and_query}")
    } else {
        format!("{scheme}://{host}:{port}{path_and_query}")
    }
}

fn scheme_word(scheme: Scheme) -> &'static str {
    match scheme {
        Scheme::Http => "http",
        Scheme::Https => "https",
    }
}

/// The path, and the query with its mark if there is one.
fn in_two(path_and_query: &str) -> (&str, &str) {
    let end = path_and_query.find('?').unwrap_or(path_and_query.len());
    path_and_query.split_at_checked(end).unwrap_or((path_and_query, ""))
}

/// The one normalising: the path with its dot segments gone. The query stays as it was written.
fn normalised(path_and_query: &str) -> String {
    let (path, query) = in_two(path_and_query);
    format!("{}{query}", without_dots(path))
}

/// Removes `.` and `..`, however a dot is written, as a far side would. Going up from the root stays there,
/// so what that leaves is what the prefix check reads.
fn without_dots(path: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut segments = path.strip_prefix('/').unwrap_or(path).split('/').peekable();
    while let Some(segment) = segments.next() {
        let plain = segment.replace("%2e", ".").replace("%2E", ".");
        if plain == ".." {
            kept.pop();
        }
        if plain == "." || plain == ".." {
            if segments.peek().is_none() {
                kept.push("");
            }
        } else {
            kept.push(segment);
        }
    }
    format!("/{}", kept.join("/"))
}

/// Is this target's path under the prefix, whole segments of it, however its far side reads an escape? A
/// prefix of `/v1` holds `/v1/x` and not `/v10/x`, and `/v1/..%2fadmin` is read as `/admin` by some.
fn stays_under(target: &Target, prefix: &str) -> bool {
    let prefix = prefix.trim_end_matches('/');
    let holds = |path: &str| {
        path.strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    let (path, _) = in_two(target.path_and_query());
    holds(path) && holds(&without_dots(&as_far_as_it_decodes(path)))
}

fn as_far_as_it_decodes(path: &str) -> String {
    let mut read = path.to_owned();
    loop {
        let once = READ_AS_PATH
            .iter()
            .fold(read.clone(), |text, (from, to)| text.replace(from, to));
        if once == read {
            return read;
        }
        read = once;
    }
}

/// What a redirect's status asks of the next hop.
#[derive(Clone, Copy)]
enum Redirect {
    /// 301 and 302, which read as a 303 after a POST.
    Moved,
    /// 303: the answer is elsewhere.
    SeeOther,
    /// 307 and 308: the same again, there.
    SameAgain,
}

/// A redirect and its `Location`, if this reply is one to follow.
fn location_to_follow(reply: &Reply) -> Option<(Redirect, &str)> {
    let redirect = match reply.status {
        301 | 302 => Redirect::Moved,
        303 => Redirect::SeeOther,
        307 | 308 => Redirect::SameAgain,
        _ => return None,
    };
    let location = reply.headers.iter().find(|(name, _)| name == "location")?;
    Some((redirect, location.1.as_str()))
}

/// What the next hop asks. A 303 asks for the answer elsewhere, and a 301 or a 302 reads that way after a POST,
/// so those go on as a GET with no body.
fn after_redirect(redirect: Redirect, method: Method, body: &[u8]) -> (Method, &[u8]) {
    let becomes_get = match redirect {
        Redirect::SeeOther => method != Method::Head,
        Redirect::Moved => method == Method::Post,
        Redirect::SameAgain => false,
    };
    if becomes_get {
        (Method::Get, &[])
    } else {
        (method, body)
    }
}

fn json_text(text: &str) -> String {
    let mut out = String::from("\"");
    for letter in text.chars() {
        match letter {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            control if control.is_control() => out.push_str(&format!("\\u{:04x}", u32::from(control))),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// These bytes with whatever a URL may not hold escaped, or with every byte escaped, in lower case.
fn url_escaped(bytes: &[u8], every_byte: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for byte in bytes {
        if !every_byte && (byte.is_ascii_alphanumeric() || UNRESERVED.contains(byte)) {
            out.push(*byte);
        } else {
            out.push(b'%');
            out.extend(hex(core::slice::from_ref(byte)));
        }
    }
    out
}

fn hex(bytes: &[u8]) -> Vec<u8> {
    let digit = |at: u8| HEX.get(usize::from(at)).copied().unwrap_or(b'0');
    bytes
        .iter()
        .flat_map(|byte| [digit(byte >> 4), digit(byte & 0x0f)])
        .collect()
}

/// These bytes in base64 under these letters, with nothing for what a shorter tail would need.
fn base64(bytes: &[u8], letters: &[u8]) -> Vec<u8> {
    // A set of one letter or none carries no bits, and no text can be written in it.
    let Some(bits_a_letter) = letters.len().checked_ilog2().filter(|bits| *bits > 0) else {
        return Vec::new();
    };
    let letter = |bits: u32| {
        let at = usize::try_from(bits).unwrap_or(0) & letters.len().saturating_sub(1);
        letters.get(at).copied().unwrap_or_default()
    };
    let mut out = Vec::new();
    let (mut held, mut count) = (0_u32, 0_u32);
    for byte in bytes {
        held = (held << u8::BITS) | u32::from(*byte);
        count = count.saturating_add(u8::BITS);
        while count >= bits_a_letter {
            count = count.saturating_sub(bits_a_letter);
            out.push(letter(held.checked_shr(count).unwrap_or(0)));
        }
        held &= 1_u32.checked_shl(count).map_or(0, |bit| bit.saturating_sub(1));
    }
    if count > 0 {
        let last = held.checked_shl(bits_a_letter.saturating_sub(count)).unwrap_or(0);
        out.push(letter(last));
    }
    out
}

/// One way a key can be written, and whether its letters' case says anything: a hex digit's doesn't.
struct Form {
    bytes: Vec<u8>,
    any_case: bool,
}

impl Form {
    fn starts(&self, text: &[u8]) -> bool {
        match text.get(..self.bytes.len()) {
            Some(start) if self.any_case => start.eq_ignore_ascii_case(&self.bytes),
            Some(start) => start == self.bytes,
            None => false,
        }
    }
}

/// Each way a far side could write this key back: plain, hex, URL escaping, and base64 at any alignment in a larger
/// text, without the letters at its two ends that the text around it also decides. Longest first, so no shorter form
/// breaks up a longer one.
fn forms_of(plain: &[u8]) -> Vec<Form> {
    let form = |bytes, any_case| Form { bytes, any_case };
    let mut forms = vec![
        form(plain.to_vec(), false),
        form(hex(plain), true),
        form(url_escaped(plain, false), true),
        form(url_escaped(plain, true), true),
    ];
    for lead in LEADS {
        let aligned = [lead, plain].concat();
        for letters in [BASE64, BASE64_URL] {
            let written = base64(&aligned, letters);
            // The last two letters can hold what comes after it, and each byte before it reads into one more.
            let end = written.len().saturating_sub(1).saturating_sub(1);
            let inner = written.get(lead.len().saturating_add(1)..end).unwrap_or_default();
            forms.push(form(inner.to_vec(), false));
        }
    }
    forms.retain(|form| !form.bytes.is_empty());
    forms.sort_by_key(|form| core::cmp::Reverse(form.bytes.len()));
    forms
}

/// This text with each of these forms read as the handle.
fn without(text: &[u8], forms: &[Form], handle: &[u8]) -> Vec<u8> {
    let mut left = text.to_vec();
    for form in forms {
        let mut out = Vec::new();
        let mut rest = left.as_slice();
        while let Some((first, after)) = rest.split_first() {
            if form.starts(rest) {
                out.extend_from_slice(handle);
                rest = rest.get(form.bytes.len()..).unwrap_or_default();
            } else {
                out.push(*first);
                rest = after;
            }
        }
        left = out;
    }
    left
}

/// A reply with nothing of these keys in it: every form of every key, longest first across them all, so a key whose
/// value holds another's is read as its own handle whole and not broken up by the shorter one first.
fn scrubbed(reply: Reply, keys: &[&Secret]) -> Reply {
    let mut forms: Vec<(Form, &[u8])> = keys
        .iter()
        .flat_map(|key| {
            forms_of(key.open())
                .into_iter()
                .map(|form| (form, key.handle().as_str().as_bytes()))
        })
        .collect();
    forms.sort_by_key(|(form, _)| core::cmp::Reverse(form.bytes.len()));
    let without_all = |text: &[u8]| {
        forms.iter().fold(text.to_vec(), |left, (form, handle)| {
            without(&left, core::slice::from_ref(form), handle)
        })
    };
    let clean = |text: &str| String::from_utf8_lossy(&without_all(text.as_bytes())).into_owned();
    Reply {
        status: reply.status,
        headers: reply
            .headers
            .iter()
            .map(|(name, value)| (clean(name), clean(value)))
            .collect(),
        body: without_all(&reply.body),
    }
}
