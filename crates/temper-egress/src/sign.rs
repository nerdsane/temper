//! A request to an operator's S3 store, signed with its keys (AWS Signature Version 4), as an S3 store such as R2 wants
//! before it answers: the vault's store (S-DOOR-03) is one. The keys are the operator's, read from a file the node is
//! given as its bucket's are, and no app, module or caller reaches them. Only the headers a request needs are signed:
//! its host, the hash of its body and its time. A query, as a listing of the store sends, is signed in the one form S3
//! reads it in.

use std::time::Duration;

use ring::hmac::{HMAC_SHA256, Key, sign};
use temper_ir::hash::{hex_of, sha256};
use temper_ir::kinds::expr::CalendarPart;
use temper_ir::values::Int;
use temper_step::calendar::part_of;

use crate::client::Method;

/// An S3 store's keys and region, from the operator. It does not print, since it holds the secret.
pub struct StoreKeys {
    access: String,
    secret: String,
    region: String,
}

impl StoreKeys {
    /// The keys as their file says them, the access key on one line and the secret on the next, in this region; none
    /// if the file holds no two lines.
    #[must_use]
    pub fn of_file(text: &str, region: &str) -> Option<Self> {
        let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
        let (access, secret) = (lines.next()?.to_owned(), lines.next()?.to_owned());
        Some(Self {
            access,
            secret,
            region: region.to_owned(),
        })
    }

    /// The headers that sign this request, made at this time, in seconds since 1970: its time, its body's hash and
    /// the authorization; none for a time past the calendar. `host` is its `Host` header and `path_and_query` its first line's target, both as the client
    /// sends them, its query among them.
    #[must_use]
    pub fn headers(
        &self,
        method: Method,
        (host, path_and_query): (&str, &str),
        body: &[u8],
        seconds: u64,
    ) -> Option<Vec<(&'static str, String)>> {
        self.headers_for_hash(method, (host, path_and_query), &sha256(body).hex(), seconds)
    }

    /// As [`Self::headers`], taking the hex SHA-256 of a body already hashed while streaming, so the body need not be
    /// buffered in memory to sign the request (S-READ-08).
    #[must_use]
    pub fn headers_for_hash(
        &self,
        method: Method,
        (host, path_and_query): (&str, &str),
        body_hash: &str,
        seconds: u64,
    ) -> Option<Vec<(&'static str, String)>> {
        let (day, time) = utc_of(seconds)?;
        let (path, query) = path_and_query.split_once('?').unwrap_or((path_and_query, ""));
        let signed = "host;x-amz-content-sha256;x-amz-date";
        let canonical = format!(
            "{}\n{}\n{}\nhost:{host}\nx-amz-content-sha256:{body_hash}\nx-amz-date:{time}\n\n{signed}\n{body_hash}",
            method.word(),
            escaped(path, b"/"),
            canonical_query(query)?,
        );
        let scope = format!("{day}/{}/s3/aws4_request", self.region);
        let hash = sha256(canonical.as_bytes()).hex();
        let to_sign = format!("AWS4-HMAC-SHA256\n{time}\n{scope}\n{hash}");
        let mut key = format!("AWS4{}", self.secret).into_bytes();
        for part in [day.as_str(), self.region.as_str(), "s3", "aws4_request"] {
            key = sign(&Key::new(HMAC_SHA256, &key), part.as_bytes()).as_ref().to_vec();
        }
        let signature = hex_of(sign(&Key::new(HMAC_SHA256, &key), to_sign.as_bytes()).as_ref());
        let authorization = format!(
            "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed}, Signature={signature}",
            self.access
        );
        Some(vec![
            ("x-amz-date", time),
            ("x-amz-content-sha256", body_hash.to_owned()),
            ("authorization", authorization),
        ])
    }
}

/// A query as S3 reads it to sign: each name and value as it means them, escaped with no byte left plain but the
/// unreserved ones, a name with no `=` taking an empty value, in the order of their names and then of their values;
/// none for a query that escapes a byte as no `%XX`.
fn canonical_query(query: &str) -> Option<String> {
    let mut pairs = Vec::new();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        pairs.push((escaped(&unescaped(name)?, b""), escaped(&unescaped(value)?, b"")));
    }
    pairs.sort();
    let pairs: Vec<String> = pairs
        .into_iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    Some(pairs.join("&"))
}

/// The bytes a part of a query means, each `%XX` read as its byte; none if a `%` starts no `%XX`.
fn unescaped(part: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut rest = part.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(match byte {
            b'%' => {
                let high = char::from(rest.next()?).to_digit(16)?;
                let low = char::from(rest.next()?).to_digit(16)?;
                u8::try_from(high.checked_mul(16)?.checked_add(low)?).ok()?
            }
            other => other,
        });
    }
    Some(bytes)
}

/// Bytes as S3 reads them to sign: each byte but a letter, a digit, `-._~` and those in `also` written `%XX`. A path
/// keeps its `/` plain, and a query's name or value escapes it too.
fn escaped(text: &(impl AsRef<[u8]> + ?Sized), also: &[u8]) -> String {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) || also.contains(&byte);
    text.as_ref()
        .iter()
        .copied()
        .map(|byte| {
            if plain(byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// The day (`YYYYMMDD`) and the time (`YYYYMMDDTHHMMSSZ`) in UTC of this many seconds since 1970, read off the
/// calendar a step reads a time's parts by; none for a time past it.
fn utc_of(seconds: u64) -> Option<(String, String)> {
    let moment = Int::of_count(u64::try_from(Duration::from_secs(seconds).as_millis()).ok()?);
    let part = |part| part_of(part, &moment).ok();
    let (year, month, day) = (
        part(CalendarPart::Year)?,
        part(CalendarPart::Month)?,
        part(CalendarPart::Day)?,
    );
    let (hour, minute, second) = (
        part(CalendarPart::Hour)?,
        part(CalendarPart::Minute)?,
        part(CalendarPart::Second)?,
    );
    let day = format!("{year:04}{month:02}{day:02}");
    let time = format!("{day}T{hour:02}{minute:02}{second:02}Z");
    Some((day, time))
}
