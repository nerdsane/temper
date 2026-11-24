//! A request to an operator's S3 store, signed with its keys (AWS Signature Version 4), as an S3 store such as R2 wants
//! before it answers: the vault's store (S-DOOR-03) is one. The keys are the operator's, read from a file the node is
//! given as its bucket's are, and no app, module or caller reaches them. Only the headers a request needs are signed:
//! its host, the hash of its body and its time.

use temper_ir::hash::{hex_of, sha256};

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
    /// the authorization. `host` is its `Host` header and `path_and_query` its first line's target, both as the client
    /// sends them. The request carries no query.
    #[must_use]
    pub fn headers(
        &self,
        method: Method,
        (host, path_and_query): (&str, &str),
        body: &[u8],
        seconds: u64,
    ) -> [(&'static str, String); 3] {
        let (day, time) = utc_of(seconds);
        let body_hash = sha256(body).hex();
        let path = path_and_query.split('?').next().unwrap_or("/");
        let signed = "host;x-amz-content-sha256;x-amz-date";
        let canonical = format!(
            "{}\n{}\n\nhost:{host}\nx-amz-content-sha256:{body_hash}\nx-amz-date:{time}\n\n{signed}\n{body_hash}",
            method.word(),
            escaped(path),
        );
        let scope = format!("{day}/{}/s3/aws4_request", self.region);
        let to_sign = format!(
            "AWS4-HMAC-SHA256\n{time}\n{scope}\n{}",
            sha256(canonical.as_bytes()).hex()
        );
        let mut key = format!("AWS4{}", self.secret).into_bytes();
        for part in [day.as_str(), self.region.as_str(), "s3", "aws4_request"] {
            key = hmac(&key, part.as_bytes()).to_vec();
        }
        let signature = hex_of(&hmac(&key, to_sign.as_bytes()));
        let authorization = format!(
            "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed}, Signature={signature}",
            self.access
        );
        [
            ("x-amz-date", time),
            ("x-amz-content-sha256", body_hash),
            ("authorization", authorization),
        ]
    }
}

/// HMAC-SHA256 of these bytes under this key (RFC 2104).
fn hmac(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    let hashed;
    let key = if key.len() > block.len() {
        hashed = sha256(key).0;
        hashed.as_slice()
    } else {
        key
    };
    for (place, byte) in block.iter_mut().zip(key) {
        *place = *byte;
    }
    let padded = |pad: u8| block.iter().map(|byte| byte ^ pad).collect::<Vec<u8>>();
    let mut inner = padded(0x36);
    inner.extend_from_slice(message);
    let mut outer = padded(0x5c);
    outer.extend_from_slice(&sha256(&inner).0);
    sha256(&outer).0
}

/// A path as S3 reads it to sign: each byte but a letter, a digit, `-._~` and `/` written `%XX`.
fn escaped(path: &str) -> String {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte);
    path.bytes()
        .map(|byte| {
            if plain(byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// The day (`YYYYMMDD`) and the time (`YYYYMMDDTHHMMSSZ`) in UTC of this many seconds since 1970, by the civil calendar
/// (Howard Hinnant's `civil_from_days`).
fn utc_of(seconds: u64) -> (String, String) {
    let (days, of_day) = (seconds.wrapping_div(86_400), seconds.wrapping_rem(86_400));
    let z = days.wrapping_add(719_468);
    let era = z.wrapping_div(146_097);
    let of_era = z.wrapping_sub(era.wrapping_mul(146_097));
    let year_of_era = of_era
        .wrapping_sub(of_era.wrapping_div(1_460))
        .wrapping_add(of_era.wrapping_div(36_524))
        .wrapping_sub(of_era.wrapping_div(146_096))
        .wrapping_div(365);
    let of_year = of_era.wrapping_sub(
        year_of_era
            .wrapping_mul(365)
            .wrapping_add(year_of_era.wrapping_div(4))
            .wrapping_sub(year_of_era.wrapping_div(100)),
    );
    let shifted = of_year.wrapping_mul(5).wrapping_add(2).wrapping_div(153);
    let day = of_year
        .wrapping_sub(shifted.wrapping_mul(153).wrapping_add(2).wrapping_div(5))
        .wrapping_add(1);
    let month = if shifted < 10 {
        shifted.wrapping_add(3)
    } else {
        shifted.wrapping_sub(9)
    };
    let year = year_of_era
        .wrapping_add(era.wrapping_mul(400))
        .wrapping_add(u64::from(month <= 2));
    let day = format!("{year:04}{month:02}{day:02}");
    let (hour, minute, second) = (
        of_day.wrapping_div(3_600),
        of_day.wrapping_rem(3_600).wrapping_div(60),
        of_day.wrapping_rem(60),
    );
    let time = format!("{day}T{hour:02}{minute:02}{second:02}Z");
    (day, time)
}
