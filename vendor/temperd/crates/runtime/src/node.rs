//! One node as a program runs it, on plain settings: what that program would otherwise have to
//! say in threads, channels and a clock, kept here where those belong.
//!
//! [`Node::start`] makes a real [`Runtime`] on a real bucket and real disk and takes its events, and
//! [`Node::ask`] sends one message and waits for how it ended. A refused message never reached a
//! handler, so it goes again until its time is up. Nothing else is sent twice, since a handler may
//! have run.
use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use temperd_execution::actor::Actor;
use temperd_execution::{Config, Message, Outcome, RefuseReason};
use temperd_ownership::{Now, Process};
use temperd_s3::{Bucket, PlainSettings};

use crate::{Event, Options, Runtime, Threads, spawn};

/// How long one ask waits, its goes again included. A taken-over actor's lease has to run out first.
const ASK_WITHIN_MS: u64 = 60_000;
/// How long a refused ask waits before it goes again.
const ASK_AGAIN_MS: u64 = 200;

/// All a node is started on.
#[derive(Clone, Debug)]
pub struct NodeSettings {
    pub node: u64,
    /// The directory that holds each actor's files.
    pub root: String,
    pub bucket_endpoint: String,
    pub bucket_name: String,
    pub bucket_keys: PlainSettings,
}

/// How an ask ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Its handler's reply, past the reply's check.
    Replied(Vec<u8>),
    /// Its handler failed, and the actor is as it was.
    HandlerFailed,
    /// It never reached a handler, for as long as it was tried.
    NeverRan,
    /// The node lost sight of it, so a handler may have run.
    MayHaveRun,
}

/// What came of one send.
enum Heard {
    Ended(Outcome),
    Refused(RefuseReason),
}

type Waiting = Arc<Mutex<BTreeMap<u64, Sender<Heard>>>>;

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A running node, as what asks it sees it. Any thread may ask.
#[derive(Debug)]
pub struct Node<A: Actor> {
    runtime: Mutex<Runtime<A>>,
    waiting: Waiting,
    next: AtomicU64,
}

/// A node that stopped holds nothing and never will again, so its process goes, for whatever
/// restarts it to start a new one.
fn hear_events(events: &Receiver<Event>, waiting: &Waiting) {
    while let Ok(event) = events.recv() {
        match event {
            Event::Reply { message, outcome } => {
                if let Some(asker) = held(waiting).remove(&message) {
                    let _ = asker.send(Heard::Ended(outcome));
                }
            }
            Event::Refuse { message, reason } => {
                if let Some(asker) = held(waiting).remove(&message) {
                    let _ = asker.send(Heard::Refused(reason));
                }
            }
            Event::Stopped(reason) => {
                eprintln!("node: stopped: {reason}");
                std::process::exit(1);
            }
            Event::StoreFailed { actor, reason } => {
                eprintln!("node: the store gave up on {actor}: {reason}");
            }
            Event::StartEnded {
                actor,
                ended: Err(why),
                ..
            } => eprintln!("node: the start of {actor} failed: {why}"),
            Event::StartEnded { .. }
            | Event::Confirmed { .. }
            | Event::HandedOff(_)
            | Event::Deliver { .. }
            | Event::Finished { .. }
            | Event::DeliveryEnded { .. } => {}
        }
    }
}

impl<A: Actor> Node<A> {
    /// A node on a real bucket and real disk, whose actors' code starts with `given`. Each start is
    /// a new boot of its node, by the clock.
    pub fn start(settings: NodeSettings, given: A::Given) -> io::Result<Self> {
        let options = Options {
            process: Process {
                node: settings.node,
                boot: Now::sample().wall_ms,
            },
            address: format!("node-{}", settings.node),
            root: settings.root,
            execution: Config {
                start_after_snapshot: true,
                ..Config::default()
            },
            storage: temperd_storage::Config::default(),
            threads: Threads::default(),
            record: false,
        };
        let bucket = Bucket::new(
            settings.bucket_keys,
            settings.bucket_name,
            Some(&settings.bucket_endpoint),
        );
        let mut runtime = Runtime::start_with(options, bucket, Arc::new(given))?;
        let events = runtime
            .take_events()
            .ok_or_else(|| io::Error::other("a new node's events were taken"))?;
        let waiting = Waiting::default();
        let hearing = waiting.clone();
        spawn::thread("node-events".to_owned(), move || {
            hear_events(&events, &hearing);
        })?;
        Ok(Self {
            runtime: Mutex::new(runtime),
            waiting,
            next: AtomicU64::new(1),
        })
    }

    /// Sends this to this actor, and goes on sending it while it is refused, until it ends or its
    /// time is up.
    pub fn ask(&self, actor: &str, body: &[u8]) -> Asked {
        let until = Now::sample().mono_ms.saturating_add(ASK_WITHIN_MS);
        loop {
            let left = until.saturating_sub(Now::sample().mono_ms);
            match self.send_once(actor, body, left) {
                Ok(Heard::Ended(Outcome::Ok(reply))) => return Asked::Replied(reply),
                Ok(Heard::Ended(Outcome::HandlerError(why))) => {
                    eprintln!("node: a handler of {actor} failed: {why}");
                    return Asked::HandlerFailed;
                }
                Ok(Heard::Ended(Outcome::Unknown(why))) => {
                    eprintln!("node: the end of an ask of {actor} is unknown: {why}");
                    return Asked::MayHaveRun;
                }
                Ok(Heard::Refused(reason)) => {
                    if Now::sample().mono_ms >= until {
                        eprintln!("node: an ask of {actor} was still refused: {reason:?}");
                        return Asked::NeverRan;
                    }
                    Self::wait_ms(ASK_AGAIN_MS);
                }
                Err(()) => return Asked::MayHaveRun,
            }
        }
    }

    /// One send, and how it ended, or nothing if no end came in this long.
    fn send_once(&self, actor: &str, body: &[u8], within_ms: u64) -> Result<Heard, ()> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (asker, ended) = mpsc::channel();
        held(&self.waiting).insert(id, asker);
        held(&self.runtime).send(Message {
            id,
            actor: actor.to_owned(),
            body: body.to_vec(),
            limit_ms: None,
            may_wait_for_room: true,
        });
        match ended.recv_timeout(Duration::from_millis(within_ms)) {
            Ok(heard) => Ok(heard),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                held(&self.waiting).remove(&id);
                Err(())
            }
        }
    }

    /// This node's wall clock, in milliseconds.
    #[must_use]
    pub fn now_ms() -> u64 {
        Now::sample().wall_ms
    }

    /// Ends this long from now.
    pub fn wait_ms(ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
