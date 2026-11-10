//! The one way a scenario's world asks a node, as a real client does (Sesh, decision 164 (h)).
//!
//! A world hands a request to [`ask`] and gets back what its caller heard. In between the client does only what a real
//! client of a node may, and waits only as long as a node promises its caller. It sends to a node that takes work, and
//! while none does, and while it waits for its answer, the seed's schedule runs, faults and all, so what a fault took is
//! outlived as a real caller outlives it, and nothing is judged before any time has passed. It asks again only where
//! production tells a caller that is safe:
//!
//! - a read, after any failure, since a read changes nothing;
//! - a write, after an answer that it never ran: a `503` with `"code":"unavailable"` and `"failed":"runtime"`, which is
//!   [`CallEnded::NeverRan`];
//! - a write under a key, after an answer that it may have run, or none at all, only with the same body and so the
//!   same key, which S-COMMIT-03 answers with the first receipt. So the door's dedup is put to work here too, and every
//!   commit's own checks still catch a move applied twice.
//!
//! Every other answer goes back as it came. Its bound is a node's own promise to the caller of an ask, temperd's
//! `Node::ask`: it goes on asking for [`ASK_WITHIN_MS`] of the run's clock from its first try, and hears how its last
//! try ended within [`HEAR_ITS_END_MS`] more, or has heard nothing, which may have run. Between one try and the next it
//! waits as a node's messaging waits between goes, its first delay doubling up to its longest. The request goes in by
//! production's own path and no other: through the node's door, which `Sim::call` runs as a node runs it before its
//! messaging, or, for a world that asks an actor past the door, by the node's own send, `Sim::send`.

use temper_kernel::MakesMachine;
use temper_kernel::asked::AskedMove;
use temper_kernel::commit::{Conditional, MoveRequest};
use temper_kernel::control::ControlRequest;
use temper_kernel::history::HistoryRequest;
use temper_kernel::outcome::{CallEnded, ReadRequest};
use temper_kernel::platform::PlatformRequest;
use temper_sim::{Event, Failure, MessagingConfig, NodeView, Request, Scenario, Schedule, Sim, World};

/// How long a node goes on asking for its caller, its goes again included, so a taken-over actor's lease can run out
/// first: temperd's `Node::ask` (`vendor/temperd/crates/runtime/src/node.rs`, `ASK_WITHIN_MS`), the promise a node
/// makes the caller of an ask. A client asks again for no longer than this from its first try.
pub const ASK_WITHIN_MS: u64 = 60_000;
/// How long past that the caller of an ask waits to hear how it ended (the same file's `HEAR_ITS_END_MS`). A client
/// that has heard nothing by then has heard that its ask may have run.
pub const HEAR_ITS_END_MS: u64 = 5_000;

/// How a request goes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Through a node's door, as a request from outside goes: it lists an unloaded actor's files before anything
    /// claims it.
    Door,
    /// Straight to its actor, as a node's shell sends once its door has let a request through.
    Shell,
}

/// What a request is, which says when a client may ask it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Is {
    /// It changes nothing, so it is asked again after any failure.
    Read,
    /// A write under a key: asked again, with the same body, after it never ran, or may have.
    Write,
    /// A write under no key: asked again only after it never ran.
    Unkeyed,
}

impl Is {
    /// What a request of the kernel's own forms is: a read of a record, a page of its history, an ask about a move and
    /// a control actor's reads change nothing; a move, a move under an If-Match, a platform log's ask and a control
    /// actor's keyed writes go under their keys; anything else, and any of those under no key, is asked again only
    /// after it never ran.
    #[must_use]
    pub fn of(body: &[u8]) -> Self {
        let keyed = |key: &str| if key.is_empty() { Self::Unkeyed } else { Self::Write };
        if ReadRequest::from_bytes(body).is_ok() || HistoryRequest::from_bytes(body).is_ok() {
            return Self::Read;
        }
        if AskedMove::from_bytes(body).is_ok() {
            return Self::Read;
        }
        if let Ok(asked) = MoveRequest::from_bytes(body) {
            return keyed(&asked.key);
        }
        if let Ok(asked) = Conditional::from_bytes(body) {
            return keyed(&asked.request.key);
        }
        if let Ok(asked) = ControlRequest::from_bytes(body) {
            return match asked {
                ControlRequest::Pointer
                | ControlRequest::Grants
                | ControlRequest::AdmissionOf { .. }
                | ControlRequest::AnswerOf { .. } => Self::Read,
                ControlRequest::Propose { key, .. }
                | ControlRequest::Deploy { key, .. }
                | ControlRequest::RecordOwner { key, .. }
                | ControlRequest::Give { key, .. }
                | ControlRequest::Take { key, .. } => keyed(&key),
                ControlRequest::EndAdmission { .. } | ControlRequest::AskDecision { .. } => Self::Unkeyed,
            };
        }
        // One delivered twice is one move, as on any actor: a platform log's ask is under its key.
        if PlatformRequest::from_bytes(body).is_ok() {
            return Self::Write;
        }
        Self::Unkeyed
    }
}

/// One ask, as its client sends it.
#[derive(Clone, Copy, Debug)]
pub struct Ask<'a> {
    pub way: Way,
    pub is: Is,
    pub actor: &'a str,
    pub body: &'a [u8],
}

/// What came of an ask.
#[derive(Clone, Debug)]
pub struct Asked {
    /// How its last try ended, if anything was heard of it.
    pub ended: Option<Event>,
    /// How many times it was asked.
    pub tries: usize,
    /// A try before the last may have run, as it was told or as it heard nothing, so the client sent the same body
    /// again under its key, and a receipt it hears now may be S-COMMIT-03's first one.
    pub sent_again_unknown: bool,
}

/// Asks, and asks again only as this module says a real client may, for as long as a node promises its caller, and
/// says how its last try ended. Everything that happens meanwhile is heard by `checks`, as it would have been.
pub fn ask<M: MakesMachine, S: Scenario>(sim: &mut Sim<M>, checks: &mut S, ask: Ask<'_>) -> Result<Asked, Failure> {
    let asking_until = sim.world().elapsed_ms().saturating_add(ASK_WITHIN_MS);
    let heard_by = asking_until.saturating_add(HEAR_ITS_END_MS);
    let mut hearing = Hearing {
        checks,
        awaited: ask.body,
        ended: None,
    };
    let mut asked = Asked {
        ended: None,
        tries: 0,
        sent_again_unknown: false,
    };
    let goes = MessagingConfig::default();
    let mut delay_ms = goes.first_delay_ms;
    loop {
        run_until(sim, &mut hearing, asking_until, |world, _| taking_work(world).is_some())?;
        let Some(node) = taking_work(&sim.world()) else {
            break;
        };
        hearing.ended = None;
        asked.tries += 1;
        send(sim, &mut hearing, node, &ask)?;
        sim.drive(&mut hearing, |_| true, |_| false)?;
        run_until(sim, &mut hearing, heard_by, |_, hearing| hearing.ended.is_some())?;
        asked.ended = hearing.ended.take();
        // What it heard last is its answer, unless it may ask again: then it waits out a delay first, and an end that
        // comes meanwhile, of a try still out, is heard as the last.
        loop {
            if let Some(ended) = hearing.ended.take() {
                asked.ended = Some(ended);
            }
            let now_ms = sim.world().elapsed_ms();
            if !may_ask_again(ask.is, asked.ended.as_ref()) || now_ms >= asking_until {
                return Ok(asked);
            }
            let again_ms = now_ms.saturating_add(delay_ms).min(asking_until);
            delay_ms = delay_ms.saturating_mul(2).min(goes.most_delay_ms);
            run_until(sim, &mut hearing, again_ms, |_, hearing| hearing.ended.is_some())?;
            if hearing.ended.is_none() {
                // A schedule with nothing more to do lets no time pass, and a try then only asks into the same moment;
                // and past its time a client sends nothing more.
                let then_ms = sim.world().elapsed_ms();
                if then_ms == now_ms || then_ms >= asking_until {
                    return Ok(asked);
                }
                asked.sent_again_unknown |= may_have_run(asked.ended.as_ref());
                break;
            }
        }
    }
    Ok(asked)
}

/// It may have run, as it was told or as it heard nothing.
fn may_have_run(ended: Option<&Event>) -> bool {
    ended.is_none_or(|ended| matches!(ended.call_ended(), Some((_, CallEnded::MayHaveRun))))
}

/// The seed's schedule runs, one transition at a time, until `done` holds, the run's clock reaches `until_ms`, or the
/// schedule has nothing more to do.
fn run_until<M: MakesMachine, S: Scenario>(
    sim: &mut Sim<M>,
    hearing: &mut Hearing<'_, S>,
    until_ms: u64,
    done: impl Fn(&World<'_>, &Hearing<'_, S>) -> bool,
) -> Result<(), Failure> {
    while !done(&sim.world(), hearing) && sim.world().elapsed_ms() < until_ms {
        let before = sim.world().transition();
        sim.run_for(1, hearing)?;
        if sim.world().transition() == before {
            break;
        }
    }
    Ok(())
}

/// One try, by the ask's way in.
fn send<M: MakesMachine>(
    sim: &mut Sim<M>,
    checks: &mut impl Scenario,
    node: u64,
    ask: &Ask<'_>,
) -> Result<(), Failure> {
    match ask.way {
        Way::Door => sim.call(node, ask.actor, ask.body, checks).map(drop),
        Way::Shell => sim.send(node, ask.actor, ask.body, checks),
    }
}

/// May a client ask this again, having heard this of it (`None`: nothing, in all the time it waits)?
fn may_ask_again(is: Is, ended: Option<&Event>) -> bool {
    let Some(ended) = ended else {
        // Heard of no end, as an answer the runtime lost: it may have run.
        return is != Is::Unkeyed;
    };
    match ended.call_ended() {
        Some((_, CallEnded::NeverRan)) => true,
        Some((_, CallEnded::MayHaveRun)) => is != Is::Unkeyed,
        Some((_, CallEnded::HandlerFailed)) => is == Is::Read,
        Some((_, CallEnded::Replied(_))) | None => false,
    }
}

/// The first node the world lists that takes work now, if one does.
fn taking_work(world: &World<'_>) -> Option<u64> {
    world.nodes().iter().find(|node| node.admitting()).map(NodeView::id)
}

/// A world's own checks, which hear everything as ever, and the end of the one ask a client awaits.
struct Hearing<'a, S> {
    checks: &'a mut S,
    awaited: &'a [u8],
    ended: Option<Event>,
}

impl<S: Scenario> Scenario for Hearing<'_, S> {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.checks.next_request(rng)
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        self.checks.heard(event, world)?;
        if let Event::Answered { body, .. } | Event::NotAnswered { body, .. } = event
            && body.as_slice() == self.awaited
        {
            self.ended = Some(event.clone());
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.checks.in_node(node)
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        self.checks.across_nodes(world)
    }
    fn done(&self, world: &World<'_>) -> bool {
        self.checks.done(world)
    }
    fn begin_install(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.checks.begin_install(rng)
    }
    fn installing(&self, world: &World<'_>) -> bool {
        self.checks.installing(world)
    }
}
