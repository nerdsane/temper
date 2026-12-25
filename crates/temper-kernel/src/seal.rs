//! Sealing: the core function of a value, a key and a nonce the shell supplies (section 0), as ChaCha20
//! and Poly1305 in RFC 8439's AEAD form, by RustCrypto's `chacha20poly1305`. It takes bytes and gives bytes,
//! with no state and no clock. `checks/49-one-log-schema` holds it to the RFC's own vector.
//!
//! A [`KeyMaterial`] has no `Debug`, `Display`, `Clone` or canonical encoding, and nothing hands its bytes
//! out of this crate, so it can be neither printed nor written to a row.

use alloc::vec::Vec;
use core::mem::size_of;

use chacha20poly1305::aead::{AeadInOut, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Tag};
use temper_ir::hash::{Hash, sha256};

/// A key's bytes.
pub type KeyBytes = [u8; 2 * size_of::<u128>()];
/// A nonce's bytes.
pub type NonceBytes = [u8; 3 * size_of::<u32>()];

/// A key, wherever it comes from: the shell's randomness, the configuration or an unwrapped object.
pub struct KeyMaterial(pub(crate) KeyBytes);

impl KeyMaterial {
    pub const fn from_bytes(bytes: KeyBytes) -> Self {
        Self(bytes)
    }
}

/// What makes one sealing under a key unlike another. The shell supplies it from its randomness, since a
/// nonce used twice under a key gives both values away.
#[derive(Clone, Copy)]
pub struct Nonce(pub NonceBytes);

/// A digest of these bytes that only who holds the key can work out (S-AUTH-01): the SHA-256 of the key and then
/// of the bytes' own SHA-256, so nothing can be added to what it covers without the key. It answers no one's
/// presented value, so it signs nothing.
pub(crate) fn keyed_digest(key: &KeyMaterial, bytes: &[u8]) -> Hash {
    let mut keyed = key.0.to_vec();
    keyed.extend(sha256(bytes).0);
    sha256(&keyed)
}

fn cipher_under(key: &KeyMaterial) -> ChaCha20Poly1305 {
    ChaCha20Poly1305::new((&key.0).into())
}

/// Seals `plain` under `key`, and binds it to `bound`, which it does not hide: what comes back is the
/// ciphertext and then its tag. A value past the AEAD's limit of about 256 GiB gives nothing back, which
/// opens as nothing.
pub fn seal(key: &KeyMaterial, nonce: &Nonce, bound: &[u8], plain: &[u8]) -> Vec<u8> {
    let mut sealed = plain.to_vec();
    match cipher_under(key).encrypt_inout_detached((&nonce.0).into(), bound, sealed.as_mut_slice().into()) {
        Ok(tag) => {
            sealed.extend_from_slice(&tag);
            sealed
        }
        Err(_) => Vec::new(),
    }
}

/// What [`seal`] sealed, or nothing if a byte of it or of `bound` differs, or the key does.
pub fn open(key: &KeyMaterial, nonce: &Nonce, bound: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
    let (ciphertext, tag) = sealed.split_last_chunk::<{ size_of::<u128>() }>()?;
    let mut plain = ciphertext.to_vec();
    let buffer = plain.as_mut_slice().into();
    let opened = cipher_under(key).decrypt_inout_detached((&nonce.0).into(), bound, buffer, &Tag::from(*tag));
    opened.is_ok().then_some(plain)
}

/// Derives a domain-separated subkey from `root` and `domain`.
fn derive_subkey(root: &KeyMaterial, domain: &[u8]) -> KeyMaterial {
    let mut material = Vec::with_capacity(domain.len().saturating_add(root.0.len()));
    material.extend_from_slice(domain);
    material.extend_from_slice(&root.0);
    KeyMaterial(sha256(&material).0)
}

/// Derives a deterministic synthetic nonce (SIV-style) from `subkey`, `domain`, length-prefixed `bound`, and `plain`.
fn synthetic_nonce(subkey: &KeyMaterial, domain: &[u8], bound: &[u8], plain: &[u8]) -> Nonce {
    let mut material = Vec::with_capacity(
        domain
            .len()
            .saturating_add(subkey.0.len())
            .saturating_add(size_of::<u64>())
            .saturating_add(bound.len())
            .saturating_add(plain.len()),
    );
    material.extend_from_slice(domain);
    material.extend_from_slice(&subkey.0);
    material.extend_from_slice(&u64::try_from(bound.len()).unwrap_or(u64::MAX).to_le_bytes());
    material.extend_from_slice(bound);
    material.extend_from_slice(plain);
    let digest = sha256(&material).0;
    let mut nonce = [0_u8; size_of::<NonceBytes>()];
    if let Some((first, _)) = digest.split_first_chunk::<{ size_of::<NonceBytes>() }>() {
        nonce = *first;
    }
    Nonce(nonce)
}

/// AEAD-seals `plain` under a subkey derived from `root` + `key_domain`, bound to `bound`, using a deterministic
/// synthetic nonce (`nonce_domain`). Output layout: `nonce (12B) || ciphertext || tag (16B)`.
#[must_use]
pub(crate) fn seal_deterministic(
    root: &KeyMaterial,
    key_domain: &[u8],
    nonce_domain: &[u8],
    bound: &[u8],
    plain: &[u8],
) -> Vec<u8> {
    let subkey = derive_subkey(root, key_domain);
    let nonce = synthetic_nonce(&subkey, nonce_domain, bound, plain);
    let sealed = seal(&subkey, &nonce, bound, plain);
    if sealed.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(nonce.0.len().saturating_add(sealed.len()));
    out.extend_from_slice(&nonce.0);
    out.extend_from_slice(&sealed);
    out
}

/// Opens a token produced by [`seal_deterministic`] under the same `root`, `key_domain`, and `bound`.
#[must_use]
pub(crate) fn open_deterministic(root: &KeyMaterial, key_domain: &[u8], bound: &[u8], token: &[u8]) -> Option<Vec<u8>> {
    let (nonce_bytes, sealed) = token.split_first_chunk::<{ size_of::<NonceBytes>() }>()?;
    let subkey = derive_subkey(root, key_domain);
    open(&subkey, &Nonce(*nonce_bytes), bound, sealed)
}
