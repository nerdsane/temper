//! What a request presents, read and checked (S-AUTH-02): a compact ES256 JWS, by RustCrypto's `p256`, of which
//! this takes only the verifying half. Its header names the key by `kid`, and its claims are `iss`, `aud`, `sub`
//! and `exp`, in seconds, with `client_id`, `agent_kind` and `only_roles` optional. Any other claim counts for nothing.
//!
//! Reading comes first, since `iss` and `aud` say which keys to check it against, and until a key has passed it
//! nothing here says more than what the text claims.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;

use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use p256::{FieldBytes, Sec1Point};
use temper_ir::errors::InputError;
use temper_ir::limits::{Bytes, Count, ISSUER_KEYS, PRESENTED_BYTES};
use temper_ir::values::{Name, Value};

use crate::keys::bytes_of_hex;
use crate::platform::part_in;

const SCHEME: &str = "bearer";
const ALGORITHM: &str = "ES256";
const CURVE: &str = "P-256";
/// What an issuer's URL starts with, on this wire.
const ISSUER_SCHEME: &str = "https://";
/// base64url's letters, each at the value it writes.
const BASE64URL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// The parts of one key, as a binding holds it.
mod part {
    pub const KID: &str = "kid";
    pub const CRV: &str = "crv";
    pub const X: &str = "x";
    pub const Y: &str = "y";
}

/// What a JOSE header and its claims call each thing.
mod word {
    pub const ALG: &str = "alg";
    pub const KID: &str = "kid";
    pub const ISS: &str = "iss";
    pub const AUD: &str = "aud";
    pub const SUB: &str = "sub";
    pub const EXP: &str = "exp";
    pub const CLIENT_ID: &str = "client_id";
    pub const AGENT_KIND: &str = "agent_kind";
    pub const ONLY_ROLES: &str = "only_roles";
}

/// What a request presented, as its text says. Nothing here is true until [`Presented::passes_under`] says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Presented {
    /// What the signature is over: the header and the claims, each as it came.
    signed: Vec<u8>,
    signature: Vec<u8>,
    algorithm: Option<String>,
    kid: Option<String>,
    expires_at_s: u64,
    pub issuer: String,
    pub audience: String,
    /// Who it says it is for, in bytes, since all that is ever done with it is digest it and seal it.
    pub subject: Vec<u8>,
    pub client_id: Option<String>,
    pub agent_kind: Option<String>,
    /// The roles it claims (S-AUTH-08), the empty list among them: it counts only on a binding that requires a cap, and
    /// the authenticator refuses it anywhere else.
    pub only_roles: Option<Vec<Name>>,
}

impl Presented {
    /// Whether this was signed, by the one algorithm a binding takes, by the key in this set its header names.
    pub(crate) fn passes_under(&self, keys: &Value) -> bool {
        let Value::List(keys) = keys else {
            return false;
        };
        let (Some(algorithm), Some(kid)) = (&self.algorithm, &self.kid) else {
            return false;
        };
        let Some(key) = keys.iter().find(|key| kid_of(key) == Some(kid.as_str())) else {
            return false;
        };
        let (true, Some(key), Ok(signature)) = (
            same_text(algorithm, ALGORITHM),
            verifying_key_in(key),
            Signature::from_slice(&self.signature),
        ) else {
            return false;
        };
        key.verify(&self.signed, &signature).is_ok()
    }

    /// Whether its time is up at this time.
    pub(crate) fn is_past_at(&self, now_ms: u64) -> bool {
        Duration::from_millis(now_ms).as_secs() >= self.expires_at_s
    }
}

/// Text compared by its letters, under a word the caller names.
fn same_text(text: &str, wanted: &str) -> bool {
    text == wanted
}

/// What follows this word of the wire, if it starts with it.
fn after_text<'a>(text: &'a str, wanted: &str) -> Option<&'a str> {
    text.strip_prefix(wanted)
}

/// What this `Authorization` header's value presents, if it is the form one takes at all.
pub(crate) fn presented_in(authorization: &str) -> Option<Presented> {
    let length = u64::try_from(authorization.len()).unwrap_or(u64::MAX);
    PRESENTED_BYTES.within(Bytes(length)).ok()?;
    let (scheme, value) = authorization.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case(SCHEME) {
        return None;
    }
    let piece_ends = b'.';
    let mut pieces = value.trim().as_bytes().split(|byte| *byte == piece_ends);
    let (header, claims, signature) = (pieces.next()?, pieces.next()?, pieces.next()?);
    if pieces.next().is_some() {
        return None;
    }
    let mut signed = header.to_vec();
    signed.push(piece_ends);
    signed.extend_from_slice(claims);
    let signature = bytes_of_base64url(signature)?;
    let mut header = object_of(&bytes_of_base64url(header)?)?;
    let mut claims = object_of(&bytes_of_base64url(claims)?)?;
    let Some(Json::Number(expires_at_s)) = claims.remove(word::EXP) else {
        return None;
    };
    Some(Presented {
        signed,
        signature,
        algorithm: text_in(&mut header, word::ALG),
        kid: text_in(&mut header, word::KID),
        expires_at_s,
        issuer: text_in(&mut claims, word::ISS).filter(|text| !text.trim().is_empty())?,
        audience: text_in(&mut claims, word::AUD).filter(|text| !text.trim().is_empty())?,
        subject: text_in(&mut claims, word::SUB)
            .filter(|text| !text.trim().is_empty())?
            .into_bytes(),
        client_id: text_or_absent(&mut claims, word::CLIENT_ID)?,
        agent_kind: text_in(&mut claims, word::AGENT_KIND),
        only_roles: only_roles_in(&mut claims)?,
    })
}

/// The `only_roles` claim, or that it isn't there. One there that is not a list of names makes no presentation: a cap
/// read as no cap would give a caller every role of its person (S-AUTH-08 fails closed).
fn only_roles_in(object: &mut BTreeMap<String, Json>) -> Option<Option<Vec<Name>>> {
    match object.remove(word::ONLY_ROLES) {
        None => Some(None),
        Some(Json::Texts(texts)) => {
            let names = texts.iter().map(|text| Name::parse(text).ok());
            names.collect::<Option<Vec<Name>>>().map(Some)
        }
        Some(Json::Text(_) | Json::Number(_) | Json::Other) => None,
    }
}

fn text_in(object: &mut BTreeMap<String, Json>, wanted: &str) -> Option<String> {
    match object.remove(wanted)? {
        Json::Text(text) => Some(text),
        Json::Number(_) | Json::Texts(_) | Json::Other => None,
    }
}

/// A claim that is text, or that isn't there at all. One there that is no text makes no presentation: a program's id
/// written as a number, null or a list is still a program's, and reading it as no id would make it the person its
/// subject names (S-AUTH-02: no person is the default).
fn text_or_absent(object: &mut BTreeMap<String, Json>, wanted: &str) -> Option<Option<String>> {
    match object.remove(wanted) {
        None => Some(None),
        Some(Json::Text(text)) => Some(Some(text)),
        Some(Json::Number(_) | Json::Texts(_) | Json::Other) => None,
    }
}

/// A key's id, if it holds one.
fn kid_of(key: &Value) -> Option<&str> {
    let Value::Record(parts) = key else {
        return None;
    };
    let Value::Text(kid) = part_in(parts, part::KID)? else {
        return None;
    };
    (!kid.trim().is_empty()).then_some(kid.as_str())
}

/// The key a binding's record holds, if it is on the one curve a binding takes.
fn verifying_key_in(key: &Value) -> Option<VerifyingKey> {
    let Value::Record(parts) = key else {
        return None;
    };
    let text_of = |wanted| match part_in(parts, wanted) {
        Some(Value::Text(text)) => Some(text.as_str()),
        _ => None,
    };
    if !same_text(text_of(part::CRV)?, CURVE) {
        return None;
    }
    let x = FieldBytes::try_from(bytes_of_hex(text_of(part::X)?)?.as_slice()).ok()?;
    let y = FieldBytes::try_from(bytes_of_hex(text_of(part::Y)?)?.as_slice()).ok()?;
    VerifyingKey::from_sec1_point(&Sec1Point::from_affine_coordinates(&x, &y, false)).ok()
}

/// Whether this value is a set of keys a binding may hold: at least one and no more than its bound, no key id
/// twice, and each key on its curve (S-AUTH-02).
pub fn is_a_key_set(value: &Value) -> bool {
    let Value::List(keys) = value else {
        return false;
    };
    let count = u64::try_from(keys.len()).unwrap_or(u64::MAX);
    if keys.is_empty() || ISSUER_KEYS.within(Count(count)).is_err() {
        return false;
    }
    let mut kids = BTreeSet::new();
    keys.iter()
        .all(|key| kid_of(key).is_some_and(|kid| kids.insert(kid)) && verifying_key_in(key).is_some())
}

/// Whether this text is an issuer: an https URL with a host, and no credentials, query or fragment, as OpenID Connect
/// says of an `iss`, and no space or backslash, which no reader of a URL takes the same way (S-AUTH-02).
pub(crate) fn is_an_issuer(text: &str) -> bool {
    let Some(rest) = after_text(text, ISSUER_SCHEME) else {
        return false;
    };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let starts_a_host = |letter: char| letter.is_ascii_alphanumeric() || letter == '[';
    let in_a_host = |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '-' | '.' | ':' | '[' | ']');
    let in_a_path =
        |letter: char| !letter.is_whitespace() && !letter.is_control() && !matches!(letter, '?' | '#' | '\\');
    host.starts_with(starts_a_host) && host.chars().all(in_a_host) && path.chars().all(in_a_path)
}

/// The id and the point of one key, if the record holds those on the one curve and nothing else: no more of a key
/// than verifying takes goes in a commit (S-DOOR-09).
pub(crate) fn parts_of_a_key(key: &Value) -> Option<(&str, &str, &str)> {
    let Value::Record(parts) = key else {
        return None;
    };
    let text_of = |wanted| match part_in(parts, wanted) {
        Some(Value::Text(text)) => Some(text.as_str()),
        _ => None,
    };
    verifying_key_in(key)?;
    (parts.len() == [part::KID, part::CRV, part::X, part::Y].len()).then_some(())?;
    Some((text_of(part::KID)?, text_of(part::X)?, text_of(part::Y)?))
}

/// One key as a binding holds it, from what [`parts_of_a_key`] read.
pub(crate) fn key_of_parts(kid: &str, x: &str, y: &str) -> Result<Value, InputError> {
    let mut parts = BTreeMap::new();
    for (word, text) in [(part::KID, kid), (part::CRV, CURVE), (part::X, x), (part::Y, y)] {
        parts.insert(Name::parse(word)?, Value::Text(text.into()));
    }
    Ok(Value::Record(parts.into()))
}

/// The bytes base64url writes as this text, with no padding and only the one way to write them.
pub(crate) fn bytes_of_base64url(text: &[u8]) -> Option<Vec<u8>> {
    let bits_a_letter = BASE64URL.len().checked_ilog2()?;
    let mut bytes = Vec::new();
    let mut held = 0_u32;
    let mut bits_held = 0_u32;
    for letter in text {
        let value = BASE64URL.iter().position(|known| known == letter)?;
        held = held.wrapping_shl(bits_a_letter) | u32::try_from(value).ok()?;
        bits_held = bits_held.wrapping_add(bits_a_letter);
        if bits_held >= u8::BITS {
            bits_held = bits_held.wrapping_sub(u8::BITS);
            bytes.push(*held.wrapping_shr(bits_held).to_le_bytes().first()?);
        }
    }
    let leftover = held & 1_u32.wrapping_shl(bits_held).wrapping_sub(1);
    (bits_held < bits_a_letter && leftover == 0).then_some(bytes)
}

/// One value of a JSON object here: only text, whole numbers and lists of text are ever read, so anything else is only
/// stepped over.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Json {
    Text(String),
    Number(u64),
    /// A list whose every item is text, the empty list among them.
    Texts(Vec<String>),
    Other,
}

/// The fields of this JSON, if it is one object and no field comes twice, since which of two a reader takes is
/// how a signed claim is read one way and checked another.
fn object_of(bytes: &[u8]) -> Option<BTreeMap<String, Json>> {
    let mut reader = JsonReader { bytes, at: 0 };
    let object = reader.object()?;
    reader.skip_space();
    reader.peek().is_none().then_some(object)
}

struct JsonReader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl JsonReader<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    const fn advance(&mut self) {
        self.at = self.at.saturating_add(1);
    }

    fn next_byte(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.advance();
        Some(byte)
    }

    fn skip_space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.advance();
        }
    }

    fn take(&mut self, wanted: u8) -> Option<()> {
        (self.next_byte()? == wanted).then_some(())
    }

    fn object(&mut self) -> Option<BTreeMap<String, Json>> {
        let mut fields = BTreeMap::new();
        self.skip_space();
        self.take(b'{')?;
        self.skip_space();
        if self.peek()? == b'}' {
            self.advance();
            return Some(fields);
        }
        loop {
            self.skip_space();
            let name = self.text()?;
            self.skip_space();
            self.take(b':')?;
            self.skip_space();
            let value = self.value()?;
            if fields.insert(name, value).is_some() {
                return None;
            }
            self.skip_space();
            match self.next_byte()? {
                b',' => {}
                b'}' => return Some(fields),
                _ => return None,
            }
        }
    }

    /// One value. A nested object or list is passed by counting, so its depth costs no stack, and a number this
    /// does not fit, `true`, `false` and `null` are all what no claim here reads.
    fn value(&mut self) -> Option<Json> {
        match self.peek()? {
            b'"' => self.text().map(Json::Text),
            b'[' if self.texts_ahead() => self.texts().map(Json::Texts),
            b'{' | b'[' => {
                let mut depth = 0_usize;
                loop {
                    match self.peek()? {
                        b'"' => {
                            self.text()?;
                            continue;
                        }
                        b'{' | b'[' => depth = depth.saturating_add(1),
                        b'}' | b']' => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                    self.advance();
                    if depth == 0 {
                        return Some(Json::Other);
                    }
                }
            }
            _ => {
                let from = self.at;
                while matches!(
                    self.peek(),
                    Some(b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'+' | b'-' | b'.')
                ) {
                    self.advance();
                }
                let word = core::str::from_utf8(self.bytes.get(from..self.at)?).ok()?;
                (!word.is_empty()).then(|| word.parse().map_or(Json::Other, Json::Number))
            }
        }
    }

    /// Whether the list that starts here is one of text alone, read from here without moving.
    fn texts_ahead(&self) -> bool {
        let mut ahead = JsonReader {
            bytes: self.bytes,
            at: self.at,
        };
        ahead.texts().is_some()
    }

    /// A list of text alone, the empty list among them.
    fn texts(&mut self) -> Option<Vec<String>> {
        let mut texts = Vec::new();
        self.take(b'[')?;
        self.skip_space();
        if self.peek()? == b']' {
            self.advance();
            return Some(texts);
        }
        loop {
            self.skip_space();
            texts.push(self.text()?);
            self.skip_space();
            match self.next_byte()? {
                b',' => {}
                b']' => return Some(texts),
                _ => return None,
            }
        }
    }

    fn text(&mut self) -> Option<String> {
        self.take(b'"')?;
        let mut letters = Vec::new();
        loop {
            match self.next_byte()? {
                b'"' => return String::from_utf8(letters).ok(),
                b'\\' => {
                    let escaped = self.next_byte()?;
                    letters.push(match escaped {
                        b'"' | b'\\' | b'/' => escaped,
                        b'b' => b'\x08',
                        b'f' => b'\x0c',
                        b'n' => b'\n',
                        b'r' => b'\r',
                        b't' => b'\t',
                        b'u' => {
                            let to = self.at.saturating_add(size_of::<u32>());
                            let digits = core::str::from_utf8(self.bytes.get(self.at..to)?).ok()?;
                            self.at = to;
                            let code = bytes_of_hex(&digits.to_ascii_lowercase())?;
                            let code = <[u8; size_of::<u16>()]>::try_from(code).ok()?;
                            let letter = char::from_u32(u32::from(u16::from_be_bytes(code)))?;
                            letters.extend_from_slice(letter.encode_utf8(&mut [0; size_of::<u32>()]).as_bytes());
                            continue;
                        }
                        _ => return None,
                    });
                }
                byte if byte < b' ' => return None,
                byte => letters.push(byte),
            }
        }
    }
}
