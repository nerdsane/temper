//! What the real network tests share: a certificate authority, a proxy a test can cut or stall, and
//! a thread group for the proxies.
#![allow(dead_code)]
use rcgen::{
    BasicConstraints, CertificateParams, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose,
};
use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use temper_sdk::determinism::time;
use temperd_messaging::wire::{Answer, Envelope, envelope};
use temperd_runtime::{TLS_NAME, Tls, spawn};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::{Builder, Handle, Runtime};
use tokio::sync::watch;
use tonic::Request;
use tonic::transport::{Certificate, ClientTlsConfig, Endpoint};
use tonic_prost::ProstCodec;

/// A new directory of its own. Copies of a test can run at once, and the clock here starts at zero
/// in each process, so only creating the directory can show that its name is free.
#[must_use]
pub fn scratch_dir(prefix: &str, name: &str) -> PathBuf {
    let parent = std::env::temp_dir();
    fs::create_dir_all(&parent).unwrap();
    let mut number = time::monotonic().as_nanos();
    loop {
        let dir = parent.join(format!("{prefix}-{number}-{name}"));
        match fs::create_dir(&dir) {
            Ok(()) => return dir,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => number += 1,
            Err(e) => panic!("{}: {e}", dir.display()),
        }
    }
}

/// The threads the proxies run on.
#[must_use]
pub fn proxies() -> Runtime {
    temperd_runtime::net::use_ring();
    Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("test-proxies")
        .enable_all()
        .build()
        .unwrap()
}

/// An authority made for one test.
pub struct Authority {
    params: CertificateParams,
    key: KeyPair,
    pub pem: Vec<u8>,
}
impl Authority {
    #[must_use]
    pub fn new() -> Self {
        let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        let key = KeyPair::generate().unwrap();
        let pem = params.self_signed(&key).unwrap().pem().into_bytes();
        Self { params, key, pem }
    }
    /// A node's identity from this authority, and this authority as the only one it trusts.
    #[must_use]
    pub fn node(&self) -> Tls {
        let (certificate, key) = self.identity();
        Tls {
            authority: self.pem.clone(),
            certificate,
            key,
        }
    }
    /// A certificate and its key, in PEM.
    #[must_use]
    pub fn identity(&self) -> (Vec<u8>, Vec<u8>) {
        let mut params = CertificateParams::new(vec![TLS_NAME.to_owned()]).unwrap();
        params.extended_key_usages = vec![
            ExtendedKeyUsagePurpose::ServerAuth,
            ExtendedKeyUsagePurpose::ClientAuth,
        ];
        let key = KeyPair::generate().unwrap();
        let issuer = Issuer::from_params(&self.params, &self.key);
        let certificate = params.signed_by(&key, &issuer).unwrap();
        (
            certificate.pem().into_bytes(),
            key.serialize_pem().into_bytes(),
        )
    }
}

/// Forwards bytes to a server. `cut` closes every connection, and a stall stops the bytes one way and
/// leaves the sockets open, as a peer that has stopped reading does.
#[derive(Clone)]
pub struct Proxy {
    pub address: SocketAddr,
    cut: watch::Sender<u64>,
    /// Client to server.
    stall_up: watch::Sender<bool>,
    /// Server to client.
    stall_down: watch::Sender<bool>,
    accepted: Arc<AtomicU64>,
}
impl Proxy {
    /// Forward whatever connects to `to`, on these threads.
    #[must_use]
    pub fn start(on: &Handle, to: SocketAddr) -> Self {
        let std = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        std.set_nonblocking(true).unwrap();
        let address = std.local_addr().unwrap();
        let (cut, _) = watch::channel(0);
        let (stall_up, _) = watch::channel(false);
        let (stall_down, _) = watch::channel(false);
        let proxy = Self {
            address,
            cut,
            stall_up,
            stall_down,
            accepted: Arc::new(AtomicU64::new(0)),
        };
        let run = proxy.clone();
        let handle = on.clone();
        spawn::task(on, async move {
            let listener = TcpListener::from_std(std).unwrap();
            loop {
                // A failed accept, out of files or buffers on a loaded machine, would end this loop
                // for good, and every later connect would wait in the backlog for a handshake nobody
                // answers. It is said, and the loop goes on.
                let (client, _) = match listener.accept().await {
                    Ok(accepted) => accepted,
                    Err(error) => {
                        eprintln!("proxy: an accept failed, and the proxy goes on: {error}");
                        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                        continue;
                    }
                };
                run.accepted.fetch_add(1, Ordering::SeqCst);
                let this = run.clone();
                spawn::task(&handle, this.carry(client, to));
            }
        });
        proxy
    }
    async fn carry(self, mut client: TcpStream, to: SocketAddr) {
        let mut cutting = self.cut.subscribe();
        let Ok(mut server) = TcpStream::connect(to).await else {
            return;
        };
        let (mut client_read, mut client_write) = client.split();
        let (mut server_read, mut server_write) = server.split();
        tokio::select! {
            _ = cutting.changed() => {}
            () = copy(&mut client_read, &mut server_write, self.stall_up.subscribe()) => {}
            () = copy(&mut server_read, &mut client_write, self.stall_down.subscribe()) => {}
        }
    }
    /// Close every connection that is open now. New ones still get through.
    pub fn cut(&self) {
        self.cut.send_modify(|c| *c += 1);
    }
    pub fn stall_up(&self, stalled: bool) {
        self.stall_up.send_replace(stalled);
    }
    pub fn stall_down(&self, stalled: bool) {
        self.stall_down.send_replace(stalled);
    }
    #[must_use]
    pub fn accepted(&self) -> u64 {
        self.accepted.load(Ordering::SeqCst)
    }
}

async fn copy(
    from: &mut (impl AsyncRead + Unpin),
    to: &mut (impl AsyncWrite + Unpin),
    mut stalled: watch::Receiver<bool>,
) {
    let mut buffer = vec![0; 16 * 1024];
    loop {
        let Ok(read) = from.read(&mut buffer).await else {
            return;
        };
        if read == 0 {
            return;
        }
        while *stalled.borrow_and_update() {
            if stalled.changed().await.is_err() {
                return;
            }
        }
        if to.write_all(&buffer[..read]).await.is_err() {
            return;
        }
    }
}

/// What a client hears that knows the authority and shows no certificate, and one with no TLS.
pub async fn without_a_certificate(
    address: &str,
    authority: Vec<u8>,
    body: Vec<u8>,
) -> (String, String) {
    let tls = ClientTlsConfig::new()
        .ca_certificate(Certificate::from_pem(authority))
        .domain_name(TLS_NAME);
    let with_tls = Endpoint::from_shared(format!("https://{address}"))
        .unwrap()
        .tls_config(tls)
        .unwrap();
    let plain = Endpoint::from_shared(format!("http://{address}")).unwrap();
    (
        one_call(with_tls, body.clone()).await,
        one_call(plain, body).await,
    )
}

async fn one_call(endpoint: Endpoint, body: Vec<u8>) -> String {
    let channel = match endpoint.connect().await {
        Ok(channel) => channel,
        Err(e) => return format!("failed to open: {e}"),
    };
    let mut grpc = tonic::client::Grpc::new(channel);
    if let Err(e) = grpc.ready().await {
        return format!("failed before the call: {e}");
    }
    let envelope = Envelope {
        sender_node: 9,
        sender_boot: 1,
        sequence: 1,
        actor: "a".to_owned(),
        wants_reply: true,
        limit_ms: None,
        may_wait_for_room: true,
        kind: Some(envelope::Kind::Body(body)),
        attempt: 0,
    };
    let called = grpc
        .unary(
            Request::new(envelope),
            http::uri::PathAndQuery::from_static("/temperd.Messaging/Send"),
            ProstCodec::<Envelope, Answer>::default(),
        )
        .await;
    match called {
        Ok(_) => "answered".to_owned(),
        Err(status) => format!("failed the call: {status}"),
    }
}
