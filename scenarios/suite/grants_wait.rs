//! A written schedule: starts that wait for their app's grants, reached under the run's faults, with a waiting request
//! dropped while others still wait, and then the suite's quiet phase. Its app is the guarded counter
//! (apps/guarded.qnt), whose stop takes a role, so its policy reads a grant and a node decides its moves only under
//! what it has heard of the app's control actor's log.
//!
//! A try starts guarded counters through doors that don't hold the app's control actor, and restarts the node holding
//! the most of them of those that don't. From just before the restart until the schedule lifts it, no life of that
//! node opens a connection to another node (`Sim::cut_connections_from`, a one-way cut the schedule places, as it
//! places a pause): nothing it asks can leave it, so it can hear nothing of its app's grants, while its peers'
//! connections to it stay open, so callers' requests reach it and its answers go back on them. Through the other nodes'
//! doors, each a single try sent at once with nothing waited for, as separate callers send, requests go to the
//! counters it holds, `OUT_EACH` out to each at a time; each that ends is followed by another caller's, up to
//! `SENDS_EACH`. A drawn moment into the cut, the node of a caller whose request is out dies (a door that doesn't hold
//! the control actor). The cut lasts at least a drawn short time, and past that until a request is seen waiting at a
//! start now and one seen dropped while another waited (in this try or an earlier one), or `CUT_MORE_MS` more has
//! passed. Then it is lifted. If requests still wait at a start as it is, and a drop was seen, the suite's quiet phase
//! runs (quiet.rs's `settle`, the faults' end and all it holds) and the run ends; otherwise the run goes on, its faults
//! on, until every request has ended or its callers' waits are over, and another try follows on fresh counters, a
//! lease of the run's clock between, up to `TRIES`. A run whose quiet phase never came says "nothing tested" and fails.
//! The seed's faults stay on until the quiet phase, and the suite's invariants judge every step, as in the storm.
//!
//! What it judges, in SPEC's words: S-CLUSTER-03, "requests that arrive before then wait for the ready actor's answer
//! or its typed failure, never an answer from partly recovered or older state"; S-POLICY-04, "the authority that
//! decides a request is the projection of those committed entries up to the position the deciding node has adopted";
//! S-CLUSTER-06, a start reads "the pointer and grants its node has adopted from the app's control actor"; and
//! S-COMMIT-02, a write is "refused or failed only when nothing of its move was committed", "unknown only when the
//! kernel cannot tell yet", and an answer never claims more than the kernel knows. So:
//! - no request is decided before its app's grants are heard: none is answered applied, replayed or refused when every
//!   run of it before that answer was on the restarted node before it could have heard them;
//! - each request is answered after they're heard, or told unavailable (it never ran) or unknown (it may have run,
//!   stopped before its key was looked up, or nothing was heard of it), and never told failed for a store failure that
//!   didn't happen: its handler's failure is excused only by a fault the seed drew that hurt the store of its door, of
//!   a node that ran it or began a start of its counter, or of the restarted node, while it was out (or one lasting
//!   from before then, not yet lifted);
//! - a dropped request doesn't release another's wait: the first rule holds for every request whatever became of the
//!   others, so one dropped while others wait leaves them deciding nothing until the grants can have been heard;
//! - once the faults have stopped and its node can hear its app's grants, a request that waits at a start for them is
//!   decided: S-CLUSTER-03's "requests that arrive before then wait for the ready actor's answer", read as the lead
//!   reads it (12 November): each request still waiting at a start as the quiet phase begins, and still out when its
//!   node could first hear its app's grants (its first connection out after the cut), is answered applied,
//!   replayed or refused by its first end, within the quiet phase's own bound from the faults' end
//!   (`quiet::bound_ms`). Told it never ran, or nothing at all, is no ready actor's answer, since what the faults did
//!   is over and grants once heard are no failure of its start's; told unknown is allowed only where S-COMMIT-02 puts
//!   it, "its holder lost the actor": its node's life ended, or a later start of its counter began, before that end.
//!
//! When the restarted node could first have heard its app's grants is read from what an observer sees: the first
//! connection any life of it opened to another node after the restart, the only way out for what it asks, or the
//! control actor's start or a run of it on that node itself, whichever came first. That is the earliest it could have,
//! not when it did: a decision between that moment and its own answer is not caught here.
//!
//! A request waited at a start when, while the node could not have heard, a look at the restarted node's status
//! (S-CLUSTER-07's report, every `LOOK_EVERY_MS` of the cut) found its counter's start in its hook there while it was
//! out and had not run; it waited across that moment when it was still out, unrun and its counter's start in its hook
//! at the last look before it. A drop is a request that ended while it waited, with nothing decided and never having
//! run, while another request was waiting and went on waiting. Every try is judged, whatever it reached.
//!
//! Not judged here: a fresh life of another node, which no cut holds. It names no SPEC promise until a plant
//! registered for it shows it can fail (run/unit-notes/new-dst-design.md).
use std::cell::RefCell;
use std::collections::BTreeMap;

use super::apps::{self, Place};
use super::quiet;
use super::storm::Run;
use crate::Ending;
use crate::client::To;
use temper_ir::kinds::principal::CallerKind;
use temper_kernel::commit::MoveReply;
use temper_kernel::outcome::{CallEnded, WriteOutcome};
use temper_kernel::start::Holding;
use temper_sim::{ASK_HEARD_WITHIN_MS, Event, Failure, Request, Schedule, Step};

/// The guarded counter's one record type.
const COUNTER: &str = "Counter";
/// How many guarded counters a try starts.
const COUNTERS: usize = 4;
/// How long the cut lasts at least, each as likely: a schedule draw. It is kept short: while a start waits on the
/// restarted node, the simulator counts that node in its own recovery, which the seed's faults go for the more
/// (`FaultKind::weight_in_recovery`), so a long wait mostly ends in its death.
const CUTS_MS: [u64; 2] = [2_000, 5_000];
/// How much longer than that the cut may last, at most, for a request to be seen waiting at a start and one seen
/// dropped while another waited. The whole cut stays well under a hook's limit (temperd's `hook_limit_ms`, 30 s, which
/// the simulator doesn't vary), so that a start still waiting as the faults stop has its time left once its node can
/// hear its app's grants.
const CUT_MORE_MS: u64 = 15_000;
/// How long into the cut the node of a caller whose request is out dies, each as likely: a schedule draw, long enough
/// for the first requests to reach the restarted node and its starts.
const BEFORE_A_DEATH_MS: [u64; 2] = [1_000, 3_000];
/// How many requests a try sends each counter at most, `OUT_EACH` out at a time: each one that ends is followed by
/// another caller's.
const SENDS_EACH: usize = 24;
/// How many requests to each counter a try keeps out at once, from as many callers.
const OUT_EACH: usize = 2;
/// How many tries a run makes before it says nothing was tested.
const TRIES: usize = 20;
/// How often, on the run's clock, a try looks at what the restarted node's status reports of its counters while the
/// cut lasts.
const LOOK_EVERY_MS: u64 = 500;
/// How many callers' whole waits (`ASK_HEARD_WITHIN_MS`) the run's clock passes after the cut, at most, before the
/// requests still out count as nothing heard: each caller hears an end within its wait on its own node's clock, which a
/// skew can put behind the run's.
const WAITS_AFTER: u64 = 2;

/// A request a try sent: which, to which counter, through which door, and the transition it went at.
#[derive(Clone, Debug)]
struct Sent {
    request: Request,
    counter: String,
    door: u64,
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

/// How one request waited at its counter's start on the restarted node while the node could not have heard its app's
/// grants: from the first look that saw that start in its hook while it was out, until it ran, ended or that moment
/// came, whichever was first; across that moment, or dropped before it.
#[derive(Clone, Copy, Debug)]
struct Waited {
    /// Its place among the requests sent.
    one: usize,
    from: usize,
    until: usize,
    across: bool,
    dropped: bool,
}

/// How each request of a try that waited at a start did, and what else the try came to, in words, for a run that
/// says nothing was tested.
#[derive(Debug, Default)]
struct Reached {
    waited: Vec<Waited>,
    came_to: String,
}

impl Reached {
    /// A request waited at a start across the moment its node could first have heard its app's grants.
    fn across(&self) -> bool {
        self.waited.iter().any(|one| one.across)
    }

    /// A request was dropped while it waited at a start while another waited, and went on waiting.
    fn dropped_while_another_waited(&self) -> bool {
        self.waited.iter().enumerate().any(|(at, dropped)| {
            dropped.dropped
                && self.waited.iter().enumerate().any(|(other, one)| {
                    other != at && one.from <= dropped.until && one.until > dropped.until
                })
        })
    }

    fn said(&self) -> String {
        let across = self.waited.iter().filter(|one| one.across).count();
        let dropped = self.waited.iter().filter(|one| one.dropped).count();
        format!(
            "{} waited at a start, {across} of them across the moment it could hear, {dropped} dropped while \
             waiting; {}",
            self.waited.len(),
            self.came_to
        )
    }
}

fn failed(run: &Run, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}

/// An app id the seed draws, past the simulator's own run scope's.
fn an_id(draw: &mut Schedule) -> u128 {
    u128::try_from(draw.choose(usize::MAX)).unwrap_or(0).saturating_add(2)
}

/// The nodes up now.
fn nodes(run: &Run) -> Vec<u64> {
    run.sim.world().nodes().iter().map(temper_sim::NodeView::id).collect()
}

/// The node that holds this actor now, as its status reports it at the epoch the bucket's owner record names, or else
/// the one that record names.
fn holder(run: &Run, actor: &str) -> Option<u64> {
    let serving = nodes(run)
        .into_iter()
        .find(|node| run.observed(|seen| seen.holding(*node)).iter().any(|held| held == actor));
    serving.or_else(|| run.sim.world().owner(actor).and_then(|(node, _)| node))
}

/// What a schedule heard (`Judge::listened`): each event, with the transition it came at and the run's clock then.
type Listened = (usize, u64, Event);

/// What the restarted node's status reported of a try's counters at each look while the cut lasted: by the transition
/// of the look, each counter whose start was in its hook there (`Holding::InItsHook`).
type Looks = Vec<(usize, Vec<String>)>;

/// The counters among these whose start this node's status reports in its hook now.
fn in_their_hook(run: &Run, node: u64, counters: &[String]) -> Vec<String> {
    let world = run.sim.world();
    let views = world.nodes();
    let Some(view) = views.iter().find(|view| view.id() == node) else {
        return vec![];
    };
    let reports = view.actor_reports().into_iter();
    let hooked =
        reports.filter(|report| matches!(report.holding, Holding::InItsHook) && counters.contains(&report.actor));
    hooked.map(|report| report.actor).collect()
}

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

/// How each request ended, by its place among those sent: the first end its caller heard, and the transition it came
/// at. Each request's body is its own, under a key of its own.
fn ends(listened: &[Listened], sent: &[Sent]) -> BTreeMap<usize, (usize, Event)> {
    let mut ended = BTreeMap::new();
    for (at, _, event) in listened {
        let (Event::Answered { actor, body, .. } | Event::NotAnswered { actor, body, .. }) = event else {
            continue;
        };
        let Some(one) = sent
            .iter()
            .position(|sent| sent.request.actor == *actor && sent.request.body == *body)
        else {
            continue;
        };
        ended.entry(one).or_insert_with(|| (*at, event.clone()));
    }
    ended
}

/// Each run of this request's handler up to this transition, by its transition and node.
fn runs_of(listened: &[Listened], sent: &Sent, by: usize) -> Vec<(usize, u64)> {
    let runs = listened.iter().filter_map(|(at, _, event)| match event {
        Event::Started { node, actor, body, .. }
            if *actor == sent.request.actor && *body == sent.request.body && *at <= by =>
        {
            Some((*at, *node))
        }
        _ => None,
    });
    runs.collect()
}

/// The control actor's start, or a run of it, on the restarted node itself, from this transition on: the transition.
fn control_on(listened: &[Listened], (node, control): (u64, &str), from: usize) -> Option<usize> {
    let on = listened.iter().find(|(at, _, event)| match event {
        Event::Started { node: on, actor, .. } | Event::RestoreBegan { node: on, actor, .. } => {
            *at >= from && actor == control && *on == node
        }
        _ => false,
    });
    on.map(|(at, _, _)| *at)
}

/// How the requests sent waited at a start, if they did, while the restarted node could not have heard its app's
/// grants, which it could from `until` on.
fn reached(sent: &[Sent], (listened, looks): (&[Listened], &Looks), until: usize) -> Reached {
    let ended = ends(listened, sent);
    let mut reached = Reached::default();
    for (one, request) in sent.iter().enumerate() {
        let end = ended.get(&one);
        let ended_at = end.map_or(usize::MAX, |(at, _)| *at);
        let first_run = runs_of(listened, request, ended_at).first().map_or(usize::MAX, |(at, _)| *at);
        let waited_until = ended_at.min(first_run).min(until);
        let hooked = |(at, hooked): &&(usize, Vec<String>)| {
            *at >= request.at && *at < waited_until && hooked.contains(&request.counter)
        };
        let Some((from, _)) = looks.iter().find(hooked) else {
            continue;
        };
        let last_look = looks.iter().rev().find(|(at, _)| *at <= until);
        let in_its_hook_then = last_look.is_some_and(|(_, counters)| counters.contains(&request.counter));
        let decided = matches!(end.and_then(|(_, event)| told(event)), Some(Told::Decided(_)));
        reached.waited.push(Waited {
            one,
            from: *from,
            until: waited_until,
            across: waited_until == until && ended_at >= until && in_its_hook_then,
            dropped: ended_at < until && first_run >= ended_at && !decided,
        });
    }
    reached
}

/// One try at the race on fresh counters: what it reached if it was placed, and whether the run's quiet phase ran in
/// it, which ends the run; and `Err` if something broke. `had_a_drop` says whether an earlier try had a request dropped
/// while another waited: its cut ends once a request waits at a start, and one was dropped while another waited, in
/// this try or before.
fn a_try(
    run: &mut Run,
    seed: u64,
    (place, at): (Place, usize),
    had_a_drop: bool,
) -> Result<Result<(Reached, bool), String>, Failure> {
    let control = place.control();
    let mut draw = Schedule::stream(seed, &format!("grants wait {at}"));
    // Counters started through doors that don't hold the app's control actor, from one the seed draws on, a counter a
    // door: the node that holds the most of them of those that don't is the one restarted.
    let holds_control = holder(run, &control);
    let through: Vec<u64> = nodes(run).into_iter().filter(|node| Some(*node) != holds_control).collect();
    if through.is_empty() {
        return Ok(Err(format!("no node was up but the control actor's, {holds_control:?}")));
    }
    let first = draw.choose(through.len());
    let principal = apps::caller(place.tenant, CallerKind::Person);
    let mut started = vec![];
    for one in 0..COUNTERS {
        let door = through[(first + one) % through.len()];
        let record = format!("g{at}-{one}");
        let input = vec![("from_count".to_owned(), apps::int(0))];
        let key = format!("{record}-start");
        let start = apps::a_move(place, (COUNTER, &record), ("start", input), principal.clone(), &key)
            .map_err(|why| failed(run, seed, why))?;
        let asked = run.ask(To::Prefer(door), &start)?;
        // The quiet phase asks each actor a caller wrote to to decide a write, this one among them.
        run.wrote(&start.actor, (place, COUNTER, &record));
        if matches!(asked.ended.as_ref().and_then(Event::write_outcome), Some(WriteOutcome::Committed { .. })) {
            started.push((record, start.actor));
        }
    }
    let (holds_control, up) = (holder(run, &control), nodes(run));
    let mut on: BTreeMap<u64, Vec<(String, String)>> = BTreeMap::new();
    for counter in started {
        let held = holder(run, &counter.1).filter(|node| Some(*node) != holds_control && up.contains(node));
        if let Some(node) = held {
            on.entry(node).or_default().push(counter);
        }
    }
    let Some((restarted, counters)) = on.into_iter().max_by_key(|(_, counters)| counters.len()) else {
        return Ok(Err(format!(
            "no counter started through nodes {through:?} was held by a node up but the control actor's, \
             {holds_control:?}"
        )));
    };
    if nodes(run).iter().all(|node| *node == restarted) {
        return Ok(Err(format!("no node but node {restarted} was up to be a door")));
    }
    // From the restart on, everything is heard, and no life of the restarted node opens a connection to another node.
    run.judge.listened = Some(vec![]);
    let from = run.sim.world().transition();
    run.sim.cut_connections_from(Some(restarted));
    run.apply(Step::Crash(restarted))?;
    // The seed's schedule may bring it back first, as a supervisor does.
    if !nodes(run).contains(&restarted) {
        run.apply(Step::Boot(restarted))?;
    }
    let least_ms = CUTS_MS[draw.choose(CUTS_MS.len())];
    let death_ms = BEFORE_A_DEATH_MS[draw.choose(BEFORE_A_DEATH_MS.len())];
    let names: Vec<String> = counters.iter().map(|(_, actor)| actor.clone()).collect();
    let (mut sent, mut looks): (Vec<Sent>, Looks) = (vec![], vec![]);
    let (mut passed, mut died) = (0, false);
    loop {
        // Each counter with fewer than `OUT_EACH` requests out, and sends left, gets new ones, each from another
        // caller, through the next door up but the restarted node.
        let ended = ends(run.judge.listened.as_deref().unwrap_or_default(), &sent);
        for (record, actor) in &counters {
            let of_it: Vec<usize> = (0..sent.len()).filter(|one| sent[*one].counter == *actor).collect();
            let out = of_it.iter().filter(|one| !ended.contains_key(one)).count();
            for more in 0..OUT_EACH.saturating_sub(out).min(SENDS_EACH.saturating_sub(of_it.len())) {
                let doors: Vec<u64> = nodes(run).into_iter().filter(|node| *node != restarted).collect();
                let Some(door) = doors.get((sent.len() + at) % doors.len().max(1)).copied() else {
                    continue;
                };
                let input = vec![("amount".to_owned(), apps::int(1))];
                let key = format!("{record}-bump-{}", of_it.len() + more);
                let request = apps::a_move(place, (COUNTER, record), ("bump", input), principal.clone(), &key)
                    .map_err(|why| failed(run, seed, why))?;
                sent.push(Sent {
                    request: request.clone(),
                    counter: actor.clone(),
                    door,
                    at: run.sim.world().transition(),
                });
                run.send_now(door, &request)?;
            }
        }
        // Past its least time, the cut ends once a request is seen waiting at a start now, and one dropped while
        // another waited, in this try or before; or once the control actor has started on the restarted node itself,
        // so it could hear.
        let now = run.sim.world().transition();
        let listened = run.judge.listened.as_deref().unwrap_or_default();
        let heard_itself = control_on(listened, (restarted, &control), from).is_some();
        let so_far = reached(&sent, (listened, &looks), now);
        let seen = so_far.across() && (had_a_drop || so_far.dropped_while_another_waited());
        if passed >= least_ms && (seen || heard_itself || passed >= least_ms + CUT_MORE_MS) {
            break;
        }
        pass(run, LOOK_EVERY_MS)?;
        passed += LOOK_EVERY_MS;
        let now = run.sim.world().transition();
        looks.push((now, in_their_hook(run, restarted, &names)));
        // Once, the node of a caller whose request is out dies: a door that doesn't hold the control actor.
        if !died && passed >= death_ms {
            died = true;
            let ended = ends(run.judge.listened.as_deref().unwrap_or_default(), &sent);
            let holds_control = holder(run, &control);
            let up = nodes(run);
            let out = (0..sent.len()).filter(|one| !ended.contains_key(one)).map(|one| sent[one].door);
            let dying: Vec<u64> = out
                .filter(|door| Some(*door) != holds_control && up.contains(door))
                .collect();
            if let Some(dies) = dying.get(draw.choose(dying.len().max(1))).copied() {
                run.apply(Step::Crash(dies))?;
            }
        }
    }
    run.sim.cut_connections_from(None);
    let released = run.sim.world().transition();
    // The run's quiet phase comes in this try if a request waits at a start for its app's grants as the cut ends, still
    // out, and one was dropped while another waited, in this try or before: the requests still waiting then are held to
    // it.
    let waiting = {
        let listened = run.judge.listened.as_deref().unwrap_or_default();
        let until = control_on(listened, (restarted, &control), from).map_or(released, |at| at.min(released));
        let so_far = reached(&sent, (listened, &looks), until);
        let ended = ends(listened, &sent);
        let waiting: Vec<usize> = so_far
            .waited
            .iter()
            .filter(|one| one.across && !ended.contains_key(&one.one))
            .map(|one| one.one)
            .collect();
        let last = !waiting.is_empty() && (had_a_drop || so_far.dropped_while_another_waited());
        last.then_some(waiting)
    };
    // What the quiet phase found broken of its own is told after this schedule's own judging of what it heard.
    let mut settled = Ok(());
    let quieted = match waiting {
        Some(waiting) => {
            let (from_ms, bound) = (run.sim.world().elapsed_ms(), quiet::bound_ms(run));
            settled = quiet::settle(run);
            Some((waiting, from_ms, bound))
        }
        None => {
            // The cut is lifted: the seed's schedule runs as ever until every request has ended, or its callers'
            // waits are over.
            let mut waited = 0;
            while waited < WAITS_AFTER * ASK_HEARD_WITHIN_MS {
                if ends(run.judge.listened.as_deref().unwrap_or_default(), &sent).len() == sent.len() {
                    break;
                }
                pass(run, LOOK_EVERY_MS)?;
                waited += LOOK_EVERY_MS;
            }
            None
        }
    };
    let listened = run.judge.listened.take().unwrap_or_default();
    let steps = steps_taken(run);
    let judged = judged(run, seed, (restarted, &control, from), (&sent, released), (&listened, &steps, &looks))?;
    if let Some((waiting, from_ms, bound)) = &quieted {
        let held = (restarted, released, waiting.as_slice());
        decided_once_quiet(run, seed, (&sent, &listened, &steps), held, (*from_ms, *bound))?;
    }
    settled?;
    Ok(Ok((judged, quieted.is_some())))
}

/// S-CLUSTER-03's "requests that arrive before then wait for the ready actor's answer": once the faults have stopped
/// and its node can hear its app's grants, each request that waited at a start for them as the cut ended, and was
/// still out when its node could first hear them (its first connection out after the cut), is answered decided
/// (applied, replayed or refused) by its first end, within the quiet phase's own bound from the faults' end
/// (`quiet::bound_ms`). Told it never ran, or nothing at all, is no ready actor's answer: what the faults did is over,
/// and grants once heard are no failure of its start's. Told unknown is that answer's place only where S-COMMIT-02
/// puts it, a reply the runtime blocked because "its holder lost the actor": its node's life ended, or a later start of
/// its counter began, before that end (a fault's work landing as the faults stopped).
fn decided_once_quiet(
    run: &Run,
    seed: u64,
    (sent, listened, steps): (&[Sent], &[Listened], &[(usize, Step)]),
    (restarted, released, waiting): (u64, usize, &[usize]),
    (from_ms, bound): (u64, u64),
) -> Result<(), Failure> {
    let ended = ends(listened, sent);
    // The first moment, once the cut was lifted, that the restarted node could hear its app's grants: its first
    // connection out. A request that ended before then ended before the grants could be heard, as the faults left it.
    let can_hear = steps
        .iter()
        .find(|(at, step)| *at > released && matches!(step, Step::NetOpen(opener, _) if *opener == restarted))
        .map_or(usize::MAX, |(at, _)| *at);
    let held_to_it: Vec<usize> = waiting
        .iter()
        .copied()
        .filter(|one| ended.get(one).is_none_or(|(at, _)| *at > can_hear))
        .collect();
    if held_to_it.is_empty() {
        return Err(failed(
            run,
            seed,
            format!(
                "the quiet phase came, and none of the requests {waiting:?} that waited at a start as the cut ended \
                 was still out when node {restarted} could first hear its app's grants (at {can_hear}): its liveness \
                 clause tested nothing"
            ),
        ));
    }
    for one in &held_to_it {
        let Some(request) = sent.get(*one) else {
            continue;
        };
        let end = ended.get(one);
        let ended_at = end.map_or(usize::MAX, |(at, _)| *at);
        let at_ms = end.and_then(|(at, _)| listened.iter().find(|(heard, _, _)| heard == at)).map(|(_, ms, _)| *ms);
        let told = end.and_then(|(_, event)| told(event));
        let in_time = at_ms.is_some_and(|ms| ms <= from_ms.saturating_add(bound));
        // The epoch its counter's start on the restarted node held as the cut ended, and whether that holder lost the
        // counter before this request's end.
        let restore = |(_, _, event): &&Listened| match event {
            Event::RestoreBegan { node, actor, epoch } if *node == restarted && *actor == request.counter => {
                Some(*epoch)
            }
            _ => None,
        };
        let held = listened.iter().filter(|(at, _, _)| *at <= released).filter_map(|heard| restore(&heard)).last();
        let between = |at: usize| at > request.at && at <= ended_at;
        let lost = listened.iter().any(|(at, _, event)| {
            between(*at)
                && match event {
                    Event::Stopped { node, .. } | Event::NodeLost { node, .. } => *node == restarted,
                    Event::RestoreBegan { actor, epoch, .. } => {
                        *actor == request.counter && held.is_some_and(|held| *epoch > held)
                    }
                    _ => false,
                }
        }) || steps.iter().any(|(at, step)| {
            let ends_its_life = |node: &u64| *node == restarted;
            between(*at)
                && match step {
                    Step::Crash(node) | Step::PowerLoss(node, _) | Step::LoseNode(node) => ends_its_life(node),
                    _ => false,
                }
        });
        let answered = match &told {
            Some(Told::Decided(_)) => in_time,
            Some(Told::Unknown(_)) => lost,
            Some(Told::Unavailable(_) | Told::HandlerFailed(_)) | None => false,
        };
        if !answered {
            return Err(failed(
                run,
                seed,
                format!(
                    "request {one} to {}, sent through node {} at transition {}, waited at a start for its app's \
                     grants as its node's cut ended, and once the faults stopped (at {from_ms} ms) it was told \
                     {told:?} at {at_ms:?} ms, not decided within the quiet phase's {bound} ms: S-CLUSTER-03, \
                     \"requests that arrive before then wait for the ready actor's answer\"",
                    request.counter, request.door, request.at
                ),
            ));
        }
    }
    Ok(())
}

/// The try judged, by what an observer saw of it: what it reached, or what broke.
fn judged(
    run: &Run,
    seed: u64,
    (restarted, control, from): (u64, &str, usize),
    (sent, released): (&[Sent], usize),
    (listened, steps, looks): (&[Listened], &[(usize, Step)], &Looks),
) -> Result<Reached, Failure> {
    // The first moment the restarted node could have heard its app's grants.
    let opened = steps
        .iter()
        .find(|(at, step)| *at > from && matches!(step, Step::NetOpen(opener, _) if *opener == restarted))
        .map(|(at, _)| *at);
    let on_itself = control_on(listened, (restarted, control), from);
    let could_hear = opened.unwrap_or(usize::MAX).min(on_itself.unwrap_or(usize::MAX));
    let ended = ends(listened, sent);
    for (one, request) in sent.iter().enumerate() {
        let end = ended.get(&one);
        let ended_at = end.map_or(usize::MAX, |(at, _)| *at);
        let runs = runs_of(listened, request, ended_at);
        match end.and_then(|(_, event)| told(event)) {
            Some(Told::Decided(how)) if runs.iter().all(|(at, node)| *node == restarted && *at < could_hear) => {
                return Err(failed(
                    run,
                    seed,
                    format!(
                        "request {one} to {}, sent through node {} at transition {}, was answered {how} at {ended_at}, \
                         and every run of it was on node {restarted} before that node could have heard its app's \
                         grants (at {could_hear} at the earliest): runs {runs:?}",
                        request.counter, request.door, request.at
                    ),
                ));
            }
            Some(Told::HandlerFailed(how)) => {
                // Each node that could have failed it for its store: its door, each that ran it, the restarted node,
                // and each that began a start of its counter while it was out.
                let mut by: Vec<u64> = runs.iter().map(|(_, node)| *node).collect();
                by.extend([request.door, restarted]);
                by.extend(listened.iter().filter_map(|(at, _, event)| match event {
                    Event::RestoreBegan { node, actor, .. }
                        if *actor == request.counter && *at >= request.at && *at <= ended_at =>
                    {
                        Some(*node)
                    }
                    _ => None,
                }));
                if !by.iter().any(|node| store_hurt(steps, *node, (request.at, ended_at))) {
                    return Err(failed(
                        run,
                        seed,
                        format!(
                            "request {one} to {}, sent through node {} at transition {}, was told at {ended_at} that \
                             its handler failed ({how}), a store failure, and no fault the seed drew hurt the store of \
                             node {by:?} while it was out: runs {runs:?}",
                            request.counter, request.door, request.at
                        ),
                    ));
                }
            }
            Some(Told::Decided(_) | Told::Unknown(_) | Told::Unavailable(_)) | None => {}
        }
    }
    let mut reached = reached(sent, (listened, looks), released.min(could_hear));
    let mut told_so: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, event) in ended.values() {
        let word = match told(event) {
            Some(Told::Decided(_)) => "decided",
            Some(Told::Unknown(_)) => "unknown",
            Some(Told::Unavailable(_)) => "unavailable",
            Some(Told::HandlerFailed(_)) => "failed",
            None => "other",
        };
        *told_so.entry(word).or_default() += 1;
    }
    let on_it = |event: &Event| match event {
        Event::RestoreBegan { node, .. } | Event::StartEnded { node, .. } | Event::Stopped { node, .. } => {
            *node == restarted
        }
        _ => false,
    };
    let count = |what: fn(&Event) -> bool| listened.iter().filter(|(_, _, event)| on_it(event) && what(event)).count();
    let restores = count(|event| matches!(event, Event::RestoreBegan { .. }));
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
        "node {restarted}: {} requests sent, ended {told_so:?}, {restores} starts begun there, its stops {stops:?}, \
         {hooked} of {} looks found a start in its hook, the cut lifted at {released}, could hear from {could_hear}",
        sent.len(),
        looks.len()
    );
    Ok(reached)
}

/// The run: the storm's cluster with the guarded counter too, and the race placed on fresh counters until it is
/// reached or `TRIES` have missed.
pub fn a_start_waits_for_its_apps_grants(seed: u64) -> Ending {
    let mut draw = Schedule::stream(seed, "the guarded app's place");
    let place = Place {
        tenant: an_id(&mut draw),
        app: an_id(&mut draw),
    };
    let guarded = match apps::guarded() {
        Ok(guarded) => guarded,
        Err(why) => return Ending::failed(String::new(), why),
    };
    let mut run = match Run::start_holding(seed, vec![(place, guarded)]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    // Once some try has had a request dropped while another waited, the next to have a request wait at a start for its
    // app's grants as the cut ends runs the quiet phase and ends the run. Each try is judged on its own all the same.
    let (mut missed, mut across, mut dropped) = (vec![], false, false);
    for at in 0..TRIES {
        match a_try(&mut run, seed, (place, at), dropped) {
            Ok(Ok((_, true))) => return run.ended(None),
            Ok(Ok((reached, false))) => {
                across |= reached.across();
                dropped |= reached.dropped_while_another_waited();
                missed.push(format!("try {at}: {}", reached.said()));
            }
            Ok(Err(why)) => missed.push(format!("try {at} not placed: {why}")),
            Err(failure) => return run.ended(Some(failure)),
        }
        // A lease passes before the next try, the seed's schedule running as ever, so a cluster the faults have left
        // with too few nodes up has the time a supervisor takes to bring them back.
        let lease_ms = run.sim.lease_ms();
        if let Err(failure) = pass(&mut run, lease_ms) {
            return run.ended(Some(failure));
        }
    }
    let message = format!(
        "in {TRIES} tries, {}: nothing tested ({})",
        match (across, dropped) {
            (false, false) => {
                "no request waited at a start for its app's grants across the moment its node could hear them, and \
                 none was dropped while another waited"
            }
            (false, true) => {
                "no request waited at a start for its app's grants across the moment its node could hear them"
            }
            (true, false) => "no request was dropped while it waited at a start while another waited",
            (true, true) => {
                "no try after a drop had a request still waiting at a start for its app's grants as its cut ended, \
                 so the quiet phase never came"
            }
        },
        missed.join("; ")
    );
    let failure = failed(&run, seed, message);
    run.ended(Some(failure))
}
