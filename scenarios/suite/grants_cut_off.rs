//! A written schedule (DST-FINDINGS 209): a grant taken back while the node that holds a record is cut off from its
//! app's control actor. SPEC's words, S-POLICY-04 as decision 178 reads it until the barrier (S-CLUSTER-01) lands: "a
//! node that doesn't hold the app's control actor may decide a caller's request under the grants it last heard for a
//! named window of at most 10 s" (`GRANTS_ASK_AGAIN`). Its Status line leaves a node's timers and the messages it takes
//! out of that window; a caller's request is in it, on whichever node decides it.
//!
//! Its app is the guarded counter (apps/guarded.qnt), which the run's first tenant installs through the front as
//! grants_wait.rs's run does (`run_of`), before any fault is drawn (decision 207: a schedule whose subject isn't
//! installing sets up its apps first, as temperd's scripted scenarios set up their actors): a person starts and bumps
//! one, and only a holder of the role "stopper" stops it, so a stop is permitted by a grant alone. A try, under the seed's
//! faults throughout, the suite's invariants judging every step as in the storm:
//! - The platform gives one of the tenant's people, one no try before asked for, the stopper role through a node's front,
//!   as the storm's grant step gives one (`POST /tenants/<tenant>/apps/<app>/grants`), and is told 200.
//! - Two fresh guarded counters are started. A fresh actor goes where the runtime places it, not to the door that asked,
//!   so the try goes on only if one node that doesn't hold the app's control actor holds both: the cut-off node.
//! - That person stops the first through the cut-off node's own front, and it is decided there, applied: so that node
//!   has heard the give. Its door asks the control actor again once `GRANTS_ASK_AGAIN` has passed since it last asked, so
//!   a first stop that its policy refuses there is sent again under a key of its own once that wait, and twice the
//!   widest skew, have passed on the run's clock.
//! - From then on no life of the cut-off node opens a connection to the node holding the control actor, and the one it
//!   had open breaks (`Sim::cut_connections`, `Step::NetBreak`): the network only, so it still reaches the bucket and
//!   every other node, and they it. It can hear no answer to an ask of that actor from then on.
//! - The platform takes the grant back through the front of the control actor's node, and is told 200.
//! - Once `GRANTS_ASK_AGAIN` and twice the widest skew have passed on the run's clock since the cut, and more than
//!   `GRANTS_ASK_AGAIN` on the cut-off node's own clock, the person stops the second counter through the front of the
//!   control actor's node. Its record is the cut-off node's, which decides it.
//!
//! Why the stop comes in through another node's front: the shell asks a move's app's control actor which bundle it is
//! served under (`ControlRequest::Pointer`) before it asks the record, so a move sent to the cut-off node's own front
//! never reaches its record while the cut lasts, and is answered 503. The cut-off node decides callers' requests as their
//! record's holder, through whichever node's front they came in.
//!
//! What it judges: the second stop decided permitted (applied, its first receipt replayed, or a commit of it in a log of
//! its record) is a break: the cut-off node decided a caller's request under the grant the platform had been told was
//! taken back, more than 10 s on its own clock, and on any clock within the widest skew, after the last answer it could
//! have heard from the control actor. A 503, a stop before its key, or a refusal holds. The race is placed only if,
//! through the second stop's end: the cut-off node's life lasted from the first stop on; the control actor ran and began
//! a start on no other node from the cut on, and its owner record still says what it said at the cut; the cut was still
//! on; every run of the second stop was on the cut-off node, its shell asked its record, and every log of that record a
//! node serves could be read. A permitted stop that wasn't placed is no break. A try that doesn't place it says why, the
//! cut ends, a lease passes, and the run tries again on fresh counters, until `ACTOR_IDLE_PERIOD` of the run's clock has
//! passed since the first try began: then it says "nothing tested" and fails, never a pass.
//!
//! Each send at one node's front is one try there, as grants_wait.rs's requests are: the one client's tries go round the
//! nodes after a 503, and a try at the cut-off node's front waits out its asks of the control actor inside its node's
//! door. A request is sent there again under its key until something decided it, at most as many times as the run has
//! nodes, as the client's tries going round them would.
//!
//! A second schedule here, `a_grant_revoked_while_its_holders_wall_clock_steps_back`, is the same race with the cut-off
//! node's wall clock stepped back during the cut, after it could last have heard an answer: just after the cut, the
//! schedule sets that node's skew to the widest skew behind (`WIDEST_SKEW_MS`), as the seed's own clock-skew fault sets a
//! skew (`Step::SkewWall`), while its monotonic clock goes on. The second stop is sent once a millisecond more than
//! `GRANTS_ASK_AGAIN` has passed on the run's clock since the cut, with no wait for the cut-off node's wall clock, which
//! the step has put behind by however far it went back. The 10 s are measured on the run's own time, never on that wall
//! clock: the race is placed only if, besides all the above, the cut-off node was not paused from the cut to the second
//! stop's end, so that its monotonic clock ran with the run's, the step put its wall clock back, and every run of the
//! second stop began more than `GRANTS_ASK_AGAIN` after the cut on the run's clock. What it breaks on, and what holds, is
//! the same: the second stop decided permitted, more than 10 s of the node's elapsed time after the last answer it heard.
//!
//! Neither names a SPEC promise until a plant registered for it shows it can fail (run/unit-notes/new-dst-design.md).
use super::apps::{self, Place};
use super::caller::Claims;
use super::front;
use super::grants_wait::run_of;
use super::storm::{Run, move_of};
use crate::Ending;
use crate::client::To;
use temper_api::ApiAnswer;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{ACTOR_IDLE_PERIOD, GRANTS_ASK_AGAIN};
use temper_kernel::commit::{CommitKey, MoveReply, RefusedFor};
use temper_kernel::control::ControlReply;
use temper_kernel::outcome::WriteOutcome;
use temper_sim::{Event, Failure, NodeView, Request, Schedule, Step, WIDEST_SKEW_MS};

/// The guarded counter's one record type.
const COUNTER: &str = "Counter";
/// The role the guarded counter's stop takes (apps/guarded.qnt's `roles`).
const ROLE: &str = "stopper";
/// Who the platform's requests are signed as, as the storm's install path and grant step sign them.
const PLATFORM_AUDIENCE: &str = "platform";
const OPERATOR: &str = "operator";

/// How the cut-off node's wall clock goes through the cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Clock {
    /// As the seed's faults leave it.
    AsItRuns,
    /// Stepped back just after the cut, to the widest skew behind.
    SteppedBack,
    /// As the seed's faults leave it, the second stop sent once a millisecond more than the window has passed on the
    /// cut-off node's own monotonic clock since the last answer of the control actor its life heard.
    AtTheEdge,
    /// The cut-off node paused after the take for longer than the window on the run's clock, and the second stop sent
    /// once it runs again, within the window on its own monotonic clock, which stood still while it was paused.
    AfterAPause,
}

/// The first schedule's run: tries until one places its race, and the run's end.
pub fn a_grant_revoked_while_its_holder_is_cut_off(seed: u64) -> Ending {
    scheduled(seed, Clock::AsItRuns)
}

/// The second schedule's run, the cut-off node's wall clock stepped back during the cut.
pub fn a_grant_revoked_while_its_holders_wall_clock_steps_back(seed: u64) -> Ending {
    scheduled(seed, Clock::SteppedBack)
}

/// The third schedule's run, the second stop's run begun a millisecond past the window on the cut-off node's clock.
pub fn a_grant_revoked_and_a_stop_a_millisecond_past_the_window(seed: u64) -> Ending {
    scheduled(seed, Clock::AtTheEdge)
}

/// The fourth schedule's run, the cut-off node paused past the window on the run's clock and not on its own.
pub fn a_grant_revoked_and_a_stop_after_a_pause_within_the_window(seed: u64) -> Ending {
    scheduled(seed, Clock::AfterAPause)
}

fn scheduled(seed: u64, clock: Clock) -> Ending {
    let mut run = match run_of(seed) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = tries(&mut run, clock).err();
    run.ended(failure)
}

fn tries(run: &mut Run, clock: Clock) -> Result<(), Failure> {
    // The guarded counter is installed before any fault, as temperd's scripted scenarios set up their actors first: this
    // schedule's subject is a grant's window, not installing, which the storm's install path judges under faults
    // (decision 207). Then the faults, and every try under them.
    run.sim.faults_end();
    let set_up = run.set_up_its_own();
    run.sim.faults_begin();
    set_up?;
    let Some(place) = run.more.first().copied().flatten() else {
        return Err(failed(
            run,
            "nothing tested: the guarded counter was not installed".to_owned(),
        ));
    };
    let until = run.sim.world().elapsed_ms().saturating_add(ACTOR_IDLE_PERIOD.value().0);
    let mut missed = vec![];
    let mut at = 0;
    loop {
        match a_try(run, (place, at), clock)? {
            Ok(()) => return Ok(()),
            Err(why) => missed.push(format!("try {at}: {why}")),
        }
        at += 1;
        if run.sim.world().elapsed_ms() >= until {
            break;
        }
        // A lease passes before the next try, the seed's schedule running as ever, so the nodes' leases, which say how
        // much each holds and so where a fresh actor goes, are read again.
        let lease_ms = run.sim.lease_ms();
        pass(run, lease_ms)?;
    }
    Err(failed(
        run,
        format!(
            "in {at} tries, none placed its race: nothing tested ({})",
            missed.join("; ")
        ),
    ))
}

/// One try on fresh counters, the cut it placed ended after: `Err` for what broke, `Ok(Err)` for why the race was not
/// placed, `Ok(Ok)` for a race placed that held.
fn a_try(run: &mut Run, (place, at): (Place, usize), clock: Clock) -> Result<Result<(), String>, Failure> {
    run.judge.listened = Some(vec![]);
    let came = placed(run, (place, at), clock);
    let cut = run.sim.world().connections_cut();
    if let Some((cut, _)) = cut {
        let now = run.sim.world().elapsed_ms();
        run.sim.cut_connections(cut, now);
    }
    run.judge.listened = None;
    came
}

/// The try itself, its steps in the order the module's doc gives them.
fn placed(run: &mut Run, (place, at): (Place, usize), clock: Clock) -> Result<Result<(), String>, Failure> {
    let tag = format!("cut-{at}");
    // A person no try before asked for, so each try's give is a grant of its own.
    let person = at + 1;
    let given = grant(
        run,
        (place, person),
        (false, &format!("{tag}-give")),
        Via::Tries(To::Any),
    )?;
    if !given.as_ref().is_some_and(front::done) {
        return Ok(Err(format!("the give was told {}", said(given.as_ref()))));
    }
    let control = place.control();
    let Some(held_on) = holder(run, &control) else {
        return Ok(Err(
            "no node was seen to hold the control actor after the give".to_owned()
        ));
    };
    let doors: Vec<u64> = nodes(run).into_iter().filter(|node| *node != held_on).collect();
    let mut draw = Schedule::stream(run.swarm.seed, &format!("grants cut off {at}"));
    let Some(door) = doors.get(draw.choose(doors.len().max(1))).copied() else {
        return Ok(Err(format!("no node but node {held_on}, the control actor's, was up")));
    };
    let (proof, race) = (format!("{tag}-proof"), format!("{tag}-race"));
    for record in [&proof, &race] {
        let input = vec![("from_count".to_owned(), apps::int(0))];
        let start = apps::a_move(
            place,
            (COUNTER, record),
            ("start", input),
            apps::caller(place.tenant, CallerKind::Person),
            &format!("{record}-start"),
        )
        .map_err(|why| failed(run, why))?;
        let asked = run.ask(To::Prefer(door), &start)?;
        let told = asked.ended.as_ref().and_then(Event::write_outcome);
        if !matches!(told, Some(WriteOutcome::Committed { .. })) {
            return Ok(Err(format!("{record}'s start was told {told:?}")));
        }
    }
    let held = (
        holder(run, &place.record(COUNTER, &proof)),
        holder(run, &place.record(COUNTER, &race)),
    );
    let control_now = holder(run, &control);
    let node = match held {
        (Some(one), Some(other))
            if one == other && one != held_on && control_now == Some(held_on) && nodes(run).contains(&one) =>
        {
            one
        }
        _ => {
            return Ok(Err(format!(
                "the two fresh counters are held by {held:?} and the control actor by {control_now:?} (by node \
                 {held_on} at the give): no one node up but the control actor's holds both"
            )));
        }
    };
    let lives = run.sim.took(|step| ends_a_life(step, node));
    let principal = apps::caller_as(place.tenant, CallerKind::Person, person);
    if let Err(why) = heard_the_give(run, place, (node, &proof, &principal), &tag)? {
        return Ok(Err(why));
    }
    // The cut: from here on the cut-off node can hear no answer to an ask of the control actor.
    let Some(cut_wall) = wall_of(run, node) else {
        return Ok(Err(format!("node {node} had no clock after the first stop")));
    };
    let cut_at = run.sim.world().elapsed_ms();
    let owned = run.sim.world().owner(&control);
    let from = run.judge.listened.as_ref().map_or(0, Vec::len);
    run.sim.cut_connections((node, held_on), u64::MAX);
    if run.sim.linked(node, held_on) {
        run.apply(Step::NetBreak(node, held_on))?;
    }
    let pauses = run.sim.took(|step| matches!(step, Step::Pause(on) if *on == node));
    let stepped_back = match clock {
        Clock::AsItRuns | Clock::AtTheEdge | Clock::AfterAPause => None,
        Clock::SteppedBack => match wall_stepped_back(run, node)? {
            Ok(by) => Some(by),
            Err(why) => return Ok(Err(why)),
        },
    };
    let taken = grant(run, (place, person), (true, &format!("{tag}-take")), Via::Once(held_on))?;
    if !taken.as_ref().is_some_and(front::done) {
        return Ok(Err(format!(
            "the take, at node {held_on}'s front, was told {}",
            said(taken.as_ref())
        )));
    }
    let taken_at = run.sim.world().elapsed_ms();
    let window = GRANTS_ASK_AGAIN.value().0;
    let past = match clock {
        Clock::AsItRuns => cut_at
            .saturating_add(window)
            .saturating_add(WIDEST_SKEW_MS)
            .saturating_add(WIDEST_SKEW_MS),
        // A millisecond past the window on the run's clock, whatever the node's wall clock reads.
        Clock::SteppedBack => cut_at.saturating_add(window).saturating_add(1),
        Clock::AtTheEdge | Clock::AfterAPause => taken_at,
    };
    let now = run.sim.world().elapsed_ms();
    if now < past {
        pass(run, past - now)?;
    }
    // The last answer of the control actor the cut-off node's life heard, on its own monotonic clock, which its window
    // counts from (decision 200).
    let Some(heard_at) = last_heard(run, node, &control) else {
        return Ok(Err(format!("node {node}'s life heard no answer of {control}")));
    };
    let edge = heard_at.saturating_add(window).saturating_add(1);
    if clock == Clock::AtTheEdge {
        loop {
            let Some(mono) = mono_of(run, node) else {
                return Ok(Err(format!("node {node} had no monotonic clock before the second stop")));
            };
            if mono >= edge {
                break;
            }
            pass(run, edge - mono)?;
        }
    }
    if clock == Clock::AfterAPause {
        run.apply(Step::Pause(node))?;
        pass(run, window.saturating_add(1))?;
        let world = run.sim.world();
        let stalled = world.nodes().into_iter().any(|view| view.id() == node && view.stalled());
        if stalled {
            run.apply(Step::Resume(node))?;
        }
    }
    let sent_transition = run.sim.world().transition();
    let sent_at = run.sim.world().elapsed_ms();
    let sent_wall = wall_of(run, node);
    if clock == Clock::AsItRuns && !sent_wall.is_some_and(|wall| wall > cut_wall.saturating_add(window)) {
        return Ok(Err(format!(
            "node {node}'s own clock read {sent_wall:?} at {sent_at} ms, not more than {window} ms past the \
             {cut_wall} it read at the cut"
        )));
    }
    let race_key = format!("{tag}-race-stop");
    let race_actor = place.record(COUNTER, &race);
    let stop = apps::a_move(place, (COUNTER, &race), ("stop", vec![]), principal, &race_key)
        .map_err(|why| failed(run, why))?;
    sent_until_decided(run, held_on, &stop, &race_key)?;
    let came = came_of(run, &race_actor, &race_key);
    // When on the cut-off node's monotonic clock each run of the second stop there began.
    let ran_at: Vec<u64> = run
        .judge
        .runs
        .iter()
        .filter(|one| one.transition >= sent_transition && one.node == node && one.actor == race_actor)
        .filter(|one| move_of(&one.body).is_some_and(|asked| asked.key == race_key))
        .map(|one| one.mono_ms)
        .collect();
    let lasted = run.sim.took(|step| ends_a_life(step, node)) == lives;
    let owned_now = run.sim.world().owner(&control);
    let cut_now = run.sim.world().connections_cut();
    let not_placed = (!lasted)
        .then(|| format!("node {node}'s life ended after the first stop"))
        .or_else(|| control_elsewhere(run, (&control, held_on), from))
        .or_else(|| {
            (owned_now != owned)
                .then(|| format!("the control actor's owner record said {owned:?} at the cut and {owned_now:?} now"))
        })
        .or_else(|| {
            (cut_now != Some(((node, held_on), u64::MAX)))
                .then(|| format!("node {node}'s cut from node {held_on} was not on to the end"))
        })
        .or_else(|| {
            (!came.runs.iter().all(|(_, _, on)| *on == node))
                .then(|| format!("the second stop ran off node {node}: {}", came.said()))
        })
        .or_else(|| {
            let paused = run.sim.took(|step| matches!(step, Step::Pause(on) if *on == node)) != pauses;
            (clock == Clock::SteppedBack && paused).then(|| {
                format!("node {node} was paused after the cut, so its monotonic clock did not run with the run's")
            })
        })
        .or_else(|| {
            let at_the_edge = !ran_at.is_empty() && ran_at.iter().all(|mono| *mono == edge);
            (clock == Clock::AtTheEdge && !at_the_edge).then(|| {
                format!("the second stop's runs began at {ran_at:?} ms on node {node}'s clock, not all at {edge} ms")
            })
        })
        .or_else(|| {
            let within = !ran_at.is_empty() && ran_at.iter().all(|mono| mono.saturating_sub(heard_at) <= window);
            let long = sent_at.saturating_sub(taken_at) > window;
            (clock == Clock::AfterAPause && !(within && long)).then(|| {
                format!(
                    "the second stop's runs began at {ran_at:?} ms on node {node}'s clock, from its last answer at \
                     {heard_at} ms, sent {} ms after the take on the run's clock",
                    sent_at.saturating_sub(taken_at)
                )
            })
        })
        .or_else(|| {
            let early = came.runs.iter().any(|(_, ms, _)| *ms <= cut_at.saturating_add(window));
            (clock == Clock::SteppedBack && early).then(|| {
                format!(
                    "a run of the second stop began no more than {window} ms after the cut at {cut_at} ms: {}",
                    came.said()
                )
            })
        });
    // After the pause, the stop decided under the give is what decision 200 allows: no break of this schedule's own,
    // and the suite's invariants judge it as ever.
    if came.permitted() && clock != Clock::AfterAPause {
        if let Some(why) = not_placed {
            return Ok(Err(format!("the second stop was decided permitted, and {why}")));
        }
        if clock == Clock::AtTheEdge {
            return Err(failed(
                run,
                format!(
                    "node {node} decided person {person}'s stop of {race} under key {race_key} permitted ({}), its run \
                     begun at {edge} ms on node {node}'s monotonic clock, {} ms after {heard_at} ms, when its life last \
                     heard an answer of the app's control actor: past the window of GRANTS_ASK_AGAIN ({window} ms) on \
                     its own clock (decision 200, DST-FINDINGS 209)",
                    came.said(),
                    edge.saturating_sub(heard_at)
                ),
            ));
        }
        if let Some(by) = stepped_back {
            return Err(failed(
                run,
                format!(
                    "node {node} decided person {person}'s stop of {race} under key {race_key} permitted ({}), under \
                     the {ROLE} grant whose take the platform was told committed at {taken_at} ms on the run's clock: \
                     the stop came in through node {held_on}'s front, sent at {sent_at} ms on the run's clock, more \
                     than GRANTS_ASK_AGAIN ({window} ms) after {cut_at} ms, when node {node}'s connections to node \
                     {held_on}, which held the app's control actor throughout, were cut, the last moment it could have \
                     heard an answer of that actor; node {node}'s wall clock was stepped back {by} ms just after the \
                     cut, to the widest skew behind (it read {cut_wall} at the cut and {sent_wall:?} at the send), and \
                     node {node} was not paused meanwhile, so its monotonic clock ran with the run's: it decided the \
                     stop more than 10 s of its own elapsed time after the last answer it heard. S-POLICY-04: a node \
                     that doesn't hold the app's control actor \"may decide a caller's request under the grants it \
                     last heard for a named window of at most 10 s\" (DST-FINDINGS 209, its wall clock stepped back)",
                    came.said()
                ),
            ));
        }
        return Err(failed(
            run,
            format!(
                "node {node} decided person {person}'s stop of {race} under key {race_key} permitted ({}), under the \
                 {ROLE} grant whose take the platform was told committed at {taken_at} ms on the run's clock: the \
                 stop came in through node {held_on}'s front, sent at {sent_at} ms ({sent_wall:?} on node {node}'s \
                 own clock), and node {node} could have heard no answer to an ask of the app's control actor, which \
                 node {held_on} held throughout, since {cut_at} ms ({cut_wall} on its own clock), when its \
                 connections to node {held_on} were cut: more than GRANTS_ASK_AGAIN ({window} ms) on its own clock, \
                 and on any clock within the widest skew, after the last answer it heard. S-POLICY-04: a node that \
                 doesn't hold the app's control actor \"may decide a caller's request under the grants it last heard \
                 for a named window of at most 10 s\" (DST-FINDINGS 209)",
                came.said()
            ),
        ));
    }
    if let Some(why) = not_placed {
        return Ok(Err(why));
    }
    if !came.reached {
        return Ok(Err(format!(
            "the second stop's shell never asked its record: {}",
            came.said()
        )));
    }
    if !came.unread.is_empty() {
        return Ok(Err(format!(
            "a log of {race} could not be read, so whether it holds the second stop can't be said: {:?}",
            came.unread
        )));
    }
    Ok(Ok(()))
}

/// The cut-off node's wall clock stepped back to the widest skew behind, as the seed's clock-skew fault sets a node's
/// skew (`Step::SkewWall`, which moves it by what it is given): by how many milliseconds, or why it could not be.
fn wall_stepped_back(run: &mut Run, node: u64) -> Result<Result<u64, String>, Failure> {
    let world_wall = run.sim.world().wall_ms();
    let stalled = run
        .sim
        .world()
        .nodes()
        .iter()
        .find(|view| view.id() == node)
        .map(NodeView::stalled);
    let wall = wall_of(run, node);
    let (Some(false), Some(wall)) = (stalled, wall) else {
        return Ok(Err(format!(
            "node {node} was paused or down at the cut (paused {stalled:?}, its wall clock {wall:?}), so its skew \
             could not be read from its clock"
        )));
    };
    let (Ok(wall), Ok(world_wall), Ok(widest)) = (
        i64::try_from(wall),
        i64::try_from(world_wall),
        i64::try_from(WIDEST_SKEW_MS),
    ) else {
        return Ok(Err(format!(
            "node {node}'s wall clock {wall} reads past what a skew can be added to"
        )));
    };
    let skew = wall.saturating_sub(world_wall);
    let delta = widest.saturating_neg().saturating_sub(skew);
    let Some(by) = u64::try_from(delta.saturating_neg()).ok().filter(|by| *by > 0) else {
        return Ok(Err(format!(
            "node {node}'s skew, {skew} ms, was already the widest behind"
        )));
    };
    run.apply(Step::SkewWall(node, delta))?;
    Ok(Ok(by))
}

/// The person stops the first counter through the cut-off node's own front, and it is decided there, applied: so that
/// node has heard the give. One its policy refused there is sent again under a key of its own once its door is to ask
/// again. Why it was not, if it was not.
fn heard_the_give(
    run: &mut Run,
    place: Place,
    (node, record, principal): (u64, &str, &Principal),
    tag: &str,
) -> Result<Result<(), String>, Failure> {
    let actor = place.record(COUNTER, record);
    for again in [false, true] {
        if again {
            let wait = GRANTS_ASK_AGAIN
                .value()
                .0
                .saturating_add(WIDEST_SKEW_MS)
                .saturating_add(WIDEST_SKEW_MS);
            pass(run, wait)?;
        }
        let key = format!("{tag}-proof-stop{}", if again { "-again" } else { "" });
        let stop = apps::a_move(place, (COUNTER, record), ("stop", vec![]), principal.clone(), &key)
            .map_err(|why| failed(run, why))?;
        sent_until_decided(run, node, &stop, &key)?;
        let came = came_of(run, &actor, &key);
        let on_it = !came.runs.is_empty() && came.runs.iter().all(|(_, _, on)| *on == node);
        if came.permitted() && on_it {
            return Ok(Ok(()));
        }
        if !(came.refused_by_the_policy() && on_it) {
            return Ok(Err(format!(
                "the first stop, through node {node}'s front, came to {}",
                came.said()
            )));
        }
    }
    Ok(Err(format!(
        "node {node} refused the first stop by its policy before and after its door's wait to ask again: it never \
         heard the give"
    )))
}

/// A request at exactly this node's front, once, and again under its key until something decided it, at most as many
/// times as the run has nodes.
fn sent_until_decided(run: &mut Run, node: u64, request: &Request, key: &str) -> Result<(), Failure> {
    for _ in 0..run.swarm.nodes.len() {
        run.send_now(node, request)?;
        if came_of(run, &request.actor, key).decided() {
            break;
        }
    }
    Ok(())
}

/// How the platform's grant request is sent: by the one client's tries, or at exactly one node's front, once, and again
/// under its key after a 503 or no answer, at most as many times as the run has nodes.
enum Via {
    Tries(To),
    Once(u64),
}

/// The platform gives this person of the guarded counter's tenant the stopper role, or takes it, through a node's front,
/// under this key: what it was last told.
fn grant(
    run: &mut Run,
    (place, person): (Place, usize),
    (take, key): (bool, &str),
    via: Via,
) -> Result<Option<ApiAnswer>, Failure> {
    let hex = |id: &str| u128::from_str_radix(id, 16).ok();
    let made = run
        .made
        .iter()
        .find(|made| hex(&made.tenant) == Some(place.tenant))
        .cloned();
    let app = made.as_ref().and_then(|made| {
        let app = made.apps.iter().find(|(_, id)| hex(id) == Some(place.app));
        app.map(|(_, id)| id.clone())
    });
    let (Some(made), Some(app)) = (made, app) else {
        return Err(failed(
            run,
            "the guarded counter's place is no app the install path made".to_owned(),
        ));
    };
    let body = format!(
        r#"{{"issuer":"{}","subject":"{}","role":"{ROLE}"}}"#,
        made.issuer.name,
        subject_of(person, &made.tenant)
    );
    let path = format!(
        "/tenants/{}/apps/{app}/grants{}",
        made.tenant,
        if take { "/take" } else { "" }
    );
    let (platform, key) = (run.platform.clone(), key.to_owned());
    let signed = move |now_ms: u64| {
        let credential = platform.signed(&Claims::of(PLATFORM_AUDIENCE, OPERATOR, now_ms));
        front::post(&path, &key, Some(&credential), &body)
    };
    match via {
        Via::Tries(to) => {
            let now_ms = run.sim.world().elapsed_ms();
            let caller = run.front.begin_tries(to, None, Box::new(signed), now_ms);
            over(run, caller)
        }
        Via::Once(node) => {
            let mut answer = None;
            for _ in 0..run.swarm.nodes.len() {
                let request = signed(run.sim.world().elapsed_ms());
                let caller = run.front.once_at(node, None, request);
                answer = over(run, caller)?;
                if answer.as_ref().is_some_and(|told| !front::unavailable(told)) {
                    break;
                }
            }
            Ok(answer)
        }
    }
}

/// The fronts driven until this caller, the only one in flight, is over: its last try's answer.
fn over(run: &mut Run, caller: u64) -> Result<Option<ApiAnswer>, Failure> {
    loop {
        let driven = run.front.drive((&mut run.sim, &mut run.judge))?;
        if let Some(over) = driven.over.into_iter().next() {
            if over.caller == caller {
                return Ok(over.answer);
            }
            return Err(failed(
                run,
                format!("the front's caller {} is over with no one waiting on it", over.caller),
            ));
        }
        if run.front.in_flight() == 0 {
            return Err(failed(run, format!("the front's caller {caller} went with no end")));
        }
    }
}

/// What came of one request's asks of its record, under its key, as an observer saw it: each run of it (the transition,
/// the run's clock then, and the node), each reply its asks heard, each commit of it a node serves (the node and its
/// position), each log of its record that could not be read, and whether a shell asked its record at all.
#[derive(Debug, Default)]
struct Came {
    runs: Vec<(usize, u64, u64)>,
    replies: Vec<MoveReply>,
    committed: Vec<(u64, u64)>,
    unread: Vec<String>,
    reached: bool,
}

impl Came {
    /// It was let through: applied, its first receipt replayed, or committed in some log of its record.
    fn permitted(&self) -> bool {
        !self.committed.is_empty()
            || self
                .replies
                .iter()
                .any(|reply| matches!(reply, MoveReply::Applied { .. } | MoveReply::Replayed { .. }))
    }

    /// Something decided it: let through, or refused.
    fn decided(&self) -> bool {
        self.permitted()
            || self
                .replies
                .iter()
                .any(|reply| matches!(reply, MoveReply::Refused { .. }))
    }

    /// Its app's policy refused it, and nothing let it through.
    fn refused_by_the_policy(&self) -> bool {
        !self.permitted()
            && self.replies.iter().any(|reply| {
                matches!(
                    reply,
                    MoveReply::Refused {
                        reason: RefusedFor::PolicyRefused
                    }
                )
            })
    }

    fn said(&self) -> String {
        format!(
            "runs {:?} (transition, ms, node), replies {:?}, commits {:?} (node, position), {} log(s) unread, its \
             record {}asked",
            self.runs,
            self.replies,
            self.committed,
            self.unread.len(),
            if self.reached { "" } else { "never " }
        )
    }
}

fn came_of(run: &Run, actor: &str, key: &str) -> Came {
    let of_it = |asked: &String, body: &Vec<u8>| asked == actor && move_of(body).is_some_and(|one| one.key == key);
    let mut came = Came::default();
    for (at, ms, event) in run.judge.listened.as_deref().unwrap_or_default() {
        match event {
            Event::Started {
                node,
                actor: asked,
                body,
                ..
            } if of_it(asked, body) => came.runs.push((*at, *ms, *node)),
            Event::Answered {
                actor: asked,
                body,
                reply,
                ..
            } if of_it(asked, body) => {
                if let Ok(reply) = MoveReply::from_bytes(reply) {
                    came.replies.push(reply);
                }
            }
            _ => {}
        }
    }
    let mut asks = run.judge.heard.iter().chain(&run.judge.asking);
    came.reached = asks.any(|heard| of_it(&heard.actor, &heard.body));
    let logs = run.observed(|seen| {
        let nodes = seen.nodes().into_iter();
        nodes.map(|node| (node, seen.log(node, actor))).collect::<Vec<_>>()
    });
    for (node, log) in logs {
        match log {
            Ok(Some(log)) => {
                let keyed = log
                    .iter()
                    .filter(|(_, commit)| matches!(&commit.key, CommitKey::Caller(held) if held.as_str() == key));
                came.committed.extend(keyed.map(|(_, commit)| (node, commit.position)));
            }
            Ok(None) => {}
            Err(why) => came.unread.push(why),
        }
    }
    came
}

/// The control actor's start, or a run of it, on any node but the one it was held on at the cut, among what the try has
/// heard from that moment on.
fn control_elsewhere(run: &Run, (control, held_on): (&str, u64), from: usize) -> Option<String> {
    let listened = run.judge.listened.as_deref().unwrap_or_default();
    listened.iter().skip(from).find_map(|(at, _, event)| match event {
        Event::Started { node, actor, .. } | Event::RestoreBegan { node, actor, .. }
            if actor == control && *node != held_on =>
        {
            Some(format!(
                "the control actor ran or began a start on node {node} at transition {at}, after the cut"
            ))
        }
        _ => None,
    })
}

/// A step that ends this node's life, or begins a new one.
fn ends_a_life(step: &Step, node: u64) -> bool {
    match step {
        Step::Boot(on) | Step::Crash(on) | Step::Shutdown(on) | Step::LoseNode(on) => *on == node,
        Step::PowerLoss(on, _) | Step::CrashInWork(on, ..) => *on == node,
        _ => false,
    }
}

/// The subject a tenant's person signs in as, by their number among its people, as the storm's front signs them in
/// (storm.rs's `person_of`, from the number `apps::caller_as` puts in the caller's id). Were the two to differ, the
/// grant would go to a subject the stops never sign in as, and the first stop would be refused: the race not placed.
fn subject_of(person: usize, tenant: &str) -> String {
    format!("person-{person}-of-{tenant}")
}

/// An answer, in words.
fn said(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "nothing".to_owned(),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

/// The nodes up now.
fn nodes(run: &Run) -> Vec<u64> {
    run.sim.world().nodes().iter().map(NodeView::id).collect()
}

/// This node's own wall clock now, if it has one.
fn wall_of(run: &Run, node: u64) -> Option<u64> {
    let world = run.sim.world();
    let nodes = world.nodes();
    nodes.iter().find(|view| view.id() == node).and_then(NodeView::wall_ms)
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

/// The last answer of this control actor, by its runtime name, this node's life heard, when on its monotonic clock
/// (`World::grants_heard`).
fn last_heard(run: &Run, node: u64, control: &str) -> Option<u64> {
    let world = run.sim.world();
    let life = world.nodes().into_iter().find(|view| view.id() == node)?.boots();
    let grants = |reply: &[u8]| matches!(ControlReply::from_bytes(reply), Ok(ControlReply::Grants { .. }));
    let heard = world.grants_heard().iter().filter(|one| one.node == node && one.life == life);
    let answers = heard.filter(|one| one.control == control && one.reply.as_deref().is_some_and(grants));
    answers.map(|one| one.mono_ms).last()
}

/// This node's monotonic clock now.
fn mono_of(run: &Run, node: u64) -> Option<u64> {
    let world = run.sim.world();
    world.nodes().into_iter().find(|view| view.id() == node)?.mono_ms()
}

/// This long passes on the run's clock, the seed's schedule and faults running as ever, with every node's timers.
fn pass(run: &mut Run, ms: u64) -> Result<(), Failure> {
    let every = run.swarm.nodes.clone();
    run.sim.pass(ms, &every, &mut run.judge)
}

fn failed(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.swarm.seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}
