//! A written schedule: starts that wait for their app's grants, reached under the run's faults, and then the suite's
//! quiet phase, inside which the last try's cut ends. Its app is the guarded counter (apps/guarded.qnt), whose stop
//! takes a role, so its policy reads a grant and a node decides its moves only under what it has heard of the app's
//! control actor's log. The first tenant the run makes installs it through the front, as the storm's own apps are
//! installed, with the seed's faults held, and then they begin (decision 207).
//!
//! A try starts guarded counters through request handlers that don't hold the app's control actor, and restarts the node holding
//! the most of them of those that don't. From just before the restart, no life of that node opens a connection to the
//! node holding the control actor (`Sim::cut_connections`, a one-way cut the schedule places, as it places a pause, and
//! which ends on the run's clock as a partition does): nothing it asks of the control actor can leave it, so it can hear
//! nothing of its app's grants, while its connections to every other node, and that node's to it, stay open, so
//! callers' requests reach it and its answers go back on them. Through the other nodes' fronts, each a single try, as
//! separate callers send, requests go to the counters it holds, one at a time, each to its end before the next, until
//! one is in flight as its counter's start is in its hook there. The cut holds until then, within the suite's bound on a
//! wait (`until_one_waits`), and then lasts a drawn time more, so the wait is placed, not drawn; a cut that came to no
//! wait ends there. The seed's faults stay on throughout, and the suite's invariants judge every step, as in the
//! storm. Every try is judged, whatever it reached. Tries go on, a lease of the run's clock between, until one has had
//! a request wait at a start, or `TRIES` have not, and the run says "nothing tested" and fails.
//!
//! After the try that reached one, the last try: on fresh guarded counters, placed as a try places its own (an actor
//! left idle between tries unloads), the node holding the most of them is restarted once more, under a cut that holds
//! as a try's does, and a request to each of its counters, up to `OUT`, is begun at another node's front and left in
//! flight (`Run::begin`, the front carrying several at once). Once one of them is in flight at its counter's start on
//! that node, in its hook, its ask out for as long as a caller waits past an ask's budget (`ASK_HEAR_ITS_END_MS`: an
//! answer sooner is late by no request handler's measure), with the cut still on, the cut is set to end a wire's turn later, the
//! start still in its hook, and the run is handed over to the suite's entry, which runs the quiet phase (quiet.rs): the
//! faults stop, and the faults' own end waits the cut out as it waits out a partition (`Sim::quiet`), so the cut ends
//! inside the quiet phase, which draws no fault, with those requests still waiting. A last try that doesn't come to
//! that within the bound drains its requests under the faults and is tried again.
//!
//! What it judges, in SPEC's words: S-CLUSTER-03, "requests that arrive before then wait for the ready actor's answer
//! or its typed failure, never an answer from partly recovered or older state"; S-POLICY-04, "the authority that
//! decides a request is the projection of those committed entries up to the position the deciding node has adopted";
//! S-CLUSTER-06, a start reads "the pointer and grants its node has adopted from the app's control actor"; and
//! S-COMMIT-02, a write is "refused or failed only when nothing of its move was committed", "unknown only when the
//! kernel cannot tell yet", and an answer never claims more than the kernel knows. So, of every try's requests, by
//! every ask its node's shell made of its counter (each found by its key):
//! - no request is decided before its app's grants are heard: none is answered applied, replayed or refused when every
//!   run of it before that answer was on the restarted node before it could have heard them;
//! - each request is answered after they're heard, or told unavailable (it never ran) or unknown (it may have run,
//!   stopped before its key was looked up, or nothing was heard of it), and never told failed for a store failure that
//!   didn't happen: its handler's failure is excused only by a fault the seed drew that hurt the store of its request handler, of
//!   a node that ran it or began a start of its counter, or of the restarted node, while it was out (or one lasting
//!   from before then, not yet lifted);
//! - once the faults have stopped and its node can hear its app's grants, a request that waits at a start for them is
//!   decided: S-CLUSTER-03's "requests that arrive before then wait for the ready actor's answer", read as the lead
//!   reads it (12 November): each ask of a guarded counter in flight as the last try's cut ends, inside the quiet
//!   phase, whose start on that node was in its hook at the last look before, is answered applied, replayed or refused
//!   by its first end (`Watch::judged`, at the run's end). Told it never ran, failed, or nothing at all, is no ready
//!   actor's answer, since what the faults did is over and grants once heard are no failure of its start's; told unknown
//!   is allowed only where S-COMMIT-02 puts it, "its holder lost the actor": its node's life ended, or a later start of
//!   its counter began, before that end. An ask told unknown on its own request handler, whose life, begun before the cut ended,
//!   ended after that and by that end, is not judged: its caller went with that node, as a roll's drain takes it
//!   (`Step::Shutdown`, which no `Event::Stopped` tells), so no answer could reach it (hub for Rita, 28 Nov). If none
//!   is left in flight so, the run's end says "nothing tested" and fails.
//!
//! When the restarted node could first have heard its app's grants is read from what an observer sees: the first
//! connection any life of it opened after the restart to the node that held the control actor, the only way there for
//! what it asks of it, or the control actor's start or a run of it on any other node (where it went, the restarted node
//! itself among them), whichever came first. That is the earliest it could have, not when it did: a decision between
//! that moment and its own answer is not caught here.
//!
//! A request waited at a start when, while the node could not have heard, the restarted node's status (S-CLUSTER-07's
//! report, which the run's judge looks at after every transition) had its counter's start in its hook while it was out
//! and had not run.
//!
//! Not placed yet, and not judged: a dropped request doesn't release another's wait. The first rule above holds for
//! every request whatever became of the others, so once one request is dropped while others wait at the same start,
//! they must still decide nothing until the grants can have been heard; `Reached::dropped_while_another_waited` finds
//! such a drop. The faults-on tries send one request at a time, and the last try drops none, so no run here has one
//! request dropped while another waits, and none requires one or says it judged one. B's concurrent front, which the
//! last try's requests ride, can carry such a race; placing it is the next landing's.
//!
//! Not judged here: a fresh life of another node, which no cut holds. It names no SPEC promise until a plant
//! registered for it shows it can fail (run/unit-notes/new-dst-design.md).
use std::cell::RefCell;
use std::collections::BTreeMap;

use super::apps::{self, Place};
use super::invariant::Heard;
use super::storm::{Run, move_of, wait_bound_ms};
use crate::Ending;
use crate::client::To;
use temper_ir::kinds::principal::CallerKind;
use temper_kernel::commit::MoveReply;
use temper_kernel::outcome::{CallEnded, WriteOutcome};
use temper_kernel::start::Holding;
use temper_sim::{ASK_HEAR_ITS_END_MS, Event, Failure, Schedule, Step, WIRE_TURN_MS, World};

/// The guarded counter's one record type.
const COUNTER: &str = "Counter";
/// How many guarded counters a try starts.
const COUNTERS: usize = 4;
/// How long a try's cut lasts once a request waits at a start, each as likely: a schedule draw. It is kept short: while
/// a start waits on the restarted node, the simulator counts that node in its own recovery, which the seed's faults go
/// for the more (`FaultKind::weight_in_recovery`), so a long wait mostly ends in its death.
const CUTS_MS: [u64; 2] = [2_000, 5_000];
/// How many requests a try sends at most, one at a time, until one waits at a start.
const SENDS: usize = 8;
/// How many tries a run makes before it says nothing was tested.
const TRIES: usize = 20;
/// How many requests the last try leaves in flight at once, each to a counter of its own on the restarted node.
const OUT: usize = 2;

/// A request a try sent: to which counter, under which key, through which request handler, and the transition it went at.
#[derive(Clone, Debug)]
struct Sent {
    counter: String,
    key: String,
    entry_node: u64,
    at: usize,
}

/// How a request ended, as its caller heard it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Told {
    /// Applied, replayed or refused: decided.
    Decided(String),
    /// It may have run, or stopped before its key was looked up.
    Unknown(String),
    /// It never ran.
    Unavailable(String),
    /// Its handler failed: told failed for the store.
    HandlerFailed(String),
}

/// What the schedule watches of one node, after every transition (`Judge::watch`): of these actors, each whose start
/// the node reports in its hook (S-CLUSTER-07's report), kept each time that changes, with the transition it changed
/// at. One `held` to S-CLUSTER-03 also keeps each of the shell's asks of one of them in flight as the node's cut ended,
/// its start in its hook just before, and how each ask ended.
#[derive(Clone, Debug, Default)]
pub struct Watch {
    node: u64,
    actors: Vec<String>,
    looks: Vec<(usize, Vec<String>)>,
    held: bool,
    /// The transition the schedule handed the run over at, its faults still on, for the suite's entry to stop them
    /// (`tries`), and the one the node's cut ended at.
    handed_over: Option<usize>,
    lifted: Option<usize>,
    across: Vec<Across>,
    /// Each node up as the cut ended, by its boots then, and the transition its life ended after that, if it has.
    lives: BTreeMap<u64, (u64, Option<usize>)>,
    /// What was in flight as the cut ended, and what the look before it found in its hook, in words, for a run that
    /// says nothing was tested.
    at_its_end: String,
}

/// An ask of a watched actor in flight as the cut ended, its start in its hook just before.
#[derive(Clone, Debug)]
struct Across {
    actor: String,
    key: String,
    at: usize,
    /// The node's life ended, or a start of the actor began, before its end: its holder lost the actor.
    lost: bool,
    /// Its first end, as the caller's node heard it, and the transition it came at.
    end: Option<Event>,
    ended_at: Option<usize>,
}

impl Watch {
    /// A watch of these actors on this node, held to nothing but what its schedule reads of its looks.
    fn of(node: u64, actors: Vec<String>) -> Self {
        Self {
            node,
            actors,
            ..Self::default()
        }
    }

    /// The same, held to S-CLUSTER-03 as the node's cut ends.
    fn held(node: u64, actors: Vec<String>) -> Self {
        Self {
            held: true,
            ..Self::of(node, actors)
        }
    }

    /// A look after this transition, with the shell's asks in flight.
    pub fn look(&mut self, world: &World<'_>, asking: &[Heard]) {
        let now = world.transition();
        let nodes = world.nodes();
        let hooked: Vec<String> = nodes
            .iter()
            .find(|view| view.id() == self.node)
            .map(|view| {
                let reports = view.actor_reports().into_iter();
                let hooked = reports.filter(|report| {
                    matches!(report.holding, Holding::InItsHook) && self.actors.contains(&report.actor)
                });
                hooked.map(|report| report.actor).collect()
            })
            .unwrap_or_default();
        for (node, (boots, ended)) in &mut self.lives {
            let up = nodes.iter().find(|view| view.id() == *node);
            if ended.is_none() && up.is_none_or(|view| view.boots() != *boots) {
                *ended = Some(now);
            }
        }
        let before = self.looks.last().map(|(_, last)| last.clone()).unwrap_or_default();
        if self.looks.last().is_none_or(|(_, last)| *last != hooked) {
            self.looks.push((now, hooked));
        }
        let cut = world.connections_cut().filter(|((from, _), _)| *from == self.node);
        if !self.held || self.lifted.is_some() || cut.is_some() {
            return;
        }
        self.lifted = Some(now);
        self.lives = nodes.iter().map(|view| (view.id(), (view.boots(), None))).collect();
        let waiting = asking.iter().filter(|ask| before.contains(&ask.actor));
        self.across = waiting
            .filter_map(|ask| {
                Some(Across {
                    actor: ask.actor.clone(),
                    key: move_of(&ask.body)?.key,
                    at: now,
                    lost: false,
                    end: None,
                    ended_at: None,
                })
            })
            .collect();
        let in_flight: Vec<&str> = asking.iter().map(|ask| ask.actor.as_str()).collect();
        self.at_its_end =
            format!("the asks in flight then were of {in_flight:?}, the starts in their hook just before {before:?}");
    }

    /// An event at this transition.
    pub fn heard(&mut self, event: &Event, at: usize) {
        for across in self.across.iter_mut().filter(|across| across.end.is_none()) {
            match event {
                Event::RestoreBegan { actor, .. } if *actor == across.actor => across.lost = true,
                Event::Stopped { node, .. } | Event::NodeLost { node, .. } if *node == self.node => across.lost = true,
                Event::Answered { actor, body, .. } | Event::NotAnswered { actor, body, .. }
                    if *actor == across.actor && move_of(body).is_some_and(|asked| asked.key == across.key) =>
                {
                    across.end = Some(event.clone());
                    across.ended_at = Some(at);
                }
                _ => {}
            }
        }
    }

    /// Its first end was unknown, heard on its request handler, a node up as the cut ended whose life ended after that and by
    /// that end: its caller went with that node, so it says nothing of the ready actor's answer. An unknown heard on a
    /// request handler that lives is judged.
    fn caller_went(&self, across: &Across) -> bool {
        let (Some(end @ Event::NotAnswered { node, .. }), Some(at)) = (&across.end, across.ended_at) else {
            return false;
        };
        let went = self.lives.get(node).and_then(|(_, ended)| *ended);
        matches!(told(end), Some(Told::Unknown(_))) && went.is_some_and(|ended| ended <= at)
    }

    /// The schedule hands the run over now, its faults still on.
    fn hand_over(&mut self, at: usize) {
        self.handed_over = Some(at);
    }

    /// S-CLUSTER-03's liveness clause, at the run's end, for a watch held to it: the node's cut ended after the
    /// schedule handed the run over, so once the faults were over, and each ask in flight then at a start in its hook got
    /// the ready actor's answer by its first end, or its holder lost the actor and it was told unknown.
    pub fn judged(&self) -> Result<(), String> {
        if !self.held {
            return Ok(());
        }
        let in_the_quiet_phase = matches!((self.handed_over, self.lifted), (Some(over), Some(lifted)) if lifted > over);
        let judged: Vec<&Across> = self.across.iter().filter(|across| !self.caller_went(across)).collect();
        if !in_the_quiet_phase || judged.is_empty() {
            return Err(format!(
                "nothing tested: no ask was in flight at a start in its hook on node {} as its cut ended once the \
                 faults were over (the run handed over at transition {:?}, the cut ended at {:?}; {}; {} told unknown \
                 as their entry node's life ended): the liveness clause tested nothing",
                self.node,
                self.handed_over,
                self.lifted,
                self.at_its_end,
                self.across.len() - judged.len()
            ));
        }
        for across in judged {
            let told = across.end.as_ref().and_then(told);
            match &told {
                Some(Told::Decided(_)) => {}
                Some(Told::Unknown(_)) if across.lost => {}
                _ => {
                    return Err(format!(
                        "the ask of {} under key {} waited at its start on node {} for its app's grants as the node's \
                         cut ended, once the faults were over (transition {}), and its first end was {told:?}{}, not \
                         the ready actor's answer: S-CLUSTER-03, \"requests that arrive before then wait for the ready \
                         actor's answer\"",
                        across.actor,
                        across.key,
                        self.node,
                        across.at,
                        if across.lost {
                            ", its holder having lost the actor"
                        } else {
                            ""
                        }
                    ));
                }
            }
        }
        Ok(())
    }
}

/// How each request of a try that waited at a start did, and what else the try came to, in words, for a run that
/// says nothing was tested.
#[derive(Debug, Default)]
struct Reached {
    /// By its place among those sent: from the transition a look first found it waiting, until it ran, ended or its
    /// node could first hear, and whether it was dropped then, ending undecided and unrun.
    waited: Vec<(usize, usize, usize, bool)>,
    came_to: String,
}

impl Reached {
    /// A request was dropped while it waited at a start while another waited, and went on waiting: what B's
    /// concurrent front will let a try reach (the module's doc), and never one here.
    fn dropped_while_another_waited(&self) -> bool {
        self.waited.iter().any(|(dropped, _, until, gone)| {
            *gone
                && self
                    .waited
                    .iter()
                    .any(|(other, from, other_until, _)| other != dropped && *from <= *until && *other_until > *until)
        })
    }

    fn said(&self) -> String {
        let dropped = self.waited.iter().filter(|(_, _, _, gone)| *gone).count();
        format!(
            "{} waited at a start, {dropped} dropped while waiting, {} while another waited; {}",
            self.waited.len(),
            usize::from(self.dropped_while_another_waited()),
            self.came_to
        )
    }
}

fn failed(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.swarm.seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}

/// The nodes up now.
fn nodes(run: &Run) -> Vec<u64> {
    run.sim.world().nodes().iter().map(temper_sim::NodeView::id).collect()
}

/// The node that holds this actor now, as its status reports it at the epoch the bucket's owner record names, or else
/// the one that record names.
fn holder(run: &Run, actor: &str) -> Option<u64> {
    let serving = nodes(run).into_iter().find(|node| {
        run.observed(|seen| seen.holding(*node))
            .iter()
            .any(|held| held == actor)
    });
    serving.or_else(|| run.sim.world().owner(actor).and_then(|(node, _)| node))
}

/// What a schedule heard (`Judge::listened`): each event, with the transition it came at and the run's clock then.
type Listened = (usize, u64, Event);

/// A look at the restarted node's status (`Watch`): the transition it changed at, and each counter whose start it had
/// in its hook from then on.
type Look = (usize, Vec<String>);

/// This long passes on the run's clock, the seed's schedule and faults running as ever, with the timers of every node
/// of the run, so that one that comes back meanwhile runs as soon as it is up.
fn pass(run: &mut Run, ms: u64) -> Result<(), Failure> {
    let every = run.swarm.nodes.clone();
    run.sim.pass(ms, &every, &mut run.judge)
}

/// Every step the run took, each with the transition it made (its index plus one).
fn steps_taken(run: &Run) -> Vec<(usize, Step)> {
    let taken = RefCell::new(vec![]);
    let _ = run.sim.took(|step| {
        let mut taken = taken.borrow_mut();
        let at = taken.len() + 1;
        taken.push((at, step.clone()));
        false
    });
    taken.into_inner()
}

/// How a step the run took hurts this node's store, if it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hurt {
    /// Where it stands: a handler or hook failed, or a disk work or a store request of the node's failed.
    Once,
    /// From that step on, until a later one lifts it: a full disk, reads failing or refused, syncs lost, writes met.
    Lasting,
    /// From that step on, until the node loses its disk: what a fault tore or changed on it.
    Damage,
    /// It lifts what lasts.
    Lifts,
}

fn hurt_of(step: &Step, node: u64) -> Option<Hurt> {
    let hurt = match step {
        Step::FailDisk(on, _) | Step::Abort(on) | Step::FailHook(on, _) if *on == node => Hurt::Once,
        Step::Lose(id)
        | Step::Drop(id)
        | Step::Timeout(id)
        | Step::Corrupt(id)
        | Step::TearRead(id)
        | Step::ApplyHiding(id, _)
            if id.process().node == node =>
        {
            Hurt::Once
        }
        Step::FillDisk(on, Some(_))
        | Step::NoRoom(on, _)
        | Step::FailReads(on, true)
        | Step::RefuseNextRead(on, true)
        | Step::LoseSyncs(on, true)
        | Step::ContendEntries(on, _)
            if *on == node =>
        {
            Hurt::Lasting
        }
        Step::TearDiskWork(on, _)
        | Step::CrashInWork(on, ..)
        | Step::PowerLoss(on, _)
        | Step::CorruptDisk(on, _)
        | Step::CorruptDiskBytes(on, _)
            if *on == node =>
        {
            Hurt::Damage
        }
        Step::FillDisk(on, None)
        | Step::FreeDisk(on)
        | Step::FailReads(on, false)
        | Step::RefuseNextRead(on, false)
        | Step::LoseSyncs(on, false)
            if *on == node =>
        {
            Hurt::Lifts
        }
        _ => return None,
    };
    Some(hurt)
}

/// Whether a fault the seed drew hurt this node's store at some point from `from` to `to`, by every step the run took:
/// one where it stood then, one that lasted from earlier and was not lifted before, or damage its disk had not lost
/// since (a lost node's disk goes with it).
fn store_hurt(steps: &[(usize, Step)], node: u64, (from, to): (usize, usize)) -> bool {
    let (mut lasting, mut damaged) = (false, false);
    for (at, step) in steps.iter().filter(|(at, _)| *at <= to) {
        if matches!(step, Step::LoseNode(on) if *on == node) {
            if *at >= from {
                return true;
            }
            (lasting, damaged) = (false, false);
        }
        match hurt_of(step, node) {
            Some(Hurt::Once) if *at >= from => return true,
            Some(Hurt::Lasting) => lasting = true,
            Some(Hurt::Damage) => damaged = true,
            Some(Hurt::Lifts) if *at < from => lasting = false,
            _ => {}
        }
        if *at >= from && (lasting || damaged) {
            return true;
        }
    }
    lasting || damaged
}

/// How this ending of a call reads, as its caller hears it, in the kernel's terms (`Event::call_ended`).
fn told(event: &Event) -> Option<Told> {
    let (_, ended) = event.call_ended()?;
    let error = match event {
        Event::NotAnswered { error, .. } => error.clone(),
        _ => String::new(),
    };
    Some(match ended {
        CallEnded::Replied(reply) => match MoveReply::from_bytes(reply) {
            Ok(MoveReply::BeforeItsKey { why }) => Told::Unknown(format!("stopped before its key: {why}")),
            Ok(decided) => Told::Decided(format!("{decided:?}")),
            Err(why) => Told::Decided(format!("a reply that reads as no move's ({why:?})")),
        },
        CallEnded::HandlerFailed => Told::HandlerFailed(error),
        CallEnded::NeverRan => Told::Unavailable(error),
        CallEnded::MayHaveRun => Told::Unknown(error),
    })
}

/// Whether this ask is of this request's counter, its move under the request's key, in whichever form the shell asked
/// it.
fn of_it(sent: &Sent, (actor, body): (&str, &[u8])) -> bool {
    actor == sent.counter && move_of(body).is_some_and(|asked| asked.key == sent.key)
}

/// Each end its node's shell heard of each request's asks of its counter, in order, by its place among those sent,
/// with the transition it came at. The shell builds the move it asks of the counter, so its asks are found by their
/// key, which is the request's own.
fn ends(listened: &[Listened], sent: &[Sent]) -> BTreeMap<usize, Vec<(usize, Event)>> {
    let mut ended: BTreeMap<usize, Vec<(usize, Event)>> = BTreeMap::new();
    for (at, _, event) in listened {
        let (Event::Answered { actor, body, .. } | Event::NotAnswered { actor, body, .. }) = event else {
            continue;
        };
        if let Some(one) = sent.iter().position(|sent| of_it(sent, (actor, body))) {
            ended.entry(one).or_default().push((*at, event.clone()));
        }
    }
    ended
}

/// Each run of this request's handler up to this transition, by its transition and node.
fn runs_of(listened: &[Listened], sent: &Sent, by: usize) -> Vec<(usize, u64)> {
    let runs = listened.iter().filter_map(|(at, _, event)| match event {
        Event::Started { node, actor, body, .. } if *at <= by && of_it(sent, (actor, body)) => Some((*at, *node)),
        _ => None,
    });
    runs.collect()
}

/// The control actor's start, or a run of it, from this transition on, on any node but the one the cut keeps the
/// restarted node from, which it held then: where the control actor went, the restarted node itself among them, the
/// cut no longer keeps it from. The transition.
fn control_elsewhere(listened: &[Listened], (held_on, control): (u64, &str), from: usize) -> Option<usize> {
    let on = listened.iter().find(|(at, _, event)| match event {
        Event::Started { node: on, actor, .. } | Event::RestoreBegan { node: on, actor, .. } => {
            *at >= from && actor == control && *on != held_on
        }
        _ => false,
    });
    on.map(|(at, _, _)| *at)
}

/// The first transition from `from` until `to` at which the node's status had this counter's start in its hook, by
/// the looks, each of which holds from its transition until the next.
fn hooked_in(looks: &[(usize, Vec<String>)], counter: &str, (from, to): (usize, usize)) -> Option<usize> {
    let then = looks.iter().rev().find(|(at, _)| *at <= from);
    if then.is_some_and(|(_, hooked)| hooked.iter().any(|one| one == counter)) {
        return Some(from);
    }
    let mut later = looks.iter().filter(|(at, _)| *at > from && *at < to);
    later
        .find(|(_, hooked)| hooked.iter().any(|one| one == counter))
        .map(|(at, _)| *at)
}

/// The run's tries at the race under the seed's faults, once the guarded counter is installed, until one reached it,
/// and then the last try, which leaves requests waiting at the restarted node's starts as it hands the run over: what
/// the suite's entry runs before the quiet phase (mod.rs).
pub fn tries(run: &mut Run) -> Result<(), Failure> {
    let Some(place) = run.more.first().copied().flatten() else {
        return Err(failed(
            run,
            "nothing tested: the guarded counter was not installed".to_owned(),
        ));
    };
    let mut started = vec![];
    let mut missed = vec![];
    let mut reached = false;
    for at in 0..TRIES {
        if reached {
            match last_try(run, (place, at), &mut started)? {
                Ok(()) => {
                    let at = run.sim.world().transition();
                    if let Some(watch) = run.judge.watch.as_mut() {
                        watch.hand_over(at);
                    }
                    return Ok(());
                }
                Err(why) => missed.push(format!("last try {at} not placed: {why}")),
            }
        } else {
            match a_try(run, (place, at), &mut started)? {
                Ok(this) if !this.waited.is_empty() => reached = true,
                Ok(this) => missed.push(format!("try {at}: {}", this.said())),
                Err(why) => missed.push(format!("try {at} not placed: {why}")),
            }
        }
        // A lease passes before the next try, the seed's schedule running as ever, so a cluster the faults have left
        // with too few nodes up has the time a supervisor takes to bring them back.
        let lease_ms = run.sim.lease_ms();
        pass(run, lease_ms)?;
    }
    Err(failed(
        run,
        format!(
            "in {TRIES} tries, {}: nothing tested ({})",
            if reached {
                "no last try left a request waiting at the restarted node's start as it handed the run over"
            } else {
                "no request waited at a start for its app's grants while its node could not have heard them"
            },
            missed.join("; ")
        ),
    ))
}

/// The run, holding the guarded counter too, which its first tenant installs through the front with the seed's faults
/// held, as the storm's apps are installed, and then the faults begin (decision 207): installing is not its subject (the
/// installs storm's, storm::INSTALLS).
pub fn run_of(seed: u64) -> Result<Run, Ending> {
    let guarded = apps::guarded().map_err(|why| Ending::failed(String::new(), why))?;
    Run::start_set_up_before_the_faults(seed, vec![("guarded", guarded)])
}

/// While the node's cut holds, the fronts turn until the node's status has a counter's start in its hook while a
/// request under one of these keys has its ask of that counter in flight, out at least `aged_ms` on the run's clock since
/// it was first seen: whether one did before the cut ended or the requests did. Each ask made meanwhile is said in
/// `seen`, for a try that says why it reached nothing.
///
/// A cut that waits on this holds for the suite's bound on any wait (`wait_bound_ms`: twelve leases, twice the widest
/// skew and one ask's whole wait, as temperd's own quiet phase allows each wait), not for a drawn time: how long a
/// request's shell takes over its asks before its counter's under the seed's faults is the faults', and a fixed cut
/// mostly ended first (15 s at seed 1, 485a0f54e0, where a request was still in those asks 85 s after it began). A cut
/// that ends with none waiting says so, and the try reached nothing.
fn until_one_waits(
    run: &mut Run,
    node: u64,
    (keys, aged_ms): (&[String], u64),
    seen: &mut Vec<String>,
) -> Result<bool, Failure> {
    let mut out_since: BTreeMap<u64, u64> = BTreeMap::new();
    loop {
        let now_ms = run.sim.world().elapsed_ms();
        for ask in &run.judge.asking {
            out_since.entry(ask.id).or_insert(now_ms);
            let said = format!("{} {:?}", ask.actor, ask.to);
            if seen.len() < 16 && !seen.contains(&said) {
                seen.push(said);
            }
        }
        let cut = run.sim.world().connections_cut();
        if !cut.is_some_and(|((from, _), _)| from == node) {
            return Ok(false);
        }
        let watch = run.judge.watch.as_ref();
        let hooked = watch
            .and_then(|watch| watch.looks.last())
            .map(|(_, hooked)| hooked.clone());
        let hooked = hooked.unwrap_or_default();
        let waiting = run.judge.asking.iter().any(|ask| {
            let aged = out_since
                .get(&ask.id)
                .is_some_and(|since| now_ms.saturating_sub(*since) >= aged_ms);
            aged && hooked.contains(&ask.actor) && move_of(&ask.body).is_some_and(|asked| keys.contains(&asked.key))
        });
        if waiting {
            return Ok(true);
        }
        if run.a_turn()? == 0 {
            return Ok(false);
        }
    }
}

/// The last try, under the seed's faults, on fresh counters placed as a try places its own (`placed`): the node holding
/// the most of them is restarted once more, under a cut of its connections to the control actor's node, and a request to
/// each of its counters, up to `OUT`, is begun at another node's front and left in flight. The cut holds until the
/// node's status has one of those counters' starts in its hook while that request's ask of it is in flight
/// (`until_one_waits`), its ask out `ASK_HEAR_ITS_END_MS`: then the cut is set to end a wire's turn later and the run is
/// handed over, with the requests in flight, for the quiet phase, whose own end of the faults waits out the cut
/// (`Sim::quiet`), and the run's judge holds each ask in flight as the cut ends to S-CLUSTER-03 (`Watch::judged`). What
/// did not come to that is drained, under the faults, and why is said.
fn last_try(
    run: &mut Run,
    (place, at): (Place, usize),
    started: &mut Vec<(String, String)>,
) -> Result<Result<(), String>, Failure> {
    // Fresh counters, placed as a try places its own: an actor left idle between tries unloads, and the control actor
    // with them, so the run's older counters may be held by no node.
    let mut draw = Schedule::stream(run.swarm.seed, &format!("grants wait last {at}"));
    let ((node, control_on), counters) = match placed(run, (place, &format!("l{at}")), &mut draw, started)? {
        Ok(placed) => placed,
        Err(why) => return Ok(Err(why)),
    };
    let entry_nodes: Vec<u64> = nodes(run)
        .into_iter()
        .filter(|entry_node| *entry_node != node)
        .collect();
    if entry_nodes.is_empty() {
        return Ok(Err(format!("no node but node {node} was up to be an entry node")));
    }
    let counters: Vec<(String, String)> = counters.into_iter().take(OUT).collect();
    let names: Vec<String> = counters.iter().map(|(_, actor)| actor.clone()).collect();
    run.judge.watch = Some(Watch::held(node, names));
    let until = run.sim.world().elapsed_ms().saturating_add(wait_bound_ms(run));
    run.sim.cut_connections((node, control_on), until);
    run.apply(Step::Crash(node))?;
    // The seed's schedule may bring it back first, as a supervisor does.
    if !nodes(run).contains(&node) {
        run.apply(Step::Boot(node))?;
    }
    let principal = apps::caller(place.tenant, CallerKind::Person);
    let mut keys = vec![];
    for (one, (record, _)) in counters.iter().enumerate() {
        let input = vec![("amount".to_owned(), apps::int(1))];
        let key = format!("{record}-last-{one}");
        let request = apps::a_move(place, (COUNTER, record), ("bump", input), principal.clone(), &key)
            .map_err(|why| failed(run, why))?;
        let entry_node = entry_nodes[one % entry_nodes.len()];
        run.begin(To::Prefer(entry_node), &request)?;
        keys.push(key);
    }
    let mut seen: Vec<String> = vec![];
    if until_one_waits(run, node, (&keys, ASK_HEAR_ITS_END_MS), &mut seen)? {
        // The faults stop at this moment on the run's clock (`Sim::quiet` clears them first), so a cut that ends a
        // wire's turn from now ends inside the quiet phase, the start still in its hook.
        let ends = run.sim.world().elapsed_ms().saturating_add(WIRE_TURN_MS);
        run.sim.cut_connections((node, control_on), ends);
        return Ok(Ok(()));
    }
    let (ended_ms, in_flight) = (run.sim.world().elapsed_ms(), run.front.in_flight());
    run.sim.cut_connections((node, control_on), ended_ms);
    let looks = run.judge.watch.take().map(|watch| watch.looks).unwrap_or_default();
    run.drain()?;
    Ok(Err(format!(
        "node {node}'s cut ended, or its requests did, before one waited at its counter's start there in flight (its \
         looks {looks:?}; {in_flight} in flight at the end, at {ended_ms} ms of the cut's {until}; asks seen {seen:?})"
    )))
}

/// Where a try's race is: the node restarted and the node holding the control actor, and the restarted node's counters,
/// each by its record and its actor.
type Placed = ((u64, u64), Vec<(String, String)>);

/// Fresh guarded counters, `COUNTERS` of them under this tag, started through request handlers that don't hold the app's control
/// actor, from one the seed draws on, a counter a request handler, each added to `started`: the node up that holds the most of them
/// of those that don't hold the control actor, the node that does, and its counters there; or why none was.
fn placed(
    run: &mut Run,
    (place, tag): (Place, &str),
    draw: &mut Schedule,
    started: &mut Vec<(String, String)>,
) -> Result<Result<Placed, String>, Failure> {
    let control = place.control();
    // Counters started through request handlers that don't hold the app's control actor, from one the seed draws on, a counter a
    // request handler: the node that holds the most of them of those that don't is the one restarted.
    let holds_control = holder(run, &control);
    let through: Vec<u64> = nodes(run)
        .into_iter()
        .filter(|node| Some(*node) != holds_control)
        .collect();
    if through.is_empty() {
        return Ok(Err(format!(
            "no node was up but the control actor's, {holds_control:?}"
        )));
    }
    let first = draw.choose(through.len());
    let principal = apps::caller(place.tenant, CallerKind::Person);
    let (mut fresh, mut outcomes) = (vec![], vec![]);
    for one in 0..COUNTERS {
        let entry_node = through[(first + one) % through.len()];
        let record = format!("{tag}-{one}");
        let input = vec![("from_count".to_owned(), apps::int(0))];
        let key = format!("{record}-start");
        let start = apps::a_move(place, (COUNTER, &record), ("start", input), principal.clone(), &key)
            .map_err(|why| failed(run, why))?;
        let asked = run.ask(To::Prefer(entry_node), &start)?;
        // The quiet phase asks each actor a caller wrote to to decide a write, this one among them.
        run.wrote(&start.actor, (place, COUNTER, &record));
        let outcome = asked.ended.as_ref().and_then(Event::write_outcome);
        outcomes.push(match &outcome {
            Some(WriteOutcome::Committed { .. }) => "committed",
            Some(WriteOutcome::Refused { .. }) => "refused",
            Some(_) => "unknown",
            None => "no end",
        });
        if matches!(outcome, Some(WriteOutcome::Committed { .. })) {
            started.push((record.clone(), start.actor.clone()));
            fresh.push((record, start.actor));
        }
    }
    let (holds_control, up) = (holder(run, &control), nodes(run));
    let mut on: BTreeMap<u64, Vec<(String, String)>> = BTreeMap::new();
    let mut held_by = vec![];
    for counter in fresh {
        let holds = holder(run, &counter.1);
        held_by.push(holds);
        if let Some(node) = holds.filter(|node| Some(*node) != holds_control && up.contains(node)) {
            on.entry(node).or_default().push(counter);
        }
    }
    let Some((restarted, counters)) = on.into_iter().max_by_key(|(_, counters)| counters.len()) else {
        return Ok(Err(format!(
            "no counter started through nodes {through:?} ({outcomes:?}, held by {held_by:?}) was held by a node up, \
             {up:?}, but the control actor's, {holds_control:?}"
        )));
    };
    if nodes(run).iter().all(|node| *node == restarted) {
        return Ok(Err(format!("no node but node {restarted} was up to be an entry node")));
    }
    let Some(control_on) = holds_control else {
        return Ok(Err("no node was seen to hold the control actor".to_owned()));
    };
    Ok(Ok(((restarted, control_on), counters)))
}

/// One try at the race on fresh counters: what it reached if it was placed, and `Err` if something broke. Each counter
/// it started is added to `started`.
fn a_try(
    run: &mut Run,
    (place, at): (Place, usize),
    started: &mut Vec<(String, String)>,
) -> Result<Result<Reached, String>, Failure> {
    let control = place.control();
    let mut draw = Schedule::stream(run.swarm.seed, &format!("grants wait {at}"));
    let ((restarted, control_on), counters) = match placed(run, (place, &format!("g{at}")), &mut draw, started)? {
        Ok(placed) => placed,
        Err(why) => return Ok(Err(why)),
    };
    let principal = apps::caller(place.tenant, CallerKind::Person);
    // From the restart on, everything is heard, the restarted node's status is looked at after every transition, and
    // no life of the restarted node opens a connection to the node holding the control actor while the cut holds.
    let names: Vec<String> = counters.iter().map(|(_, actor)| actor.clone()).collect();
    run.judge.listened = Some(vec![]);
    run.judge.watch = Some(Watch::of(restarted, names));
    let from = run.sim.world().transition();
    let cut_ms = CUTS_MS[draw.choose(CUTS_MS.len())];
    let holds = run.sim.world().elapsed_ms().saturating_add(wait_bound_ms(run));
    run.sim.cut_connections((restarted, control_on), holds);
    run.apply(Step::Crash(restarted))?;
    // The seed's schedule may bring it back first, as a supervisor does.
    if !nodes(run).contains(&restarted) {
        run.apply(Step::Boot(restarted))?;
    }
    // While the cut holds, one request at a time goes to a counter it holds, each from another caller, through the next
    // request handler up but the restarted node, each a single try at that node's front, until one waits at its counter's start
    // (`until_one_waits`); each that doesn't goes to its end before the next.
    let (mut sent, mut seen, mut waits): (Vec<Sent>, Vec<String>, bool) = (vec![], vec![], false);
    while !waits && sent.len() < SENDS && run.sim.world().elapsed_ms() < holds {
        let entry_nodes: Vec<u64> = nodes(run).into_iter().filter(|node| *node != restarted).collect();
        let Some(entry_node) = entry_nodes.get((sent.len() + at) % entry_nodes.len().max(1)).copied() else {
            break;
        };
        let Some((record, actor)) = counters.get(sent.len() % counters.len()) else {
            break;
        };
        let input = vec![("amount".to_owned(), apps::int(1))];
        let key = format!("{record}-bump-{}", sent.len());
        let request = apps::a_move(place, (COUNTER, record), ("bump", input), principal.clone(), &key)
            .map_err(|why| failed(run, why))?;
        sent.push(Sent {
            counter: actor.clone(),
            key: key.clone(),
            entry_node,
            at: run.sim.world().transition(),
        });
        run.begin_once(entry_node, &request)?;
        waits = until_one_waits(run, restarted, (&[key], 0), &mut seen)?;
        if !waits {
            run.drain()?;
        }
    }
    // The cut ends the drawn time after a request was found waiting, or now if none was, and the request goes on to its
    // end: the seed's schedule runs, faults and all, until both have.
    let now = run.sim.world().elapsed_ms();
    let until = now.saturating_add(if waits { cut_ms } else { 0 });
    run.sim.cut_connections((restarted, control_on), until);
    run.drain()?;
    let now = run.sim.world().elapsed_ms();
    if now < until {
        pass(run, until - now)?;
    }
    let listened = run.judge.listened.take().unwrap_or_default();
    let looks = run.judge.watch.take().map(|watch| watch.looks).unwrap_or_default();
    let steps = steps_taken(run);
    judged(
        run,
        ((restarted, control_on), &control, from),
        &sent,
        (&listened, &steps, &looks),
    )
    .map(Ok)
}

/// The try judged, by what an observer saw of it: what it reached, or what broke.
fn judged(
    run: &Run,
    ((restarted, held_on), control, from): ((u64, u64), &str, usize),
    sent: &[Sent],
    (listened, steps, looks): (&[Listened], &[(usize, Step)], &[Look]),
) -> Result<Reached, Failure> {
    // The first moment the restarted node could have heard its app's grants: its first connection to the node that
    // held the control actor, or the control actor's start or run anywhere else.
    let opened = steps
        .iter()
        .find(|(at, step)| {
            *at > from && matches!(step, Step::NetOpen(opener, to) if (*opener, *to) == (restarted, held_on))
        })
        .map(|(at, _)| *at);
    let moved = control_elsewhere(listened, (held_on, control), from);
    let could_hear = opened.unwrap_or(usize::MAX).min(moved.unwrap_or(usize::MAX));
    let ended = ends(listened, sent);
    let mut reached = Reached::default();
    let mut told_so: BTreeMap<&str, usize> = BTreeMap::new();
    for (one, request) in sent.iter().enumerate() {
        let ends_of: &[(usize, Event)] = ended.get(&one).map_or(&[], Vec::as_slice);
        // Every end its shell heard of it is held to the first two rules, each by the runs of it before that end.
        for (ended_at, event) in ends_of {
            let runs = runs_of(listened, request, *ended_at);
            let word = match told(event) {
                Some(Told::Decided(how)) => {
                    let before_hearing = runs.iter().all(|(at, node)| *node == restarted && *at < could_hear);
                    if before_hearing && (!runs.is_empty() || *ended_at < could_hear) {
                        return Err(failed(
                            run,
                            format!(
                                "request {one} to {} under key {}, sent through node {} at transition {}, was answered \
                                 {how} at {ended_at}, and every run of it was on node {restarted} before that node \
                                 could have heard its app's grants (at {could_hear} at the earliest): runs {runs:?}",
                                request.counter, request.key, request.entry_node, request.at
                            ),
                        ));
                    }
                    "decided"
                }
                Some(Told::HandlerFailed(how)) => {
                    // Each node that could have failed it for its store: its request handler, each that ran it, the restarted
                    // node, and each that began a start of its counter while it was out.
                    let mut by: Vec<u64> = runs.iter().map(|(_, node)| *node).collect();
                    by.extend([request.entry_node, restarted]);
                    by.extend(listened.iter().filter_map(|(at, _, event)| match event {
                        Event::RestoreBegan { node, actor, .. }
                            if *actor == request.counter && *at >= request.at && at <= ended_at =>
                        {
                            Some(*node)
                        }
                        _ => None,
                    }));
                    if !by.iter().any(|node| store_hurt(steps, *node, (request.at, *ended_at))) {
                        return Err(failed(
                            run,
                            format!(
                                "request {one} to {} under key {}, sent through node {} at transition {}, was told at \
                                 {ended_at} that its handler failed ({how}), a store failure, and no fault the seed \
                                 drew hurt the store of node {by:?} while it was out: runs {runs:?}",
                                request.counter, request.key, request.entry_node, request.at
                            ),
                        ));
                    }
                    "failed"
                }
                Some(Told::Unknown(_)) => "unknown",
                Some(Told::Unavailable(_)) => "unavailable",
                None => "other",
            };
            *told_so.entry(word).or_default() += 1;
        }
        // It waited at a start if a look found its counter's start in its hook on the restarted node while it was out,
        // unrun, and the node could not yet have heard.
        let first_end = ends_of.first().map(|(at, event)| (*at, told(event)));
        let ended_at = first_end.as_ref().map_or(usize::MAX, |(at, _)| *at);
        let first_run = runs_of(listened, request, ended_at)
            .first()
            .map_or(usize::MAX, |(at, _)| *at);
        let until = ended_at.min(first_run).min(could_hear);
        if let Some(found) = hooked_in(looks, &request.counter, (request.at, until)) {
            let decided = matches!(first_end, Some((_, Some(Told::Decided(_)))));
            let dropped = ended_at < could_hear && first_run >= ended_at && !decided;
            reached.waited.push((one, found, until, dropped));
        }
    }
    let restores = listened
        .iter()
        .filter(|(_, _, event)| matches!(event, Event::RestoreBegan { node, .. } if *node == restarted))
        .count();
    let mut stops: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, _, event) in listened {
        if let Event::Stopped { node, reason } = event
            && *node == restarted
        {
            *stops.entry(reason.as_str()).or_default() += 1;
        }
    }
    let hooked = looks.iter().filter(|(_, counters)| !counters.is_empty()).count();
    reached.came_to = format!(
        "node {restarted}: {} requests sent, their asks ended {told_so:?}, {restores} starts begun there, its stops \
         {stops:?}, {hooked} of {} looks found a start in its hook, could hear from {could_hear}",
        sent.len(),
        looks.len()
    );
    Ok(reached)
}
