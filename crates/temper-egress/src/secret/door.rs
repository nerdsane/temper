//! The egress door's crossing: where a key leaves in a call. No other code outbound opens a secret.

use temper_ir::kinds::door::KeyPlace;

use super::Secret;
use crate::client::{Bounds, Client, ClientError, Reply, Request};

const HEX: &[u8] = b"0123456789abcdef";
const BASE64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const BASE64_URL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
/// What URL escaping leaves as it is, besides letters and digits.
const UNRESERVED: &[u8] = b"-._~";
/// What can stand before a key inside a larger text, as `user:` does in `user:password`, for what base64 reads: none,
/// one byte or two.
const LEADS: [&[u8]; 3] = [&[], &[0], &[0, 0]];

/// Sends `request` with each key attached in the one place its handle declares, in place of anything the caller put
/// there, and with nothing of it anywhere else: the keys in the order given, each into the request the one before it
/// left, which the door has checked hold no two in one place. What comes back holds nothing of any key, in any common
/// encoding, whatever the far side chose to send (S-DOOR-02): each such form reads as its key's handle.
pub async fn send_with_keys(
    client: &Client,
    request: &Request<'_>,
    keys: &[(&KeyPlace, &Secret)],
    bounds: Bounds,
) -> Result<Reply, ClientError> {
    let mut headers: Vec<(String, String)> = request
        .headers
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    let mut body = request.body.to_vec();
    for (place, key) in keys {
        let plain = core::str::from_utf8(key.open()).map_err(|_| ClientError::Header)?;
        let held: Vec<(&str, &str)> = headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let so_far = Request {
            method: request.method,
            target: request.target,
            headers: &held,
            body: &body,
        };
        let attached = attached(&so_far, place, plain)?;
        headers.retain(|(name, _)| !attached.overrides.iter().any(|one| name.eq_ignore_ascii_case(one)));
        headers.extend(
            attached
                .headers
                .iter()
                .map(|(name, value)| ((*name).to_owned(), value.clone())),
        );
        if let Some(new) = attached.body {
            body = new;
        }
    }
    let held: Vec<(&str, &str)> = headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let sent = Request {
        method: request.method,
        target: request.target,
        headers: &held,
        body: &body,
    };
    let reply = client.send(&sent, bounds).await?;
    let keys: Vec<&Secret> = keys.iter().map(|(_, key)| *key).collect();
    Ok(scrubbed(reply, &keys))
}

/// A request with a key in its place: the headers to add, the ones that replaces, and a new body if it has one.
struct Attached<'a> {
    headers: Vec<(&'a str, String)>,
    overrides: Vec<&'a str>,
    body: Option<Vec<u8>>,
}

fn attached<'a>(request: &Request<'_>, place: &'a KeyPlace, plain: &str) -> Result<Attached<'a>, ClientError> {
    let in_body = |body: Vec<u8>, kind: &'static str| {
        let named = request
            .headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("content-type"));
        let headers = if named {
            vec![]
        } else {
            vec![("content-type", kind.to_owned())]
        };
        Attached {
            headers,
            overrides: vec![],
            body: Some(body),
        }
    };
    match place {
        KeyPlace::HeaderOf { header, prefix, .. } => Ok(Attached {
            headers: vec![(header.as_str(), format!("{prefix}{plain}"))],
            overrides: vec![header.as_str()],
            body: None,
        }),
        KeyPlace::BasicPasswordOf { user, .. } => {
            let mut pair = base64(format!("{user}:{plain}").as_bytes(), BASE64);
            while pair.len().checked_rem(4).is_some_and(|left| left != 0) {
                pair.push(b'=');
            }
            let pair = String::from_utf8_lossy(&pair);
            Ok(Attached {
                headers: vec![("authorization", format!("Basic {pair}"))],
                overrides: vec!["authorization"],
                body: None,
            })
        }
        KeyPlace::JsonFieldOf { field, .. } => {
            let body = in_json_body(request.body, field.as_str(), plain).ok_or(ClientError::Header)?;
            Ok(in_body(body, "application/json"))
        }
        KeyPlace::FormFieldOf { field, .. } => Ok(in_body(
            in_form_body(request.body, field.as_str(), plain),
            "application/x-www-form-urlencoded",
        )),
        KeyPlace::Header(_) | KeyPlace::QueryParameter(_) => Err(ClientError::Header),
    }
}

/// This body with this field first in its object: a body that holds no object has nowhere to put it.
fn in_json_body(body: &[u8], field: &str, plain: &str) -> Option<Vec<u8>> {
    let pair = format!("{}:{}", json_text(field), json_text(plain));
    let blank = |byte: &u8| byte.is_ascii_whitespace();
    let open = body.iter().position(|byte| !blank(byte));
    let Some(open) = open else {
        return Some(format!("{{{pair}}}").into_bytes());
    };
    if body.get(open) != Some(&b'{') {
        return None;
    }
    let inner = body.get(open.saturating_add(1)..)?;
    let empty = inner.iter().find(|byte| !blank(byte)) == Some(&b'}');
    let mut out = b"{".to_vec();
    out.extend_from_slice(pair.as_bytes());
    if !empty {
        out.push(b',');
    }
    out.extend_from_slice(inner);
    Some(out)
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

fn in_form_body(body: &[u8], field: &str, plain: &str) -> Vec<u8> {
    let mut out = url_escaped(field.as_bytes(), false);
    out.push(b'=');
    out.extend(url_escaped(plain.as_bytes(), false));
    if !body.is_empty() {
        out.push(b'&');
        out.extend_from_slice(body);
    }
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
    let mut forms = vec![
        Form {
            bytes: plain.to_vec(),
            any_case: false,
        },
        Form {
            bytes: hex(plain),
            any_case: true,
        },
        Form {
            bytes: url_escaped(plain, false),
            any_case: true,
        },
        Form {
            bytes: url_escaped(plain, true),
            any_case: true,
        },
    ];
    for lead in LEADS {
        let aligned = [lead, plain].concat();
        for letters in [BASE64, BASE64_URL] {
            let written = base64(&aligned, letters);
            // The last two letters can hold what comes after it, and each byte before it reads into one more.
            let end = written.len().saturating_sub(1).saturating_sub(1);
            let inner = written.get(lead.len().saturating_add(1)..end).unwrap_or_default();
            forms.push(Form {
                bytes: inner.to_vec(),
                any_case: false,
            });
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
