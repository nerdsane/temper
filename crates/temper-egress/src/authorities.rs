//! The authorities a node's client trusts for https (decision 143, item 12): exactly those in the one file its operator
//! names, read once as it starts, and no built-in set.

use std::sync::Arc;

use rustls::RootCertStore;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;

/// Authorities an operator named, each a certificate. With none, no https address is reached. The set is read once and
/// shared, so a clone (each client, each copy of a node's I/O) copies no certificate.
#[derive(Clone, Debug)]
pub struct Authorities(pub(crate) Arc<RootCertStore>);

/// The operator's file holds a block that is no certificate, or one TLS takes as no authority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAnAuthority;

impl Authorities {
    /// No authority at all.
    pub fn none() -> Self {
        Self(Arc::new(RootCertStore::empty()))
    }

    /// The authorities in an operator's PEM text, each a certificate. Text with none gives none.
    pub fn from_pem(pem: &str) -> Result<Self, NotAnAuthority> {
        let mut trusted = RootCertStore::empty();
        for certificate in CertificateDer::pem_slice_iter(pem.as_bytes()) {
            let certificate = certificate.map_err(|_| NotAnAuthority)?;
            trusted.add(certificate).map_err(|_| NotAnAuthority)?;
        }
        Ok(Self(Arc::new(trusted)))
    }
}
