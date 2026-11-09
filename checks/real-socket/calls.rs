//! The door's client on this host's real sockets, under `checks/44-real-socket`. Each far side is a real
//! listener on loopback that hears one call and answers it with the bytes named here. A scenario runs the
//! client over the simulator's network, so only this runs `OsNetwork`, and the replies no scenario's far side
//! sends.
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::pin::pin;
use std::process::ExitCode;
use std::sync::mpsc;
use std::task::{Context, Poll, Waker};
use std::thread;

use temper_egress::client::{Addresses, Bounds, Client, ClientError, ConnectRefused, Method, Reply, Request, Target};
use temper_egress::secret::door::send_with_key;
use temper_egress::secret::inbound::{matches, presented};
use temper_io::net::NetError;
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

/// The real network, which completes each step before it returns, so a future is never left waiting.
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

/// What the client makes of `reply` over a real socket, and what the far side heard from it.
fn over_a_socket(reply: &str) -> (Result<Reply, ClientError>, Vec<u8>) {
    let (address, hearing) = far_side(reply.to_string());
    let target = target(&format!("http://{address}/asked?for=this"));
    let result = finished(Client::on_this_host().send(&plain_get(&target), BOUNDS));
    (result, hearing.join().expect("the far side ends"))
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

    // ---- what a far side sends, on a real socket ----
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
    let client = Client::on_this_host();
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

    let tls = target("https://127.0.0.1/");
    let got = finished(client.send(&plain_get(&tls), BOUNDS)).map(|_| ());
    expect(
        "this network has no TLS, so https is never made plain",
        got == Err(ClientError::NotConnected(NetError::NoTls)),
        format!("{got:?}"),
    );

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

    // A far side that hears the call and never answers: the wait is the one given, on the real clock.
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
    let got = body_of(&finished(send_with_key(
        &client,
        &plain_get(&keyed),
        &KeyPlace::HeaderOf {
            destination: Name::parse("far").expect("a plain name"),
            header: "authorization".into(),
            prefix: "Bearer ".into(),
        },
        &key,
        BOUNDS,
    )));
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
