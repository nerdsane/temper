//! The bucket admitted stores are read from (C-15, S-DOOR-01): what admission wrote of each app's bundles, laid out as
//! a node's `--stores` directory is, `<app key prefix>/<bundle>/<file>`. A node reads it and writes nothing to it, so
//! the keys it is given for it need only read, and only admission's machine holds keys that write it.

use temper_ir::limits::{MAX_EGRESS_REPLY, VAULT_STORE_STEP};

use crate::client::{Addresses, Bounds, Client, ClientError, Method, ParseRefused, Request, Target};

/// One call to the bucket: its reply no longer than any through the egress adapter, each step as long as the vault store's.
const STORE_BOUNDS: Bounds = Bounds {
    reply: MAX_EGRESS_REPLY,
    step: VAULT_STORE_STEP,
    addresses: Addresses::Any,
};

/// Why a read of the bucket says nothing. It holds no text from what it read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreUnread {
    /// The call had no reply.
    Store(ClientError),
    /// The bucket answered what no read of it should: a status but found or not found, a listing that is no S3
    /// listing of the directory asked, or one whose pages go round.
    Misread,
}

/// The bucket of admitted stores at the address the operator named, read through the kernel's one client.
pub struct AdmittedStores {
    client: Client,
    /// Where the bucket is, path-style, as the operator wrote it with no slash at its end.
    store: String,
}

impl AdmittedStores {
    /// The bucket at this address, path-style (`https://<host>/<bucket>`), through the one parse.
    pub fn new(client: Client, store: &str) -> Result<Self, ParseRefused> {
        let store = store.trim_end_matches('/').to_owned();
        Target::parse(&store)?;
        Ok(Self { client, store })
    }

    /// The names of the files directly under `dir` (a path with no slash at either end), each once; none when the
    /// bucket holds nothing there. It reads each page of the bucket's listing.
    pub async fn names_in(&self, dir: &str) -> Result<Vec<String>, StoreUnread> {
        let under = format!("{dir}/");
        let mut names = Vec::new();
        let mut tokens: Vec<String> = Vec::new();
        loop {
            let mut query = format!("delimiter=%2F&list-type=2&prefix={}", escaped(&under));
            if let Some(token) = tokens.last() {
                query.push_str(&format!("&continuation-token={}", escaped(token)));
            }
            let page = self
                .read(&format!("{}?{query}", self.store))
                .await?
                .ok_or(StoreUnread::Misread)?;
            let page = String::from_utf8(page).map_err(|_| StoreUnread::Misread)?;
            for key in elements(&page, "Key") {
                let key = unxml(key).ok_or(StoreUnread::Misread)?;
                let name = key.strip_prefix(&under).ok_or(StoreUnread::Misread)?;
                names.push(name.to_owned());
            }
            let truncated = elements(&page, "IsTruncated").next() == Some("true");
            match elements(&page, "NextContinuationToken").next() {
                Some(next) if truncated => {
                    let next = unxml(next).ok_or(StoreUnread::Misread)?;
                    if tokens.contains(&next) {
                        return Err(StoreUnread::Misread);
                    }
                    tokens.push(next);
                }
                None if truncated => return Err(StoreUnread::Misread),
                _ => return Ok(names),
            }
        }
    }

    /// The bytes the bucket holds under this object's path (`<dir>/<file>`), whole, if it holds any.
    pub async fn file(&self, object: &str) -> Result<Option<Vec<u8>>, StoreUnread> {
        self.read(&format!("{}/{object}", self.store)).await
    }

    async fn read(&self, address: &str) -> Result<Option<Vec<u8>>, StoreUnread> {
        let target = Target::parse(address).map_err(|_| StoreUnread::Misread)?;
        let request = Request {
            method: Method::Get,
            target: &target,
            headers: &[],
            body: &[],
        };
        let reply = self
            .client
            .send(&request, STORE_BOUNDS)
            .await
            .map_err(StoreUnread::Store)?;
        match reply.status {
            200 => Ok(Some(reply.body)),
            404 => Ok(None),
            _ => Err(StoreUnread::Misread),
        }
    }
}

/// The text of each `<tag>…</tag>` in a listing, in order.
fn elements<'a>(page: &'a str, tag: &str) -> impl Iterator<Item = &'a str> {
    let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
    let mut rest = page;
    core::iter::from_fn(move || {
        let (_, after) = rest.split_once(open.as_str())?;
        let (inside, tail) = after.split_once(close.as_str())?;
        rest = tail;
        Some(inside)
    })
}

/// An element's text as it means it: XML's five named escapes read; none for any other `&`.
fn unxml(text: &str) -> Option<String> {
    let mut meant = String::new();
    let mut rest = text;
    while let Some((plain, after)) = rest.split_once('&') {
        meant.push_str(plain);
        let (name, tail) = after.split_once(';')?;
        meant.push(match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => return None,
        });
        rest = tail;
    }
    meant.push_str(rest);
    Some(meant)
}

/// A query's value as it goes on the wire: each byte but a letter, a digit and `-._~` written `%XX`.
fn escaped(value: &str) -> String {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte);
    value
        .bytes()
        .map(|byte| {
            if plain(byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}
