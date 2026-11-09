//! What a request presents, read and checked (S-AUTH-02): a compact ES256 JWS, by RustCrypto's `p256`, of which
//! this takes only the verifying half. Its header names the key by `kid`, and its claims are `iss`, `aud`, `sub`
//! and `exp`, in seconds, with `client_id` and `agent_kind` optional. Any other claim counts for nothing.
//!
//! Reading comes first, since `iss` and `aud` say which keys to check it against, and until a key has passed it
//! nothing here says more than what the text claims.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use temper_ir::limits::{Bytes, Count, ISSUER_KEYS, PRESENTED_BYTES};
use temper_ir::values::Value;

use crate::keys::bytes_of_hex;
use crate::platform::field_in;

const SCHEME: &str = "bearer";
const ALGORITHM: &str = "ES256";
const CURVE: &str = "P-256";
/// How SEC1 starts a point written with both its coordinates.
const BOTH_COORDINATES: u8 = 4;
const MILLISECONDS_IN_A_SECOND: u64 = 1_000;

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
}

/// What a request presented, as its text says. Nothing here is true until [`Presented::passes_under`] says so.
/// It prints only which issuer it names, since the rest is a bearer value and whom it names.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Presented {
    /// What the signature is over: the header and the claims, each as it came.
    signed: Vec<u8>,
    signature: Vec<u8>,
    algorithm: Option<String>,
    kid: Option<String>,
    expires_at_s: u64,
    pub issuer: String,
    pub audience: String,
    pub subject: String,
    pub client_id: Option<String>,
    pub agent_kind: Option<String>,
}

impl fmt::Debug for Presented {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_struct("Presented")
            .field("issuer", &self.issuer)
            .field("audience", &self.audience)
            .finish_non_exhaustive()
    }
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
    pub(crate) const fn is_past_at(&self, now_ms: u64) -> bool {
        now_ms >= self.expires_at_s.saturating_mul(MILLISECONDS_IN_A_SECOND)
    }
}

/// Text compared by its letters, under a word the caller names.
fn same_text(text: &str, wanted: &str) -> bool {
    text == wanted
}

/// What this `Authorization` header's value presents, if it is the form one takes at all.
pub(crate) fn presented_in(authorization: &str) -> Option<Presented> {
    let length = u64::try_from(authorization.len()).unwrap_or(u64::MAX);
    PRESENTED_BYTES.within(Bytes(length)).ok()?;
    let (scheme, value) = authorization.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case(SCHEME) {
        return None;
    }
    let mut pieces = value.trim().split('.');
    let (header, claims, signature) = (pieces.next()?, pieces.next()?, pieces.next()?);
    if pieces.next().is_some() {
        return None;
    }
    let signature = bytes_of_base64url(signature)?;
    let signed = format!("{header}.{claims}").into_bytes();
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
        subject: text_in(&mut claims, word::SUB).filter(|text| !text.trim().is_empty())?,
        client_id: text_in(&mut claims, word::CLIENT_ID),
        agent_kind: text_in(&mut claims, word::AGENT_KIND),
    })
}

fn text_in(object: &mut BTreeMap<String, Json>, wanted: &str) -> Option<String> {
    match object.remove(wanted)? {
        Json::Text(text) => Some(text),
        Json::Number(_) | Json::Other => None,
    }
}

/// A key's id, if it holds one.
fn kid_of(key: &Value) -> Option<&str> {
    let Value::Record(parts) = key else {
        return None;
    };
    let Value::Text(kid) = field_in(parts, part::KID)? else {
        return None;
    };
    (!kid.trim().is_empty()).then_some(kid.as_str())
}

/// The key a binding's record holds, if it is on the one curve a binding takes.
fn verifying_key_in(key: &Value) -> Option<VerifyingKey> {
    let Value::Record(parts) = key else {
        return None;
    };
    let text_of = |wanted| match field_in(parts, wanted) {
        Some(Value::Text(text)) => Some(text.as_str()),
        _ => None,
    };
    if !same_text(text_of(part::CRV)?, CURVE) {
        return None;
    }
    let x = bytes_of_hex(text_of(part::X)?)?;
    let y = bytes_of_hex(text_of(part::Y)?)?;
    if x.len() != y.len() {
        return None;
    }
    let mut point = vec![BOTH_COORDINATES];
    point.extend(x);
    point.extend(y);
    VerifyingKey::from_sec1_bytes(&point).ok()
}

/// Whether this value is a set of keys a binding may hold: at least one and no more than its bound, no key id
/// twice, and each key on its curve (S-AUTH-02).
pub(crate) fn is_a_key_set(value: &Value) -> bool {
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

/// The bytes base64url writes as this text, with no padding and only the one way to write them.
fn bytes_of_base64url(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut held = 0_u32;
    let mut bits_held = 0_u32;
    for letter in text.bytes() {
        let digit = match letter {
            b'A'..=b'Z' => letter.wrapping_sub(b'A'),
            b'a'..=b'z' => letter.wrapping_sub(b'a').wrapping_add(26),
            b'0'..=b'9' => letter.wrapping_sub(b'0').wrapping_add(52),
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        held = (held.wrapping_shl(6)) | u32::from(digit);
        bits_held = bits_held.wrapping_add(6);
        if bits_held >= u8::BITS {
            bits_held = bits_held.wrapping_sub(u8::BITS);
            let byte = (held.wrapping_shr(bits_held)) & u32::from(u8::MAX);
            bytes.push(u8::try_from(byte).ok()?);
        }
    }
    let leftover = held & (1_u32.wrapping_shl(bits_held).wrapping_sub(1));
    (bits_held < 6 && leftover == 0).then_some(bytes)
}

/// One value of a JSON object here: only text and whole numbers are ever read, so anything else is only stepped
/// over.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Json {
    Text(String),
    Number(u64),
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

    fn value(&mut self) -> Option<Json> {
        match self.peek()? {
            b'"' => self.text().map(Json::Text),
            b'{' | b'[' => {
                self.step_over_nested()?;
                Some(Json::Other)
            }
            b'0'..=b'9' | b'-' => Some(self.number()),
            _ => {
                self.literal()?;
                Some(Json::Other)
            }
        }
    }

    /// One number: a whole one this fits, or anything else, as what no claim here reads.
    fn number(&mut self) -> Json {
        let from = self.at;
        while matches!(self.peek(), Some(b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')) {
            self.advance();
        }
        let digits = self.bytes.get(from..self.at).unwrap_or_default();
        core::str::from_utf8(digits)
            .ok()
            .and_then(|digits| digits.parse().ok())
            .map_or(Json::Other, Json::Number)
    }

    /// `true`, `false` or `null`.
    fn literal(&mut self) -> Option<()> {
        let from = self.at;
        while matches!(self.peek(), Some(b'a'..=b'z')) {
            self.advance();
        }
        let word = self.bytes.get(from..self.at)?;
        [b"true".as_slice(), b"false".as_slice(), b"null".as_slice()]
            .iter()
            .any(|known| *known == word)
            .then_some(())
    }

    /// Past one nested object or list, by counting rather than by calling itself, so its depth costs no stack.
    fn step_over_nested(&mut self) -> Option<()> {
        let mut depth = 0_usize;
        loop {
            match self.peek()? {
                b'"' => {
                    self.text()?;
                    continue;
                }
                b'{' | b'[' => depth = depth.saturating_add(1),
                b'}' | b']' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        self.advance();
                        return Some(());
                    }
                }
                _ => {}
            }
            self.advance();
        }
    }

    fn text(&mut self) -> Option<String> {
        self.take(b'"')?;
        let mut letters = Vec::new();
        loop {
            match self.next_byte()? {
                b'"' => return String::from_utf8(letters).ok(),
                b'\\' => self.escaped(&mut letters)?,
                byte if byte < b' ' => return None,
                byte => letters.push(byte),
            }
        }
    }

    fn escaped(&mut self, letters: &mut Vec<u8>) -> Option<()> {
        let plain = match self.next_byte()? {
            b'"' => b'"',
            b'\\' => b'\\',
            b'/' => b'/',
            b'b' => 0x08,
            b'f' => 0x0c,
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            b'u' => {
                let from = self.at;
                for _ in 0..size_of::<u32>() {
                    self.next_byte()?;
                }
                let digits = core::str::from_utf8(self.bytes.get(from..self.at)?).ok()?;
                let letter = char::from_u32(u32::from_str_radix(digits, 16).ok()?)?;
                letters.extend_from_slice(letter.encode_utf8(&mut [0; size_of::<u32>()]).as_bytes());
                return Some(());
            }
            _ => return None,
        };
        letters.push(plain);
        Some(())
    }
}
