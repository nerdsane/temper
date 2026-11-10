//! What tonic does when a connection fails, over mutual TLS, with a server and a client of its own
//! and nothing of temperd's between them. The transport's design rests on these results, and a new
//! tonic could change them, so they run with the other checks. "No resend" is what these runs measured,
//! not a promise from tonic, so `net.rs` has to stay safe if tonic does resend.
mod common;

use common::{Authority, Proxy, proxies};
use std::collections::BTreeMap;
use std::convert::Infallible;
use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;
use temper_sdk::determinism::time;
use temperd_runtime::{TLS_NAME, Tls, spawn};
use tokio::net::TcpListener;
use tokio::runtime::Handle;
use tokio::sync::Notify;
use tonic::body::Body;
use tonic::server::{Grpc, NamedService, UnaryService};
use tonic::transport::server::TcpIncoming;
use tonic::transport::{
    Certificate, Channel, ClientTlsConfig, Endpoint, Identity, Server, ServerTlsConfig,
};
use tonic::{Code, Request, Response, Status};
use tonic_prost::ProstCodec;

#[derive(Clone, PartialEq, prost::Message)]
struct Msg {
    #[prost(uint64, tag = "1")]
    id: u64,
    /// The handler never answers.
    #[prost(bool, tag = "2")]
    hold: bool,
}

/// How many times the handler started for each call.
type Seen = Arc<Mutex<BTreeMap<u64, u64>>>;

#[derive(Clone)]
struct Service {
    seen: Seen,
    started: Arc<Notify>,
}
impl NamedService for Service {
    const NAME: &'static str = "exp.Exp";
}
struct Call(Service);
impl UnaryService<Msg> for Call {
    type Response = Msg;
    type Future = Pin<Box<dyn Future<Output = Result<Response<Msg>, Status>> + Send>>;
    fn call(&mut self, request: Request<Msg>) -> Self::Future {
        let service = self.0.clone();
        Box::pin(async move {
            let m = request.into_inner();
            *service.seen.lock().unwrap().entry(m.id).or_insert(0) += 1;
            service.started.notify_waiters();
            if m.hold {
                std::future::pending::<()>().await;
            }
            Ok(Response::new(m))
        })
    }
}
impl tower_service::Service<http::Request<Body>> for Service {
    type Response = http::Response<Body>;
    type Error = Infallible;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Infallible>> + Send>>;
    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        Poll::Ready(Ok(()))
    }
    fn call(&mut self, request: http::Request<Body>) -> Self::Future {
        let service = self.clone();
        Box::pin(async move {
            let mut grpc = Grpc::new(ProstCodec::<Msg, Msg>::default());
            Ok(grpc.unary(Call(service), request).await)
        })
    }
}

struct Setup {
    seen: Seen,
    started: Arc<Notify>,
    server: SocketAddr,
    tls: Tls,
}
impl Setup {
    /// A server with mutual TLS, on the runtime this runs on.
    async fn new() -> Self {
        let authority = Authority::new();
        let tls = authority.node();
        let seen = Seen::default();
        let started = Arc::new(Notify::new());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = listener.local_addr().unwrap();
        let router = Server::builder()
            .tls_config(
                ServerTlsConfig::new()
                    .identity(Identity::from_pem(&tls.certificate, &tls.key))
                    .client_ca_root(Certificate::from_pem(&tls.authority)),
            )
            .unwrap()
            .add_service(Service {
                seen: seen.clone(),
                started: started.clone(),
            });
        spawn::task(&Handle::current(), async move {
            let _ = router
                .serve_with_incoming(TcpIncoming::from(listener))
                .await;
        });
        Self {
            seen,
            started,
            server,
            tls,
        }
    }
    fn endpoint(&self, address: SocketAddr) -> Endpoint {
        Endpoint::from_shared(format!("https://{address}"))
            .unwrap()
            .tls_config(
                ClientTlsConfig::new()
                    .ca_certificate(Certificate::from_pem(&self.tls.authority))
                    .identity(Identity::from_pem(&self.tls.certificate, &self.tls.key))
                    .domain_name(TLS_NAME),
            )
            .unwrap()
            .connect_timeout(Duration::from_secs(5))
    }
    fn count(&self, id: u64) -> u64 {
        self.seen.lock().unwrap().get(&id).copied().unwrap_or(0)
    }
    fn proxy(&self) -> Proxy {
        Proxy::start(&Handle::current(), self.server)
    }
}

async fn call(channel: Channel, id: u64, hold: bool) -> Result<Msg, Status> {
    let mut grpc = tonic::client::Grpc::new(channel);
    grpc.ready()
        .await
        .map_err(|e| Status::unavailable(format!("not ready: {e}")))?;
    grpc.unary(
        Request::new(Msg { id, hold }),
        http::uri::PathAndQuery::from_static("/exp.Exp/Call"),
        ProstCodec::<Msg, Msg>::default(),
    )
    .await
    .map(Response::into_inner)
}

fn on_a_runtime<F: Future<Output = ()>>(test: impl FnOnce() -> F) {
    proxies().block_on(test());
}

/// A failed connect says so by itself, so it can stand as proof that nothing was sent.
#[test]
fn a_failed_connect_is_an_error_from_connect() {
    on_a_runtime(|| async {
        let setup = Setup::new().await;
        let closed = {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            listener.local_addr().unwrap()
        };
        let failed = setup.endpoint(closed).connect().await;
        println!("connect to a closed port: {:?}", failed.as_ref().err());
        assert!(failed.is_err());
        // A channel that connects when first used reports the same thing as a failed call, which
        // is why the transport never uses one.
        let lazy = setup.endpoint(closed).connect_lazy();
        let first = call(lazy, 1, false).await;
        println!("a lazy channel's first call: {:?}", first.as_ref().err());
        assert!(first.is_err());
    });
}

/// A call in flight when its connection goes fails, and its handler has run.
#[test]
fn a_cut_fails_the_call_in_flight_and_does_not_send_it_again() {
    on_a_runtime(|| async {
        let setup = Setup::new().await;
        let proxy = setup.proxy();
        let channel = setup.endpoint(proxy.address).connect().await.unwrap();
        call(channel.clone(), 100, false).await.unwrap();
        let started = setup.started.notified();
        let on = channel.clone();
        let flying = spawn::task(&Handle::current(), async move { call(on, 101, true).await });
        started.await;
        proxy.cut();
        let result = flying.await.unwrap();
        println!("a call in flight at a cut: {:?}", result.as_ref().err());
        assert!(result.is_err());
        assert_eq!(setup.count(101), 1);
    });
}

/// The next call on a channel that lost its connection connects again and works, with no sign of it.
/// This is why a call stays open to watch each connection.
#[test]
fn the_channel_reconnects_by_itself_after_a_cut() {
    on_a_runtime(|| async {
        let setup = Setup::new().await;
        let proxy = setup.proxy();
        let channel = setup.endpoint(proxy.address).connect().await.unwrap();
        call(channel.clone(), 200, false).await.unwrap();
        let before = proxy.accepted();
        proxy.cut();
        // At once, the channel may not have heard, and the call fails on the dead connection.
        let result = call(channel.clone(), 201, false).await;
        println!(
            "the next call right after a cut: {:?}, handler starts {}, connections opened {}",
            result.as_ref().err(),
            setup.count(201),
            proxy.accepted() - before
        );
        assert!(setup.count(201) <= 1);
        // Once it has heard, the next call connects again and works.
        let until = time::monotonic() + Duration::from_secs(1);
        while time::monotonic() < until {
            tokio::task::yield_now().await;
        }
        let result = call(channel.clone(), 202, false).await;
        println!(
            "the next call a second later: {:?}, handler starts {}, connections opened {}",
            result.as_ref().err(),
            setup.count(202),
            proxy.accepted() - before
        );
        assert!(result.is_ok());
        assert_eq!(setup.count(202), 1);
        assert!(proxy.accepted() > before, "it connected again by itself");
    });
}

/// With the far side gone for good, the next call on the channel fails, and its handler has not run.
/// Nothing tells the caller that, so a failed call never stands as proof.
#[test]
fn a_failed_reconnect_looks_like_any_other_failed_call() {
    on_a_runtime(|| async {
        let setup = Setup::new().await;
        let (gone, stop) = {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let server = setup.server;
            let (stop, mut stopped) = tokio::sync::watch::channel(());
            spawn::task(&Handle::current(), async move {
                let (mut client, _) = listener.accept().await.unwrap();
                let mut to = tokio::net::TcpStream::connect(server).await.unwrap();
                tokio::select! {
                    biased;
                    _ = stopped.changed() => {}
                    _ = tokio::io::copy_bidirectional(&mut client, &mut to) => {}
                }
            });
            (address, stop)
        };
        let channel = setup.endpoint(gone).connect().await.unwrap();
        call(channel.clone(), 300, false).await.unwrap();
        stop.send(()).unwrap();
        let until = time::monotonic() + Duration::from_secs(1);
        while time::monotonic() < until {
            tokio::task::yield_now().await;
        }
        let result = call(channel.clone(), 301, false).await;
        println!("the far side gone for good: {:?}", result.as_ref().err());
        assert!(result.is_err());
        assert_eq!(setup.count(301), 0);
    });
}

/// Keepalive ends a call on a connection that has stopped moving bytes, in about ping plus wait.
#[test]
fn keepalive_ends_a_call_when_the_network_stalls() {
    on_a_runtime(|| async {
        let setup = Setup::new().await;
        let proxy = setup.proxy();
        let channel = setup
            .endpoint(proxy.address)
            .http2_keep_alive_interval(Duration::from_millis(500))
            .keep_alive_timeout(Duration::from_millis(500))
            .keep_alive_while_idle(true)
            .connect()
            .await
            .unwrap();
        call(channel.clone(), 400, false).await.unwrap();
        let started = setup.started.notified();
        let on = channel.clone();
        let flying = spawn::task(&Handle::current(), async move { call(on, 401, true).await });
        started.await;
        proxy.stall_up(true);
        proxy.stall_down(true);
        let began = time::monotonic();
        let result = flying.await.unwrap();
        let took = time::monotonic() - began;
        println!(
            "keepalive of 500 + 500 ms: {:?} after {took:?}",
            result.as_ref().err()
        );
        assert!(result.is_err());
        assert!(took < Duration::from_secs(10), "{took:?}");
        assert_eq!(setup.count(401), 1);
    });
}

/// How long one round of the racing cuts may wait for its call. A round takes well under a second.
const ROUND_LIMIT: Duration = Duration::from_secs(120);

/// Thousands of calls racing cuts. Tonic never sent one twice in these runs, and each failed call
/// may have run, which is what the sender is told.
#[test]
fn calls_racing_cuts_were_not_sent_twice() {
    on_a_runtime(|| async {
        let setup = Setup::new().await;
        let proxy = setup.proxy();
        let channel = setup.endpoint(proxy.address).connect().await.unwrap();
        call(channel.clone(), 500, false).await.unwrap();
        let mut outcomes: BTreeMap<String, u64> = BTreeMap::new();
        let (mut most, mut ok_with_no_start, mut failed_that_started) = (0, 0, 0);
        for round in 0..2_000_u64 {
            let id = 1_000 + round;
            let on = channel.clone();
            let started = setup.started.notified();
            let mut task =
                spawn::task(&Handle::current(), async move { call(on, id, false).await });
            let mut ended = None;
            if round % 4 == 0 {
                // A cut at a set time mostly lands before the handler starts or after the reply.
                let until = time::monotonic() + Duration::from_micros(round % 5 * 40);
                while time::monotonic() < until {
                    tokio::task::yield_now().await;
                }
                proxy.cut();
            } else if round % 4 == 1 {
                // This cut races the reply, so the handler has run when the call fails. The call may
                // also fail first, on a connection the last cut ended.
                tokio::select! {
                    () = started => proxy.cut(),
                    result = &mut task => ended = Some(result),
                    () = tokio::time::sleep(ROUND_LIMIT) => {
                        panic!("round {round}: the call neither started nor ended in {ROUND_LIMIT:?}")
                    }
                }
            }
            // A call has no deadline of its own, so a round that waits this long fails by name
            // and does not hang.
            let result = match ended {
                Some(result) => result,
                None => tokio::time::timeout(ROUND_LIMIT, task)
                    .await
                    .unwrap_or_else(|_| {
                        panic!("round {round}: the call had no end in {ROUND_LIMIT:?}")
                    }),
            }
            .unwrap();
            let until = time::monotonic() + Duration::from_millis(1);
            while time::monotonic() < until {
                tokio::task::yield_now().await;
            }
            let starts = setup.count(id);
            most = most.max(starts);
            ok_with_no_start += u64::from(result.is_ok() && starts == 0);
            failed_that_started += u64::from(result.is_err() && starts >= 1);
            let key = match &result {
                Ok(_) => Code::Ok,
                Err(status) => status.code(),
            };
            *outcomes.entry(format!("{key:?}")).or_insert(0) += 1;
        }
        println!(
            "2,000 calls racing cuts over mutual TLS: {outcomes:?}, most starts of one call {most}, \
             failed calls whose handler started {failed_that_started}, ok calls with no start \
             {ok_with_no_start}"
        );
        assert_eq!(most, 1);
        assert_eq!(ok_with_no_start, 0);
        assert!(failed_that_started > 0, "no cut caught a call after it ran");
    });
}
