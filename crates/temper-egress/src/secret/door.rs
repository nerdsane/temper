//! The egress door's crossing: every call's hops, and the one place a key's value is handed to anything. No other code
//! outbound opens a secret.
//!
//! A call to a destination that names a signing module is signed here at send time: the module is handed the request
//! its call made, its destination's plain parameters, the values of its destination's keys, the time and fresh random
//! bytes, and what it answers is the request that goes (S-DOOR-10). However it fails, the call ends with the one cause
//! `signing`, which says nothing of why. Every hop is checked before anything leaves, signed or not: one to any other
//! scheme, host or port than the destination's own, as a redirect may ask, is refused, so a signed request never leaves
//! to another host. What comes back holds nothing of any key the module was handed, in any common encoding, whatever the
//! far side chose to send: each such form reads as its key's handle (S-DOOR-02).

use temper_ir::kinds::door::{self, Endpoint};
use temper_ir::limits::{Count, DESTINATION_DEADLINE_CEILING, REDIRECTS_A_CALL_FOLLOWS, REPLY_THROUGH_THE_DOOR};
use temper_ir::sorted::SortedMap;
use temper_ir::values::{Int, Name, Text, Time, Value};
use temper_wasm::Signer;

use super::Secret;
use crate::client::{
    Addresses, Bounds, Client, ClientError, ConnectRefused, Method, ParseRefused, Reply, Request, Scheme, Target,
    may_carry,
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

/// What signs one call, as the door checked it may: the destination's own signing module, its plain parameters, the
/// values of its keys, and the time and random bytes of the send.
pub struct Signing<'a> {
    pub signer: &'a Signer,
    pub params: &'a SortedMap<Name, Text>,
    pub keys: &'a [&'a Secret],
    /// Milliseconds since the Unix epoch.
    pub now: i128,
    pub random: &'a [u8],
}

/// A request as it goes: as its call made it, or as its signing module made it of that.
struct Made {
    method: Method,
    path_and_query: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

/// Sends one call to the destination `endpoint` reaches, through `client`, hop by hop, each hop checked before anything
/// leaves: as its call made it, or signed first when `signing` says so. A signing module that makes nothing the door can
/// send sends nothing.
pub async fn send(
    (client, cluster_api_names): (&Client, &[String]),
    endpoint: &Endpoint,
    descriptor: &EffectDescriptor<'_>,
    signing: Option<&Signing<'_>>,
) -> Outcome {
    let as_made = Made {
        method: descriptor.method,
        path_and_query: descriptor.path_and_query.to_owned(),
        headers: descriptor
            .headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        body: descriptor.body.to_vec(),
    };
    let (made, handed) = match signing {
        None => (as_made, &[][..]),
        Some(signing) => {
            // What the call got wrong itself keeps its own cause; what its signing module made that can't go ends as
            // `signing` alone, which says nothing of the keys it was handed (S-DOOR-10).
            if let Err(cause) = sendable(cluster_api_names, endpoint, &as_made) {
                return refused(0, cause);
            }
            match signed(&as_made, signing).filter(|made| sendable(cluster_api_names, endpoint, made).is_ok()) {
                Some(made) => (made, signing.keys),
                None => return refused(0, RefusedFor::Signing),
            }
        }
    };
    let own = match first_target(endpoint, &made.path_and_query) {
        Ok(own) => own,
        Err(parse) => return refused(0, RefusedFor::NoParse(parse)),
    };
    // Only the client writes a `Host`, from the target, in any case and whatever the request holds (S-DOOR-08).
    let headers: Vec<(&str, &str)> = made
        .headers
        .iter()
        .filter(|(name, _)| !name.eq_ignore_ascii_case("host"))
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let (mut method, mut body) = (made.method, made.body.as_slice());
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
            Ok(reply) => scrubbed(reply, handed),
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

/// The request this call's signing module makes of it, or none if it makes none the door can read.
fn signed(made: &Made, signing: &Signing<'_>) -> Option<Made> {
    let mut params = SortedMap::default();
    for (name, value) in signing.params.iter() {
        params.insert(Value::Text(name.as_str().into()), Value::Text(value.clone()));
    }
    let mut secrets = SortedMap::default();
    for key in signing.keys {
        secrets.insert(
            Value::Text(key.handle().as_str().into()),
            Value::Bytes(key.open().to_vec()),
        );
    }
    let input = record(vec![
        ("request", request_value(made)?),
        ("params", Value::Map(params)),
        ("secrets", Value::Map(secrets)),
        ("now", Value::Time(Time(Int::from_i128(signing.now)))),
        ("random", Value::Bytes(signing.random.to_vec())),
    ])?;
    let answer = signing.signer.sign(&input)?;
    made_of(&answer)
}

/// A request as a signing module reads it (`temper_ir::kinds::module::http_request`).
fn request_value(made: &Made) -> Option<Value> {
    let mut headers = Vec::new();
    for (name, value) in &made.headers {
        headers.push(record(vec![
            ("name", Value::Text(name.as_str().into())),
            ("value", Value::Text(value.as_str().into())),
        ])?);
    }
    record(vec![
        ("method", Value::Text(made.method.word().into())),
        ("path", Value::Text(made.path_and_query.as_str().into())),
        ("headers", Value::List(headers)),
        ("body", Value::Bytes(made.body.clone())),
    ])
}

/// A record of these fields.
fn record(fields: Vec<(&str, Value)>) -> Option<Value> {
    let mut made = SortedMap::default();
    for (name, value) in fields {
        made.insert(Name::parse(name).ok()?, value);
    }
    Some(Value::Record(made))
}

/// A request a signing module answered, if it is one the door can send: a method the door knows, a path, headers of
/// text and a body.
fn made_of(answer: &Value) -> Option<Made> {
    let Value::Record(fields) = answer else {
        return None;
    };
    let field = |name: &str| fields.get(&Name::parse(name).ok()?);
    let text = |value: Option<&Value>| match value {
        Some(Value::Text(text)) => Some(text.as_str().to_owned()),
        Some(_) | None => None,
    };
    let word = text(field("method"))?;
    let method = Method::ALL.into_iter().find(|method| method.word() == word)?;
    let Some(Value::List(listed)) = field("headers") else {
        return None;
    };
    let mut headers = Vec::new();
    for header in listed {
        let Value::Record(header) = header else {
            return None;
        };
        let part = |name: &str| text(header.get(&Name::parse(name).ok()?));
        headers.push((part("name")?, part("value")?));
    }
    let Some(Value::Bytes(body)) = field("body") else {
        return None;
    };
    Some(Made {
        method,
        path_and_query: text(field("path"))?,
        headers,
        body: body.clone(),
    })
}

/// The door's policy check, the same on every hop, on the value the connection then uses: a hop to any other scheme,
/// host or port than the destination's own is refused, so a key filled in for it never leaves to another.
/// What the door refuses of a request before anything of it leaves: its target, what every hop is checked for, and its
/// headers, but a `Host`, which only the client writes.
fn sendable(cluster_api_names: &[String], endpoint: &Endpoint, made: &Made) -> Result<(), RefusedFor> {
    let own = first_target(endpoint, &made.path_and_query).map_err(RefusedFor::NoParse)?;
    check(cluster_api_names, &own, &endpoint.path_prefix, &own)?;
    let carried = made
        .headers
        .iter()
        .filter(|(name, _)| !name.eq_ignore_ascii_case("host"))
        .all(|(name, value)| may_carry(name, value));
    if carried { Ok(()) } else { Err(RefusedFor::Header) }
}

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

/// This text in pieces, each start of this form in it read as the handle.
fn without<'a>(text: &[u8], form: &Form, handle: &'a [u8]) -> Vec<Piece<'a>> {
    let mut pieces = Vec::new();
    let mut run = Vec::new();
    let mut rest = text;
    while let Some((first, after)) = rest.split_first() {
        if form.starts(rest) {
            pieces.push(Piece::Left(core::mem::take(&mut run)));
            pieces.push(Piece::Read(handle));
            rest = rest.get(form.bytes.len()..).unwrap_or_default();
        } else {
            run.push(*first);
            rest = after;
        }
    }
    pieces.push(Piece::Left(run));
    pieces
}

/// A reply's text as the scrub reads it: what is left of what came back, or a handle a form of a key was read as, which
/// no later form reads again, so a handle that holds a short key's bytes never grows the text pass by pass.
enum Piece<'a> {
    Left(Vec<u8>),
    Read(&'a [u8]),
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
    let without_all = |text: &[u8]| -> Vec<u8> {
        let read = forms
            .iter()
            .fold(vec![Piece::Left(text.to_vec())], |pieces, (form, handle)| {
                pieces
                    .into_iter()
                    .flat_map(|piece| match piece {
                        Piece::Left(left) => without(&left, form, handle),
                        Piece::Read(handle) => vec![Piece::Read(handle)],
                    })
                    .collect()
            });
        read.into_iter()
            .flat_map(|piece| match piece {
                Piece::Left(left) => left,
                Piece::Read(handle) => handle.to_vec(),
            })
            .collect()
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
