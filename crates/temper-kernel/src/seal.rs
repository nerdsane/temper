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
