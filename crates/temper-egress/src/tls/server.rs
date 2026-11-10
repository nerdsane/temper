//! The TLS a node's listener serves https with (Sesh, decision 138 item 7; the lead's reading: it lives here, beside the
//! client's TLS, and the serving program keeps the flags, the files and the choice to serve https). It is rustls's own
//! unbuffered server, as a listener's [`Guard`]: each connection a session of its own, and every byte it reads or writes
//! moved by the listener under the listener's deadlines and cap. A node runs it under rustls's standard provider and this
//! host's clock; the simulator runs it under its seeded provider and the run's clock, as it runs the client. No
//! listener serves with it yet (docs/NOT-WIRED.md); the simulator's far sides do.

use std::sync::Arc;

use rustls::ServerConfig;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::UnbufferedServerConnection;
use rustls::time_provider::{DefaultTimeProvider, TimeProvider};
use rustls::unbuffered::{ConnectionState, EncodeError, EncryptError, InsufficientSizeError};
use temper_io::listen::{Guard, Session, Unguarded};

/// A listener's TLS: rustls's server, showing one certificate chain with its key.
pub struct TlsServer(Arc<ServerConfig>);

/// What can't make a server: no certificate, a block that is no certificate or no key, or a key that is not the first
/// certificate's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotServable;

impl TlsServer {
    /// rustls's server over this provider and clock, showing `chain` with its `key`. The clock comes as the type its
    /// caller made, so what it holds is read where it is made (`checks/48-scope` reads every kernel crate's holders), and
    /// only rustls's own config holds it as a trait object, which is the one way rustls's API takes a clock.
    pub fn new<Calendar: TimeProvider + 'static>(
        chain: Vec<CertificateDer<'static>>,
        key: PrivateKeyDer<'static>,
        crypto: Arc<CryptoProvider>,
        calendar: Arc<Calendar>,
    ) -> Result<Self, NotServable> {
        let config = ServerConfig::builder_with_details(crypto, calendar)
            .with_safe_default_protocol_versions()
            .map_err(|_| NotServable)?
            .with_no_client_auth()
            .with_single_cert(chain, key)
            .map_err(|_| NotServable)?;
        Ok(Self(Arc::new(config)))
    }

    /// A node's: the chain and key in the PEM files its operator names, under rustls's standard provider and this
    /// host's clock.
    pub fn from_pem(chain: &str, key: &str) -> Result<Self, NotServable> {
        let chain = CertificateDer::pem_slice_iter(chain.as_bytes())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| NotServable)?;
        let key = PrivateKeyDer::from_pem_slice(key.as_bytes()).map_err(|_| NotServable)?;
        let crypto = Arc::new(rustls::crypto::ring::default_provider());
        Self::new(chain, key, crypto, Arc::new(DefaultTimeProvider))
    }
}

impl Guard for TlsServer {
    fn session(&self) -> Option<Box<dyn Session>> {
        let tls = UnbufferedServerConnection::new(Arc::clone(&self.0)).ok()?;
        Some(Box::new(Served {
            tls,
            incoming: Vec::new(),
        }))
    }
}

/// One https connection: rustls's server over the bytes the listener moves.
struct Served {
    tls: UnbufferedServerConnection,
    /// What came off the wire that rustls has not read.
    incoming: Vec<u8>,
}

impl Session for Served {
    fn came(&mut self, raw: &[u8], plain: &mut Vec<u8>, wire: &mut Vec<u8>) -> Result<(), Unguarded> {
        self.incoming.extend_from_slice(raw);
        loop {
            let status = self.tls.process_tls_records(&mut self.incoming);
            let discard = status.discard;
            let goes_on = match status.state {
                Err(_) => Err(Unguarded),
                Ok(ConnectionState::ReadTraffic(mut traffic)) => {
                    let mut opened = Ok(true);
                    while let Some(record) = traffic.next_record() {
                        match record {
                            Ok(record) => plain.extend_from_slice(record.payload),
                            // A record that does not open ends the connection, rather than what came after it.
                            Err(_) => {
                                opened = Err(Unguarded);
                                break;
                            }
                        }
                    }
                    opened
                }
                Ok(ConnectionState::EncodeTlsData(mut encoding)) => written(wire, |room| match encoding.encode(room) {
                    Ok(count) => Ok(count),
                    Err(EncodeError::InsufficientSize(InsufficientSizeError { required_size })) => {
                        Err(Some(required_size))
                    }
                    Err(EncodeError::AlreadyEncoded) => Err(None),
                })
                .map(|()| true),
                Ok(ConnectionState::TransmitTlsData(sending)) => {
                    sending.done();
                    Ok(true)
                }
                Ok(ConnectionState::BlockedHandshake | ConnectionState::WriteTraffic(_)) => Ok(false),
                // A caller's early data is no request of a node's, a close before the answer ends it, and a state rustls
                // adds later is one this does not know.
                Ok(ConnectionState::ReadEarlyData(_) | ConnectionState::PeerClosed | ConnectionState::Closed) => {
                    Err(Unguarded)
                }
                Ok(_) => Err(Unguarded),
            };
            let rest = self.incoming.split_off(discard.min(self.incoming.len()));
            self.incoming = rest;
            if !goes_on? {
                return Ok(());
            }
        }
    }

    fn last(&mut self, answer: &[u8], wire: &mut Vec<u8>) -> Result<(), Unguarded> {
        // A whole request has been read, so nothing is left for rustls to read, and a handshake that is not done has
        // nothing to seal an answer under.
        let status = self.tls.process_tls_records(&mut []);
        let Ok(ConnectionState::WriteTraffic(mut traffic)) = status.state else {
            return Err(Unguarded);
        };
        written(wire, |room| traffic.encrypt(answer, room).map_err(too_small))?;
        written(wire, |room| traffic.queue_close_notify(room).map_err(too_small))
    }
}

fn too_small(error: EncryptError) -> Option<usize> {
    match error {
        EncryptError::InsufficientSize(InsufficientSizeError { required_size }) => Some(required_size),
        EncryptError::EncryptExhausted => None,
    }
}

/// What `write` writes onto the end of `wire`, given as much room as it says it needs.
fn written(
    wire: &mut Vec<u8>,
    mut write: impl FnMut(&mut [u8]) -> Result<usize, Option<usize>>,
) -> Result<(), Unguarded> {
    let needed = match write(&mut []) {
        Ok(_) => return Ok(()),
        Err(Some(needed)) => needed,
        Err(None) => return Err(Unguarded),
    };
    let at = wire.len();
    wire.resize(at.saturating_add(needed), 0);
    let count = write(wire.get_mut(at..).unwrap_or_default()).map_err(|_| Unguarded)?;
    wire.truncate(at.saturating_add(count));
    Ok(())
}
