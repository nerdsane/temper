//! The door's client on this host's OS sockets, under `checks/44-real-socket`. Each far side is a TCP
//! listener on loopback that hears one call and answers it with the bytes named here. A scenario runs the
//! client over the simulator's network, so only this runs `OsNetwork`, and the replies no scenario's far side
//! sends. Its TLS far sides are rustls's own server, with certificates the script made with openssl, so the
//! client's TLS meets a server and a certificate it did not make, on an OS socket, with this host's randomness
//! and clock (decision 143, item 12). The script's first argument is the directory those certificates are in.
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::pin::pin;
use std::process::ExitCode;
use std::sync::{Arc, mpsc};
use std::task::{Context, Poll, Waker};
use std::thread;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use temper_egress::authorities::{Authorities, NotAnAuthority};
use temper_egress::client::{
    Addresses, Bounds, Client, ClientError, ConnectRefused, Method, OutsideConnections, Reply, Request, Target,
};
use temper_egress::secret::door::send_with_keys;
use temper_egress::secret::inbound::{matches, presented};
use temper_io::net::{CertificateRefused, NetError};
use temper_ir::errors::InputError;
use temper_ir::kinds::door::KeyPlace;
use temper_ir::limits::{EFFECT_FIRST_RESEND_WAIT, REPLY_THROUGH_THE_DOOR};
use temper_ir::values::Name;

/// A loopback call, in the time a silent far side gets.
const BOUNDS: Bounds = Bounds {
    reply: REPLY_THROUGH_THE_DOOR,
    step: EFFECT_FIRST_RESEND_WAIT,
    addresses: Addresses::Any,
};
const OK_HEAD: &str = "HTTP/1.1 200 OK\r\n";
const END_OF_HEAD: &[u8] = b"\r\n\r\n";

/// The OS network, which completes each step before it returns, so a future is never left waiting.
fn finished<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
    }
}

fn target(text: &str) -> Target {
    Target::parse(text).unwrap_or_else(|refused| panic!("{text} is a target: {refused:?}"))
}

fn plain_get(target: &Target) -> Request<'_> {
    Request {
        method: Method::Get,
        target,
        headers: &[],
        body: &[],
    }
}

/// A listener that hears one request's head, answers `reply` and closes. It gives what it heard.
fn far_side(reply: String) -> (SocketAddr, thread::JoinHandle<Vec<u8>>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port on loopback");
    let address = listener.local_addr().expect("a listener has an address");
    let hearing = thread::spawn(move || {
        let (mut socket, _) = listener.accept().expect("the call arrives");
        let heard = head_from(&mut socket);
        socket.write_all(reply.as_bytes()).expect("the far side answers");
        heard
    });
    (address, hearing)
}

fn head_from(socket: &mut impl Read) -> Vec<u8> {
    let mut heard = Vec::new();
    let mut bytes = [0; 1024];
    while !heard.windows(END_OF_HEAD.len()).any(|window| window == END_OF_HEAD) {
        let count = socket.read(&mut bytes).expect("the call can be read");
        if count == 0 {
            break;
        }
        heard.extend_from_slice(&bytes[..count]);
    }
    heard
}

/// What the client makes of `reply` over an OS socket, and what the far side heard from it.
fn over_a_socket(reply: &str) -> (Result<Reply, ClientError>, Vec<u8>) {
    let (address, hearing) = far_side(reply.to_string());
    let target = target(&format!("http://{address}/asked?for=this"));
    let result = finished(trusting_none().send(&plain_get(&target), BOUNDS));
    (result, hearing.join().expect("the far side ends"))
}

/// A node's client whose operator named no authority, which reaches no https address.
fn trusting_none() -> Client {
    Client::on_this_host(&Authorities::none(), &OutsideConnections::default())
}

/// A node's client that trusts the authority in this file.
fn trusting(keys: &str, authority: &str) -> Result<Client, NotAnAuthority> {
    let pem = std::fs::read_to_string(format!("{keys}/{authority}.pem")).expect("the script made the authority");
    Authorities::from_pem(&pem).map(|trusted| Client::on_this_host(&trusted, &OutsideConnections::default()))
}

/// A TLS server on loopback, rustls's own, that shows the certificate in `{name}.pem` to one connection,
/// reads one request's head and answers `reply`, then says TLS's last word and closes. It gives what it heard,
/// or nothing if the handshake did not finish.
fn tls_far_side(keys: &str, name: &str, reply: &'static str) -> (SocketAddr, thread::JoinHandle<Vec<u8>>) {
    let chain: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(format!("{keys}/{name}.pem"))
        .expect("the script made the certificate")
        .collect::<Result<_, _>>()
        .expect("the certificate reads");
    let key = PrivateKeyDer::from_pem_file(format!("{keys}/{name}-key.pem")).expect("the key reads");
    let config = ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .expect("ring's versions")
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .expect("a certificate and its key");
    let config = Arc::new(config);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port on loopback");
    let address = listener.local_addr().expect("a listener has an address");
    let hearing = thread::spawn(move || {
        let (socket, _) = listener.accept().expect("the call arrives");
        let session = ServerConnection::new(config).expect("a server session");
        let mut stream = StreamOwned::new(session, socket);
        let mut heard = Vec::new();
        let mut bytes = [0; 1024];
        // A handshake the client refused ends this read in an error, with nothing heard.
        while !heard.windows(END_OF_HEAD.len()).any(|window| window == END_OF_HEAD) {
            match stream.read(&mut bytes) {
                Ok(0) | Err(_) => break,
                Ok(count) => heard.extend_from_slice(&bytes[..count]),
            }
        }
        if !heard.is_empty() {
            drop(stream.write_all(reply.as_bytes()));
            stream.conn.send_close_notify();
            drop(stream.flush());
        }
        heard
    });
    (address, hearing)
}

/// What a TLS call to that far side comes to, by `client`, and what the far side heard.
fn over_tls(client: &Client, keys: &str, name: &str) -> (Result<(u16, String), ClientError>, Vec<u8>) {
    let (address, hearing) = tls_far_side(keys, name, "HTTP/1.1 200 OK\r\ncontent-length: 6\r\n\r\nsealed");
    let target = target(&format!("https://127.0.0.1:{}/over?tls=yes", address.port()));
    let got = body_of(&finished(client.send(&plain_get(&target), BOUNDS)));
    (got, hearing.join().expect("the far side ends"))
}

fn body_of(result: &Result<Reply, ClientError>) -> Result<(u16, String), ClientError> {
    match result {
        Ok(reply) => Ok((reply.status, String::from_utf8_lossy(&reply.body).into_owned())),
        Err(error) => Err(*error),
    }
}

fn malformed(reading: &'static str) -> ClientError {
    ClientError::Reply(InputError::Malformed { reading })
}

fn main() -> ExitCode {
    let mut broken = false;
    let mut expect = |what: &str, holds: bool, said: String| {
        if !holds {
            println!("real-socket: {what}: {said}");
            broken = true;
        }
    };

    // ---- what a far side sends, on an OS socket ----
    let replies = [
        (
            "a body of a stated length",
            format!("{OK_HEAD}content-length: 5\r\n\r\nhello"),
            Ok((200, "hello".to_string())),
        ),
        (
            "a body that ends when the far side closes",
            format!("{OK_HEAD}\r\nto the very end"),
            Ok((200, "to the very end".to_string())),
        ),
        (
            "a chunked body, an extension and a trailer among it",
            format!("{OK_HEAD}transfer-encoding: chunked\r\n\r\n5;name=value\r\nhello\r\n1\r\n!\r\n0\r\ntrailer: x\r\n\r\n"),
            Ok((200, "hello!".to_string())),
        ),
        (
            "a chunk's size that is no number",
            format!("{OK_HEAD}transfer-encoding: chunked\r\n\r\nnope\r\n"),
            Err(malformed("a chunk's size")),
        ),
        (
            "a chunk with no end after it",
            format!("{OK_HEAD}transfer-encoding: chunked\r\n\r\n1\r\nab\r\n"),
            Err(malformed("the end of a chunk")),
        ),
        (
            "a reply that stops inside its first line",
            "HTTP/1.1 200".to_string(),
            Err(malformed("a reply that ended inside a line")),
        ),
    ];
    for (what, reply, wanted) in replies {
        let (result, heard) = over_a_socket(&reply);
        let got = body_of(&result);
        expect(what, got == wanted, format!("{got:?}"));
        expect(
            "what the far side heard",
            heard.starts_with(b"GET /asked?for=this HTTP/1.1\r\n"),
            String::from_utf8_lossy(&heard).into_owned(),
        );
    }

    // ---- connecting ----
    let client = trusting_none();
    let (address, hearing) = far_side(format!("{OK_HEAD}content-length: 0\r\n\r\n"));
    let named = target(&format!("http://localhost:{}/", address.port()));
    let got = body_of(&finished(client.send(&plain_get(&named), BOUNDS)));
    expect("a name this host's resolver knows", got == Ok((200, String::new())), format!("{got:?}"));
    hearing.join().expect("the far side ends");

    let closed = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .and_then(|listener| listener.local_addr())
        .expect("a port on loopback");
    let gone = target(&format!("http://{closed}/"));
    let got = finished(client.send(&plain_get(&gone), BOUNDS)).map(|_| ());
    expect(
        "nothing listening",
        got == Err(ClientError::NotConnected(NetError::Refused)),
        format!("{got:?}"),
    );

    // ---- TLS, against a server and certificates the client did not make ----
    let keys = std::env::args().nth(1).expect("the script names its certificates' directory");
    let trusted = trusting(&keys, "authority").expect("the authority is one certificate");
    let (got, heard) = over_tls(&trusted, &keys, "good");
    expect("an https call to a certificate the operator's authority signed", got == Ok((200, "sealed".to_string())), format!("{got:?}"));
    expect(
        "what the far side heard, once its handshake was done",
        heard.starts_with(b"GET /over?tls=yes HTTP/1.1\r\nhost: 127.0.0.1:"),
        String::from_utf8_lossy(&heard).into_owned(),
    );
    let refusals = [
        ("a client whose operator named no authority", trusting_none(), "good", NetError::Certificate(CertificateRefused::Untrusted)),
        ("a certificate no authority it trusts signed", trusting(&keys, "authority").expect("one certificate"), "stranger", NetError::Certificate(CertificateRefused::Untrusted)),
        ("a certificate for another name", trusting(&keys, "authority").expect("one certificate"), "other", NetError::Certificate(CertificateRefused::OtherName)),
        ("a certificate whose time has ended", trusting(&keys, "authority").expect("one certificate"), "expired", NetError::Certificate(CertificateRefused::Expired)),
    ];
    for (what, by, name, why) in refusals {
        let (got, heard) = over_tls(&by, &keys, name);
        expect(what, got == Err(ClientError::NotConnected(why)), format!("{got:?}"));
        expect(&format!("{what}: the far side heard no request"), heard.is_empty(), String::from_utf8_lossy(&heard).into_owned());
    }
    expect(
        "an authority file that holds a block that is no certificate",
        Authorities::from_pem("-----BEGIN CERTIFICATE-----\nbm90IGEgY2VydGlmaWNhdGU=\n-----END CERTIFICATE-----\n").is_err(),
        "taken".to_string(),
    );
    // The roots every node is given when its operator names none (deploy/roots/mozilla.pem): one block TLS takes as no
    // authority would leave a node that will not serve, so each must be one.
    expect(
        "the public roots a node is given by default are each an authority",
        Authorities::from_pem(include_str!("../../deploy/roots/mozilla.pem")).is_ok(),
        "refused".to_string(),
    );

    // A far side that speaks plain HTTP to a TLS handshake, one that takes the handshake's first flight and closes,
    // and one that takes it and never answers: none is a reply, and nothing of the request left.
    for (what, answers, holds_it, wanted) in [
        ("a far side that answers TLS in plain HTTP", true, false, NetError::Handshake),
        ("a far side that closes after the client's first flight", false, false, NetError::Closed),
        ("a far side that never answers the client's first flight", false, true, NetError::TimedOut),
    ] {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port on loopback");
        let at = listener.local_addr().expect("a listener has an address");
        let (done, finish) = mpsc::channel::<()>();
        let cutting = thread::spawn(move || {
            let (mut held, _) = listener.accept().expect("the call arrives");
            let mut first = [0; 512];
            drop(held.read(&mut first));
            if answers {
                drop(held.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n"));
            }
            if holds_it {
                let _ = finish.recv();
            }
            drop(held);
        });
        let cut = target(&format!("https://127.0.0.1:{}/", at.port()));
        let got = finished(trusted.send(&plain_get(&cut), BOUNDS)).map(|_| ());
        expect(what, got == Err(ClientError::NotConnected(wanted)), format!("{got:?}"));
        drop(done.send(()));
        cutting.join().expect("the far side ends");
    }

    let local = target("http://127.0.0.1/");
    let public_only = Bounds {
        addresses: Addresses::PublicOnly,
        ..BOUNDS
    };
    let got = finished(client.send(&plain_get(&local), public_only)).map(|_| ());
    expect(
        "a call that may reach public addresses alone",
        matches!(got, Err(ClientError::Connect(ConnectRefused::Private(_)))),
        format!("{got:?}"),
    );

    // A far side that hears the call and never answers: the wait is the one given, on the wall clock.
    let silent = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port on loopback");
    let at = silent.local_addr().expect("a listener has an address");
    let (done, finish) = mpsc::channel();
    let holding = thread::spawn(move || {
        let held = silent.accept().expect("the call arrives");
        let _ = finish.recv();
        drop(held);
    });
    let quiet = target(&format!("http://{at}/"));
    let got = finished(client.send(&plain_get(&quiet), BOUNDS)).map(|_| ());
    expect(
        "a far side that never answers",
        got == Err(ClientError::Lost(NetError::TimedOut)),
        format!("{got:?}"),
    );
    done.send(()).expect("the far side still holds the call");
    holding.join().expect("the far side ends");

    // ---- a key's two crossings ----
    let handle = || Name::parse("the_key").expect("a plain name");
    let (address, hearing) = far_side(format!("{OK_HEAD}content-length: 0\r\n\r\n"));
    let keyed = target(&format!("http://{address}/"));
    let key = presented(handle(), b"sekret".to_vec());
    let place = KeyPlace::HeaderOf {
        destination: Name::parse("far").expect("a plain name"),
        header: "authorization".into(),
        prefix: "Bearer ".into(),
    };
    let got = body_of(&finished(send_with_keys(&client, &plain_get(&keyed), &[(&place, &key)], BOUNDS)));
    expect("a call with a key attached", got == Ok((200, String::new())), format!("{got:?}"));
    let heard = String::from_utf8_lossy(&hearing.join().expect("the far side ends")).into_owned();
    expect(
        "the key in the header it was given",
        heard.contains("\r\nauthorization: Bearer sekret\r\n"),
        heard.clone(),
    );

    for (what, bytes, wanted) in [
        ("the same bytes", b"sekret".to_vec(), true),
        ("one byte different", b"sekreT".to_vec(), false),
        ("a prefix of it", b"sek".to_vec(), false),
        ("longer than it", b"sekret!".to_vec(), false),
        ("nothing", Vec::new(), false),
    ] {
        let said = matches(&presented(handle(), bytes), &key);
        expect(what, said == wanted, format!("matches said {said}"));
    }

    if broken { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
