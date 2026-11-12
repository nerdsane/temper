//! The one way a scenario's world asks a node, as a real client does (Sesh, decision 164 (h)).
//!
//! A world hands a request to [`ask`] and gets back what its caller heard. In between the client does only what a real
//! client of a node may, and waits only as long as a node promises its caller. It sends to a node that takes work, the
//! next one round after a try that failed, as a caller with several nodes does. While none does, and while it waits for
//! its answer, the seed's schedule runs, one transition at a time and faults included, as it does for everything else
//! (`Sim::run_for`): a real client waits under the same faults as the cluster. So what a fault took is outlived as a
//! real caller outlives it, and nothing is judged before any time has passed. It asks again only where production tells
//! a caller that is safe:
//!
//! - a read, after any failure, since a read changes nothing;
//! - a write, after an answer that it never ran: a `503` with `"code":"unavailable"` and `"failed":"runtime"`, which is
//!   [`CallEnded::NeverRan`];
//! - a write under a key, after an answer that it may have run, or none at all, only with the same body and so the
//!   same key, which S-COMMIT-03 answers with the first receipt if the first try committed, and otherwise decides on
//!   the log it finds. So the door's dedup is put to work here too.
//!
//! Every other answer goes back as it came. Its bound is a node's own promise to the caller of an ask, temperd's
//! `Node::ask`, as temper-sim states it (`ASK_WITHIN_MS` and `ASK_HEAR_ITS_END_MS`, which checks/46-ask-limits-are-the-
//! nodes holds to the runtime's): it goes on asking for 60 s of the run's clock from when it is asked, and hears how its
//! last try ended within 5 s more, or has heard nothing, which may have run. Between one try and the next it waits as a
//! node's messaging waits between goes, its first delay doubling up to its longest. What it says came of a
//! write is its last try's end, or nothing; of a read, the last end it heard of any try. The request goes in through
//! the node's door, which `Sim::call` runs as production's `at_the_door` runs before a node's messaging, or, for a world
//! that asks an actor past the door, by the node's own send, `Sim::send`. That is not all of a served node's path: serve
//! asks for its app's grants before it takes a request, and the simulator does not yet (DST-FINDINGS 73, A1's). What a
//! request asks, and so whether it may be asked again, is the kernel's to say ([`Asks::of`]), not this module's.

use temper_kernel::MakesMachine;
pub use temper_kernel::asks::Asks;
use temper_kernel::outcome::CallEnded;
use temper_sim::{
    ASK_HEAR_ITS_END_MS, ASK_WITHIN_MS, Event, Failure, NodeView, Request, Scenario, Schedule, Sim, World,
};

/// How long a node's messaging waits before it sends again what could not go, a client waiting so long after its first
/// try: temperd's messaging `Config::default`'s `first_delay_ms` (`vendor/temperd/crates/messaging/src/lib.rs`), which
/// v2 does not change (decision 169), so it is stated again here and checks/46-client-waits-are-the-messagings holds
/// the two the same.
const FIRST_DELAY_MS: u64 = 100;
/// The longest that wait grows to, doubling each time: the same `Config`'s `most_delay_ms`, held the same by that check.
const MOST_DELAY_MS: u64 = 2_000;

/// How a request goes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Through a node's door, as a request from outside goes: it lists an unloaded actor's files before anything
    /// claims it.
    Door,
    /// Straight to its actor, as a node's shell sends once its door has let a request through.
    Shell,
}

/// Which node a client sends to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    /// The first node the world lists that takes work.
    Any,
    /// This node if it takes work, or else the first that does.
    Prefer(u64),
}

/// One ask, as its client sends it.
#[derive(Clone, Copy, Debug)]
pub struct Ask<'a> {
    pub way: Way,
    /// What it asks of its actor, as the kernel reads it ([`Asks::of`]), which says when it may be asked again.
    pub is: Asks,
    pub actor: &'a str,
    pub body: &'a [u8],
}

/// What came of an ask.
#[derive(Clone, Debug)]
pub struct Asked {
    /// How its last try ended, if anything was heard of it.
    pub ended: Option<Event>,
}

/// Asks, and asks again only as this module says a real client may, for as long as a node promises its caller, and
/// says how its last try ended. Everything that happens meanwhile is heard by `checks`, as it would have been. Its
/// first try goes to the first node the world lists that takes work.
pub fn ask<M: MakesMachine, S: Scenario>(sim: &mut Sim<M>, checks: &mut S, ask: Ask<'_>) -> Result<Asked, Failure> {
    ask_to(sim, checks, To::Any, ask)
}

/// As [`ask`], its first try to the node `to` names if that node takes work.
pub fn ask_to<M: MakesMachine, S: Scenario>(
    sim: &mut Sim<M>,
    checks: &mut S,
    to: To,
    ask: Ask<'_>,
) -> Result<Asked, Failure> {
    let asking_until = sim.world().elapsed_ms().saturating_add(ASK_WITHIN_MS);
    let heard_by = asking_until.saturating_add(ASK_HEAR_ITS_END_MS);
    let mut hearing = Hearing {
        checks,
        actor: ask.actor,
        awaited: ask.body,
        ended: None,
    };
    let mut asked = Asked { ended: None };
    let mut delay_ms = FIRST_DELAY_MS;
    let mut tried = None;
    loop {
        run_until(sim, &mut hearing, asking_until, |world, _| {
            next_node(world, to, tried).is_some()
        })?;
        // Past a node's ask time a client sends nothing more.
        let in_time = sim.world().elapsed_ms() < asking_until;
        let Some(node) = next_node(&sim.world(), to, tried).filter(|_| in_time) else {
            break;
        };
        tried = Some(node);
        hearing.ended = None;
        // What the try sets going moves on as the seed's schedule moves everything, faults and all: no step of it runs
        // with faults off.
        send(sim, &mut hearing, node, &ask)?;
        run_until(sim, &mut hearing, heard_by, |_, hearing| hearing.ended.is_some())?;
        let mut this_try = hearing.ended.take();
        // What it heard last is its answer, unless it may ask again: then it waits out a delay first, and an end that
        // comes meanwhile, of a try still out, is heard as the last.
        loop {
            if this_try.is_some() || ask.is != Asks::Nothing {
                asked.ended.clone_from(&this_try);
            }
            let now_ms = sim.world().elapsed_ms();
            if !may_ask_again(ask.is, this_try.as_ref()) || now_ms >= asking_until {
                return Ok(asked);
            }
            let again_ms = now_ms.saturating_add(delay_ms).min(asking_until);
            delay_ms = delay_ms.saturating_mul(2).min(MOST_DELAY_MS);
            run_until(sim, &mut hearing, again_ms, |_, hearing| hearing.ended.is_some())?;
            if let Some(late) = hearing.ended.take() {
                this_try = Some(late);
            } else {
                // A schedule with nothing more to do lets no time pass, and a try then only asks into the same moment;
                // and past its time a client sends nothing more.
                let then_ms = sim.world().elapsed_ms();
                if then_ms == now_ms || then_ms >= asking_until {
                    return Ok(asked);
                }
                break;
            }
        }
    }
    Ok(asked)
}

/// One try at this node, waited on for as long as a node promises its caller to hear how an ask ended, as a node's
/// shell asks an actor once through its door (`temper_api::shell`: "each ask is asked once", the API and the caller past
/// it deciding what comes of an ask that ended without a reply). The seed's schedule runs meanwhile, faults and all.
pub fn ask_once<M: MakesMachine, S: Scenario>(
    sim: &mut Sim<M>,
    checks: &mut S,
    node: u64,
    ask: Ask<'_>,
) -> Result<Asked, Failure> {
    let heard_by = sim
        .world()
        .elapsed_ms()
        .saturating_add(ASK_WITHIN_MS)
        .saturating_add(ASK_HEAR_ITS_END_MS);
    let mut hearing = Hearing {
        checks,
        actor: ask.actor,
        awaited: ask.body,
        ended: None,
    };
    send(sim, &mut hearing, node, &ask)?;
    run_until(sim, &mut hearing, heard_by, |_, hearing| hearing.ended.is_some())?;
    Ok(Asked { ended: hearing.ended })
}

/// A caller's tries of one request under its key at a node's front, by this module's rule for a write under a key: its
/// first try to the node `to` names if that node takes work, each next one to the next node round that does, after the
/// waits [`ask_to`] waits between tries, with the same key, for as long as a node promises its caller of an ask
/// (`ASK_WITHIN_MS` from the first try). It tries again only while what the last try heard may be asked again, as an
/// HTTP caller hears a `503` from a front whose ask may have run. What it gives is the last try's answer, or none if no
/// node took work in all that time.
///
/// It is a caller's turns, one at a time, for whoever drives the run to take: several callers' tries go on at once at
/// the nodes' fronts, each try a request in flight there, so none of them owns the run while it waits. Each turn says
/// whether the caller waits on the run's next transition, makes a try at a node, is awaiting a try's answer, or is over;
/// the driver tells it each transition the run took (`stepped`) and each try's answer (`heard`).
#[derive(Debug)]
pub struct Tries<A> {
    to: To,
    asking_until: u64,
    delay_ms: u64,
    tried: Option<u64>,
    last: Option<A>,
    now: Phase,
}

/// Where a caller's tries are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Waiting for a node that takes work, for as long as a node promises its caller: `stuck` once a transition the run
    /// was asked for took no step, as a schedule with nothing more to do takes none.
    Seeking { stuck: bool },
    /// A try is out, at the node it names.
    Trying,
    /// Waiting out the delay before the next try, until the run's clock reaches `until_ms`, from `from_ms`.
    Waiting { until_ms: u64, from_ms: u64, stuck: bool },
    /// Over, its last try's answer given.
    Over,
}

/// What a caller does now.
#[derive(Debug, PartialEq, Eq)]
pub enum Turn<A> {
    /// It waits on the run's next transition.
    Step,
    /// It makes a try at this node, now.
    Try(u64),
    /// Its try is out, and its answer not yet heard.
    Trying,
    /// It is over: its last try's answer, or none if no node took work in all that time.
    Over(Option<A>),
}

impl<A> Tries<A> {
    /// A caller's tries, begun at this moment of the run's clock.
    #[must_use]
    pub const fn new(to: To, now_ms: u64) -> Self {
        Self {
            to,
            asking_until: now_ms.saturating_add(ASK_WITHIN_MS),
            delay_ms: FIRST_DELAY_MS,
            tried: None,
            last: None,
            now: Phase::Seeking { stuck: false },
        }
    }

    /// What the caller does now, the world as it stands.
    pub fn turn(&mut self, world: &World<'_>) -> Turn<A> {
        loop {
            let now_ms = world.elapsed_ms();
            match self.now {
                Phase::Seeking { stuck } => {
                    let node = next_node(world, self.to, self.tried);
                    if node.is_none() && now_ms < self.asking_until && !stuck {
                        return Turn::Step;
                    }
                    // Past a node's ask time a caller sends nothing more.
                    let Some(node) = node.filter(|_| now_ms < self.asking_until) else {
                        self.now = Phase::Over;
                        return Turn::Over(self.last.take());
                    };
                    self.tried = Some(node);
                    self.now = Phase::Trying;
                    return Turn::Try(node);
                }
                Phase::Trying => return Turn::Trying,
                Phase::Waiting {
                    until_ms,
                    from_ms,
                    stuck,
                } => {
                    if now_ms < until_ms && !stuck {
                        return Turn::Step;
                    }
                    // A schedule with nothing more to do lets no time pass, and a try then only asks into the same
                    // moment.
                    if now_ms == from_ms {
                        self.now = Phase::Over;
                        return Turn::Over(self.last.take());
                    }
                    self.now = Phase::Seeking { stuck: false };
                }
                Phase::Over => return Turn::Over(self.last.take()),
            }
        }
    }

    /// The run took the transition this caller waited on, or took none (`moved` false), having nothing more to do.
    pub const fn stepped(&mut self, moved: bool) {
        match &mut self.now {
            Phase::Seeking { stuck } | Phase::Waiting { stuck, .. } => *stuck = *stuck || !moved,
            Phase::Trying | Phase::Over => {}
        }
    }

    /// What its try heard, at this moment of the run's clock, and whether that may be asked again.
    pub fn heard(&mut self, heard: A, again: bool, now_ms: u64) {
        self.last = Some(heard);
        if !again || now_ms >= self.asking_until {
            self.now = Phase::Over;
            return;
        }
        let again_ms = now_ms.saturating_add(self.delay_ms).min(self.asking_until);
        self.delay_ms = self.delay_ms.saturating_mul(2).min(MOST_DELAY_MS);
        self.now = Phase::Waiting {
            until_ms: again_ms,
            from_ms: now_ms,
            stuck: false,
        };
    }
}

/// A caller waits this long before it asks, as temper-serve's shell waits out a turn's `Asking::wait_ms`, or as a caller
/// lets time pass before it sends again: the seed's schedule runs meanwhile, faults and all, as it does while a client
/// waits for an answer. A schedule with nothing more to do lets no more time pass.
pub fn wait<M: MakesMachine, S: Scenario>(sim: &mut Sim<M>, checks: &mut S, ms: u64) -> Result<(), Failure> {
    let until_ms = sim.world().elapsed_ms().saturating_add(ms);
    let mut hearing = Hearing {
        checks,
        actor: "",
        awaited: &[],
        ended: None,
    };
    run_until(sim, &mut hearing, until_ms, |_, _| false)
}

/// One try of exactly this node, sent now, and nothing waited for: what comes of it comes under what runs next, as a
/// script that means to see it says.
pub fn send_now<M: MakesMachine>(
    sim: &mut Sim<M>,
    checks: &mut impl Scenario,
    node: u64,
    ask: Ask<'_>,
) -> Result<(), Failure> {
    send(sim, checks, node, &ask)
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
fn may_ask_again(is: Asks, ended: Option<&Event>) -> bool {
    let Some(ended) = ended else {
        // Heard of no end, as an answer the runtime lost: it may have run.
        return is != Asks::UnderNoKey;
    };
    match ended.call_ended() {
        Some((_, CallEnded::NeverRan)) => true,
        Some((_, CallEnded::MayHaveRun)) => is != Asks::UnderNoKey,
        Some((_, CallEnded::HandlerFailed)) => is == Asks::Nothing,
        Some((_, CallEnded::Replied(_))) | None => false,
    }
}

/// The node a try goes to: for a first try, the one `to` names if it takes work, or else the first node the world lists
/// that does; after one, the next node round that does.
fn next_node(world: &World<'_>, to: To, tried: Option<u64>) -> Option<u64> {
    let nodes = world.nodes();
    let taking = || {
        nodes
            .iter()
            .filter(|node| node.admitting() && !node.stalled())
            .map(NodeView::id)
    };
    match (tried, to) {
        (None, To::Prefer(node)) => taking().find(|one| *one == node).or_else(|| taking().next()),
        (None, To::Any) => taking().next(),
        (Some(tried), _) => taking().filter(|node| *node > tried).min().or_else(|| taking().min()),
    }
}

/// A world's own checks, which hear everything as ever, and the end of the one ask a client awaits.
struct Hearing<'a, S> {
    checks: &'a mut S,
    /// The actor asked and what it was asked: an end is this ask's only if both are, since another actor, or a node's
    /// own ask, can be sent the same bytes (DST-FINDINGS 157, on work/erasure-routes).
    actor: &'a str,
    awaited: &'a [u8],
    ended: Option<Event>,
}

impl<S: Scenario> Scenario for Hearing<'_, S> {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.checks.next_request(rng)
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        self.checks.heard(event, world)?;
        if let Event::Answered { actor, body, .. } | Event::NotAnswered { actor, body, .. } = event
            && actor.as_str() == self.actor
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
    /// Never, while a client waits: a world's `done` says its own workload has nothing left, and a client's wait ends
    /// only as this module says, on its ask's end or its time. Forwarded, it stopped the schedule before a step was
    /// taken in any world idle but for this ask, so no time passed and no fault was drawn while the client waited.
    fn done(&self, _world: &World<'_>) -> bool {
        false
    }
    fn begin_install(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.checks.begin_install(rng)
    }
    fn installing(&self, world: &World<'_>) -> bool {
        self.checks.installing(world)
    }
}
