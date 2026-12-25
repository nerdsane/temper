//! The gRPC transport under Messaging: mutual TLS, keepalive, and a thread group of its own.
//!
//! Proof that a message did not run comes from one place. An explicit `Endpoint::connect` that fails
//! becomes `OpenFailed`, and a message is sent only on a connection that opened this way. Any failed
//! call counts as `Broke`, whatever its status says, because a call that failed may have run.
//!
//! tonic reconnects a channel by itself, and a caller cannot see that from the channel. So a call
//! named `Watch` stays open for the life of each connection, and its end is how a node hears that an
//! idle connection has broken. A broken channel is dropped, and the next message opens a new one with
//! `connect`, whose failure is the proof. `crates/runtime/tests/tonic_behaviour.rs` records what tonic
//! does in each of these cases. A message sent in the moment between a break and its news goes once
//! on whatever the channel does next, and the sender hears the unknown error if that fails.
//!
//! The core thread owns the connections, so results come back on its channel and nothing here takes a
//! lock. A result names the connection it is about, and one about a connection that has gone is
//! dropped, because the core would read it as news about the connection it has now.
use crate::spawn;
use http::uri::PathAndQuery;
use std::collections::BTreeMap;
use std::convert::Infallible;
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;
use temperd_execution::RefuseReason;
use temperd_messaging::router::Input;
use temperd_messaging::wire::{Answer, Envelope};
use temperd_messaging::{Config, WireId};
use temperd_ownership::Process;
use tokio::runtime::{Builder, Handle, Runtime as Tokio};
use tokio::sync::oneshot;
use tokio::task::AbortHandle;
use tonic::body::Body;
use tonic::server::{Grpc as ServerGrpc, NamedService, UnaryService};
use tonic::transport::server::TcpIncoming;
use tonic::transport::{
    Certificate, Channel, ClientTlsConfig, Endpoint, Identity, Server, ServerTlsConfig,
};
use tonic::{Request, Response, Status};
use tonic_prost::ProstCodec;

/// The name every node's certificate carries. Lease addresses change, and the authority is what a
/// peer has to prove, so nodes check this name and not an address.
pub const TLS_NAME: &str = "temperd";
const SERVICE: &str = "temperd.Messaging";
const SEND_PATH: &str = "/temperd.Messaging/Send";
const WATCH_PATH: &str = "/temperd.Messaging/Watch";
/// What an envelope adds to the limit on a message's body.
const ENVELOPE_BYTES: usize = 64 * 1024;
/// Above the 10,000 waiting sends a peer can have, so no message stalls waiting for a stream.
const MAX_STREAMS: u32 = 20_000;
/// How many calls a connection can hold before they wait for its task to take them.
const CHANNEL_BUFFER: usize = 20_000;
/// A whole message fits in one stream's window, so a large one needs no round trip to finish.
const STREAM_WINDOW: u32 = 4 * 1024 * 1024 + ENVELOPE_BYTES as u32;
/// h2 closes a connection when small DATA frames sit unread past a budget, at about 256 bytes each,
/// and the budget is half this window. tonic gives no other way to set it. The default of 64 KiB
/// allows about 100 frames, so a burst of small messages closed the connection and every call on it.
/// This allows the 10,000 a peer may have waiting.
const CONNECTION_WINDOW: u32 = 16 * 1024 * 1024;

/// Installs `aws-lc-rs` (with hybrid post-quantum `X25519MLKEM768` preferred in TLS 1.3) as the
/// process-wide `rustls` crypto provider when multiple providers are compiled into the workspace.
/// Only the first call in a process does anything.
pub fn use_aws_lc() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
}

/// Transport for both directions of peer RPC. There is no negotiation or fallback.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PeerTransport {
    #[default]
    MutualTls,
    /// Unauthenticated HTTP/2. Use only on a separately protected network.
    Plaintext,
}

impl PeerTransport {
    pub(crate) fn validate(self, tls: &Tls) -> io::Result<()> {
        let absent = [
            tls.authority.is_empty(),
            tls.certificate.is_empty(),
            tls.key.is_empty(),
        ];
        match self {
            Self::MutualTls if absent.contains(&true) => Err(io::Error::other(
                "mutual TLS requires authority, certificate and key",
            )),
            Self::Plaintext if absent.contains(&false) => Err(io::Error::other(
                "plaintext peer transport conflicts with TLS credentials",
            )),
            _ => Ok(()),
        }
    }
}

/// PEM files. The authority is the only one this node trusts, for what it connects to and for what
/// connects to it.
#[derive(Clone, Debug)]
pub struct Tls {
    pub authority: Vec<u8>,
    pub certificate: Vec<u8>,
    pub key: Vec<u8>,
}

/// What a node needs to take part in Messaging.
#[derive(Debug)]
pub struct MessagingOptions {
    pub config: Config,
    /// This node's port, already bound, so that its address can go in `Options`.
    pub listener: std::net::TcpListener,
    pub tls: Tls,
    /// How long a connection sits quiet before a ping, and how long a ping waits for its answer. The
    /// two together are how long a peer that has stopped answering can hold a wait.
    pub ping_after: Duration,
    pub ping_wait: Duration,
    pub threads: usize,
}
impl MessagingOptions {
    #[must_use]
    pub fn new(listener: std::net::TcpListener, tls: Tls) -> Self {
        Self {
            config: Config::default(),
            listener,
            tls,
            ping_after: Duration::from_secs(10),
            ping_wait: Duration::from_secs(10),
            threads: 2,
        }
    }
}

/// What the transport's tasks tell the core thread.
pub(crate) enum Report {
    Opened {
        peer: u64,
        generation: u64,
        channel: Channel,
    },
    OpenFailed {
        peer: u64,
        generation: u64,
    },
    Broke {
        peer: u64,
        generation: u64,
    },
    Answered {
        id: WireId,
        answer: Answer,
    },
    Arrived {
        stream: u64,
        envelope: Envelope,
        reply: oneshot::Sender<Answer>,
    },
}
impl std::fmt::Debug for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Opened { peer, .. } => write!(f, "Opened({peer})"),
            Self::OpenFailed { peer, .. } => write!(f, "OpenFailed({peer})"),
            Self::Broke { peer, .. } => write!(f, "Broke({peer})"),
            Self::Answered { id, .. } => write!(f, "Answered({id:?})"),
            Self::Arrived { stream, .. } => write!(f, "Arrived({stream})"),
        }
    }
}

pub(crate) type Reporter = Arc<dyn Fn(Report) + Send + Sync>;

enum Link {
    Opening(u64),
    Open {
        generation: u64,
        channel: Channel,
        watch: AbortHandle,
    },
}
impl Link {
    const fn generation(&self) -> u64 {
        match self {
            Self::Opening(generation) | Self::Open { generation, .. } => *generation,
        }
    }
}
impl Drop for Link {
    fn drop(&mut self) {
        // The watch holds the channel, which holds the socket.
        if let Self::Open { watch, .. } = self {
            watch.abort();
        }
    }
}

/// The connections this node has opened, and the answers it owes.
pub(crate) struct Transport {
    runtime: Option<Tokio>,
    tls: Option<ClientTlsConfig>,
    ping_after: Duration,
    ping_wait: Duration,
    open_ms: u64,
    report: Reporter,
    links: BTreeMap<u64, Link>,
    next_generation: u64,
    owed: BTreeMap<u64, oneshot::Sender<Answer>>,
}

impl Transport {
    /// Start the thread group and listen. `queued` and `queue_limit` are the core thread's queue,
    /// which a flood of arrivals must not outrun, because the lease's results queue behind them.
    pub(crate) fn start(
        node: u64,
        options: MessagingOptions,
        mode: PeerTransport,
        report: Reporter,
        queued: Arc<AtomicU64>,
        queue_limit: u64,
    ) -> io::Result<Self> {
        use_aws_lc();
        let runtime = Builder::new_multi_thread()
            .worker_threads(options.threads.max(1))
            .thread_name(format!("temperd-net-{node}"))
            .enable_all()
            .build()?;
        mode.validate(&options.tls)?;
        let (server, tls) = match mode {
            PeerTransport::Plaintext => (Server::builder(), None),
            PeerTransport::MutualTls => {
                let identity = Identity::from_pem(&options.tls.certificate, &options.tls.key);
                let authority = Certificate::from_pem(&options.tls.authority);
                let server = Server::builder()
                    .tls_config(
                        ServerTlsConfig::new()
                            .identity(identity.clone())
                            .client_ca_root(authority.clone()),
                    )
                    .map_err(io::Error::other)?;
                let client = ClientTlsConfig::new()
                    .ca_certificate(authority)
                    .identity(identity)
                    .domain_name(TLS_NAME);
                (server, Some(client))
            }
        };
        let server = server
            .http2_keepalive_interval(Some(options.ping_after))
            .http2_keepalive_timeout(Some(options.ping_wait))
            .max_concurrent_streams(Some(MAX_STREAMS))
            .initial_stream_window_size(Some(STREAM_WINDOW))
            .initial_connection_window_size(Some(CONNECTION_WINDOW))
            .add_service(Service {
                report: report.clone(),
                next_stream: Arc::new(AtomicU64::new(0)),
                queued,
                queue_limit,
                largest: options
                    .config
                    .max_message_bytes
                    .saturating_add(ENVELOPE_BYTES),
            });
        options.listener.set_nonblocking(true)?;
        let incoming = {
            let _inside = runtime.enter();
            TcpIncoming::from(tokio::net::TcpListener::from_std(options.listener)?)
                .with_nodelay(Some(true))
        };
        spawn::task(runtime.handle(), async move {
            // Only the node going away ends this. A peer then sees its connections break.
            let _ = server.serve_with_incoming(incoming).await;
        });
        Ok(Self {
            runtime: Some(runtime),
            tls,
            ping_after: options.ping_after,
            ping_wait: options.ping_wait,
            open_ms: options.config.open_ms,
            report,
            links: BTreeMap::new(),
            next_generation: 0,
            owed: BTreeMap::new(),
        })
    }
    fn handle(&self) -> Handle {
        self.runtime
            .as_ref()
            .expect("the node is running")
            .handle()
            .clone()
    }
    /// Dropping the tasks closes every socket, which is what a peer sees of a kill.
    pub(crate) fn stop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }

    /// A report as the core has to hear it, if it is still news.
    pub(crate) fn take(&mut self, report: Report) -> Option<Input> {
        match report {
            Report::Opened {
                peer,
                generation,
                channel,
            } => {
                if !self.is_current(peer, generation) {
                    return None;
                }
                let watch = self.watch(peer, generation, channel.clone());
                self.links.insert(
                    peer,
                    Link::Open {
                        generation,
                        channel,
                        watch,
                    },
                );
                Some(Input::Opened { peer })
            }
            Report::OpenFailed { peer, generation } => {
                if !self.is_current(peer, generation) {
                    return None;
                }
                self.links.remove(&peer);
                Some(Input::OpenFailed { peer })
            }
            Report::Broke { peer, generation } => {
                if !self.is_current(peer, generation) {
                    return None;
                }
                self.links.remove(&peer);
                Some(Input::Broke { peer })
            }
            Report::Answered { id, answer } => Some(Input::Answered { id, answer }),
            Report::Arrived {
                stream,
                envelope,
                reply,
            } => {
                self.owed.insert(stream, reply);
                Some(Input::Arrived { stream, envelope })
            }
        }
    }
    fn is_current(&self, peer: u64, generation: u64) -> bool {
        current(&self.links, peer, generation)
    }

    /// The server never answers this, so it ends only when the connection does.
    fn watch(&self, peer: u64, generation: u64, channel: Channel) -> AbortHandle {
        let report = self.report.clone();
        spawn::task(&self.handle(), async move {
            let _ = call(channel, WATCH_PATH, Envelope::default()).await;
            report(Report::Broke { peer, generation });
        })
        .abort_handle()
    }

    pub(crate) fn open(&mut self, peer: u64, address: &str) {
        self.next_generation += 1;
        let generation = self.next_generation;
        self.links.insert(peer, Link::Opening(generation));
        let report = self.report.clone();
        let endpoint = self.endpoint(address);
        spawn::task(&self.handle(), async move {
            let connected = match endpoint {
                Ok(endpoint) => endpoint.connect().await.ok(),
                Err(_) => None,
            };
            report(match connected {
                Some(channel) => Report::Opened {
                    peer,
                    generation,
                    channel,
                },
                None => Report::OpenFailed { peer, generation },
            });
        });
    }
    fn endpoint(&self, address: &str) -> Result<Endpoint, tonic::transport::Error> {
        let endpoint = match &self.tls {
            Some(tls) => {
                Endpoint::from_shared(format!("https://{address}"))?.tls_config(tls.clone())?
            }
            None => Endpoint::from_shared(format!("http://{address}"))?,
        };
        Ok(endpoint
            .connect_timeout(Duration::from_millis(self.open_ms))
            .http2_keep_alive_interval(self.ping_after)
            .keep_alive_timeout(self.ping_wait)
            .keep_alive_while_idle(true)
            .tcp_nodelay(true)
            .initial_stream_window_size(STREAM_WINDOW)
            .initial_connection_window_size(CONNECTION_WINDOW)
            .buffer_size(CHANNEL_BUFFER))
    }

    pub(crate) fn transmit(&self, peer: u64, envelope: Envelope) {
        let report = self.report.clone();
        // The core sends only on a connection it has heard open, and a break reaches it in the step
        // this forgets the connection, so this is never the case. It would still be a broken one.
        let Some(Link::Open {
            generation,
            channel,
            ..
        }) = self.links.get(&peer)
        else {
            report(Report::Broke {
                peer,
                generation: self.links.get(&peer).map_or(0, Link::generation),
            });
            return;
        };
        let (generation, channel) = (*generation, channel.clone());
        let id = WireId {
            sender: Process {
                node: envelope.sender_node,
                boot: envelope.sender_boot,
            },
            sequence: envelope.sequence,
        };
        spawn::task(&self.handle(), async move {
            report(call_ended(
                peer,
                generation,
                id,
                call(channel, SEND_PATH, envelope).await,
            ));
        });
    }

    pub(crate) fn respond(&mut self, stream: u64, answer: Answer) {
        if let Some(reply) = self.owed.remove(&stream) {
            // Its connection has gone if this fails, and the sender already knows.
            let _ = reply.send(answer);
        }
    }
}

/// A report about a connection that has since gone is not news.
fn current(links: &BTreeMap<u64, Link>, peer: u64, generation: u64) -> bool {
    links
        .get(&peer)
        .is_some_and(|l| l.generation() == generation)
}

/// A failed call counts as broken whatever its status says, because a call that failed may have
/// run. Only a failed `connect` proves nothing did.
fn call_ended(peer: u64, generation: u64, id: WireId, result: Result<Answer, Status>) -> Report {
    match result {
        Ok(answer) => Report::Answered { id, answer },
        Err(_) => Report::Broke { peer, generation },
    }
}

async fn call(channel: Channel, path: &'static str, envelope: Envelope) -> Result<Answer, Status> {
    let mut grpc = tonic::client::Grpc::new(channel)
        .max_decoding_message_size(usize::MAX)
        .max_encoding_message_size(usize::MAX);
    grpc.ready()
        .await
        .map_err(|e| Status::unavailable(e.to_string()))?;
    grpc.unary(
        Request::new(envelope),
        PathAndQuery::from_static(path),
        ProstCodec::<Envelope, Answer>::default(),
    )
    .await
    .map(Response::into_inner)
}

/// The receiving side. Each call waits on the core thread for its answer.
#[derive(Clone)]
struct Service {
    report: Reporter,
    next_stream: Arc<AtomicU64>,
    queued: Arc<AtomicU64>,
    queue_limit: u64,
    largest: usize,
}
impl NamedService for Service {
    const NAME: &'static str = SERVICE;
}
/// A call that lasts as long as its connection.
struct Watching;
impl UnaryService<Envelope> for Watching {
    type Response = Answer;
    type Future = Pin<Box<dyn Future<Output = Result<Response<Answer>, Status>> + Send>>;
    fn call(&mut self, _: Request<Envelope>) -> Self::Future {
        Box::pin(std::future::pending())
    }
}
struct Arrival(Service);
impl UnaryService<Envelope> for Arrival {
    type Response = Answer;
    type Future = Pin<Box<dyn Future<Output = Result<Response<Answer>, Status>> + Send>>;
    fn call(&mut self, request: Request<Envelope>) -> Self::Future {
        let service = self.0.clone();
        Box::pin(async move {
            if service.queued.fetch_add(1, Ordering::Relaxed) >= service.queue_limit {
                service.queued.fetch_sub(1, Ordering::Relaxed);
                return Ok(Response::new((&RefuseReason::Overloaded).into()));
            }
            let stream = service.next_stream.fetch_add(1, Ordering::Relaxed);
            let (reply, answer) = oneshot::channel();
            (service.report)(Report::Arrived {
                stream,
                envelope: request.into_inner(),
                reply,
            });
            answer
                .await
                .map(Response::new)
                .map_err(|_| Status::unavailable("this node stopped"))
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
            let largest = service.largest;
            let mut grpc = ServerGrpc::new(ProstCodec::<Answer, Envelope>::default())
                .apply_max_message_size_config(Some(largest), Some(usize::MAX));
            Ok(match request.uri().path() {
                SEND_PATH => grpc.unary(Arrival(service), request).await,
                WATCH_PATH => grpc.unary(Watching, request).await,
                _ => Status::unimplemented("no such call").into_http(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::task::{Context, Poll, Waker};

    const ID: WireId = WireId {
        sender: Process { node: 1, boot: 1 },
        sequence: 1,
    };

    #[test]
    fn every_failed_call_counts_as_broken_whatever_its_status() {
        for code in [
            tonic::Code::Ok,
            tonic::Code::Cancelled,
            tonic::Code::Unknown,
            tonic::Code::InvalidArgument,
            tonic::Code::DeadlineExceeded,
            tonic::Code::NotFound,
            tonic::Code::AlreadyExists,
            tonic::Code::PermissionDenied,
            tonic::Code::ResourceExhausted,
            tonic::Code::FailedPrecondition,
            tonic::Code::Aborted,
            tonic::Code::OutOfRange,
            tonic::Code::Unimplemented,
            tonic::Code::Internal,
            tonic::Code::Unavailable,
            tonic::Code::DataLoss,
            tonic::Code::Unauthenticated,
        ] {
            let report = call_ended(2, 3, ID, Err(Status::new(code, "failed")));
            assert!(
                matches!(
                    report,
                    Report::Broke {
                        peer: 2,
                        generation: 3
                    }
                ),
                "{code:?}"
            );
        }
    }

    #[test]
    fn a_report_about_an_older_connection_is_not_news() {
        let links = BTreeMap::from([(2, Link::Opening(5))]);
        assert!(current(&links, 2, 5));
        assert!(!current(&links, 2, 4), "an older connection to this peer");
        assert!(!current(&links, 3, 5), "a peer with no connection");
    }

    fn service(queued: u64, reports: Arc<Mutex<Vec<Report>>>) -> Service {
        Service {
            report: Arc::new(move |report| reports.lock().unwrap().push(report)),
            next_stream: Arc::new(AtomicU64::new(0)),
            queued: Arc::new(AtomicU64::new(queued)),
            queue_limit: 2,
            largest: usize::MAX,
        }
    }

    #[test]
    fn an_arrival_past_the_queue_limit_is_refused_and_never_reaches_the_core() {
        let mut context = Context::from_waker(Waker::noop());

        let reports = Arc::new(Mutex::new(vec![]));
        let mut arrival = Arrival(service(2, reports.clone()));
        let mut answer = arrival.call(Request::new(Envelope::default()));
        let Poll::Ready(Ok(answer)) = answer.as_mut().poll(&mut context) else {
            panic!("an arrival past the limit waited");
        };
        assert_eq!(answer.into_inner(), (&RefuseReason::Overloaded).into());
        assert!(reports.lock().unwrap().is_empty());
        assert_eq!(arrival.0.queued.load(Ordering::Relaxed), 2);

        let reports = Arc::new(Mutex::new(vec![]));
        let mut arrival = Arrival(service(1, reports.clone()));
        let mut answer = arrival.call(Request::new(Envelope::default()));
        assert!(answer.as_mut().poll(&mut context).is_pending());
        assert_eq!(reports.lock().unwrap().len(), 1);
        assert_eq!(arrival.0.queued.load(Ordering::Relaxed), 2);
    }
}
