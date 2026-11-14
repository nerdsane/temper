//! Written schedules, only for races known to be dangerous, each placed where the storm would reach it rarely: the
//! run's faults stay on through each, and the suite's invariants judge every step of it as they judge the storm's
//! (`storm::Run` takes every step through its `Judge`). What each adds is the one thing its race can break, said at its
//! end, as temperd's own written schedules do (vendor/temperd/crates/dst/src/scenarios/mod.rs). Each is on the counter
//! fixture, and places its race on the node that holds a counter once it is started, holding back that node's upload of
//! the counter (its puts under the counter's bucket prefix, as `Sim::pending_store_ops` lists them) while everything
//! else moves. The seed's faults may take that node before the race is in place, so a schedule places it on a fresh
//! counter up to `TRIES` times, and says "nothing tested" only if it never got there. A caller's keyed write, under any
//! key, held twice by any node that serves the counter fails at once, before the race or after it: every serving
//! node's log is read for that at each step a try passes and at each miss, as `Observed::log` reads one (a read the
//! storm's own disk fault failed is no log). So does a race reached that broke; a race reached whose outcome can't then
//! be read says "nothing tested" at once, and is not placed again.
//!
//! - A takeover with an upload in flight. The holder decides a keyed bump onto its own disk, as much of its upload as
//!   the seed draws reaches the bucket, and the holder pauses or crashes, past its lease. The client asks the bump again
//!   under its key, and the counter is taken over: the holder its owner record names, at a later epoch, holds the bump
//!   at most once, where any receipt the client heard says, and not at all if it heard the bump refused or failed
//!   (S-COMMIT-03, S-COMMIT-02). Whether the rest of the upload lands is the seed's.
//! - A stale permit after a commit moves the log on. The old holder decides one bump for the next position, its upload
//!   is lost on the way, and it pauses. The new holder commits another bump at that same position, which is the race,
//!   and the old one runs again. The first bump, asked again under its key, is no repeat of the second: each is held at
//!   most once, where any receipt for it says, and not at all if it was told refused or failed; the second at the
//!   position the first was decided for.
//!
//! - Two writes to one record from two nodes at once. Two bumps of a started counter, under keys of their own, go in
//!   together at the front of the node that holds it and of another, so that both shells' asks of the counter are in
//!   flight at once, which is the race; with none of them ever in flight together it was not placed. The holder the
//!   owner record names holds each at most once, where any receipt for it says, and not at all if it was told refused
//!   or failed, and two receipts never name one position.
//!
//! - A wait settled before its timer. On the waits fixture (scenarios/suite/apps/waits.qnt), not the counter: a person
//!   opens a wait, which the step arms its status's timer for (S-WORK-01), and settles it, a move out of Waiting that
//!   cancels that arming, before the arming is due; then the seed's own steps, its faults on, run the clock past the
//!   old arming's due time by a lease and the widest skew. That a settle came before the due time, its commit
//!   cancelling the arming the open made, is the race; with either told anything but committed, or the settle late, it
//!   was not placed. The one thing it can break: a fire of the cancelled arming (S-WORK-02: a fire applies only while
//!   its arming is live), which `fires_only_live_armings` judges at every step and this says again of each log of the
//!   wait at its end. The storm's own draw reached this on no seed (the plant run at 1f6337fec: of 46 seeds to the
//!   run's end, 28 waits opened and none was settled before its timer), and the seed's report line (`note: ...
//!   judged:`) counts the settle as a move out of the timed status before its timer.
//!
//! - A fire on the rows a new holder inherited. On the waits again: a person opens a wait, which arms its lapse, and
//!   pokes it `POKES` times, each poke a commit that changes the record the lapse writes; the holder, as the owner
//!   record names it, if it is up and running, pauses or crashes, as the seed draws, while the lapse is not yet due on
//!   any clock, and the clock moves past its lease; another poke, asked at another node, is the next holder's first
//!   move, on the rows it inherited; then the seed's own steps run the clock past the lapse's due time by a lease and
//!   the widest skew. The open, the pokes, the next holder's poke and the fire come to more rows than a fold that reads
//!   only the first two stops at, each changing the wait. The race is placed when the open and every poke are told
//!   committed, the holder stops before the lapse is due, and a later epoch's holder, another node, takes the wait
//!   over; its step is a fire of the open's arming in a log of the wait past its last poke before the stop. What it can
//!   break is the suite's invariants' to say at each step: `every_move_checked_at_its_position` holds each poke and the
//!   fire to the step on the rows before it, and each row to its place, so a fire decided on an older state than the
//!   position it fills, or a fold that reads too few rows, breaks there (S-LOG-01;
//!   checks/49-log-checked-at-its-position is to run this once it places its race). A try whose takeover wasn't placed
//!   says so, "the takeover wasn't placed", and the next try goes on a fresh wait, its stopped holder resumed or booted
//!   again first; with none of `MOVED_TRIES` placed, the run fails with the last try's words. Once the takeover is
//!   placed, the fire is the race's own step, so a fire that doesn't come, or a clock not past its due time, is said as
//!   that, "nothing tested", and fails the run at once, as a race reached whose end can't be read does: it is no race
//!   unplaced to try again, and S-WORK-03 bounds no time, so neither is it said broken. It never passes on a race not
//!   placed or a fire that didn't come.
//!
//! - A commit after its new holder's clock steps back. On the counter again: a counter is started; every node runs its
//!   wall clock as far ahead of the run's as a skew can; the holder pauses or crashes, as the seed draws, and the clock
//!   moves past its lease; a bump asked at another node is the first move of the counter's new holder, whichever node
//!   the owner record names at a later epoch (the old one again, in a new life, as well); that node's wall clock steps
//!   back as far behind the run's as a skew can; and another bump is asked there.
//!   The race is placed when the second bump commits on the new holder at the time of the commit before it: its clock
//!   read before its actor's last commit time, and the commit took the later of the two (S-COMMIT-01's "the later of
//!   its log holder's wall clock and its actor's last commit time ... since the seam's `now` can go back across a
//!   takeover or a clock step"). Its clock steps back after the takeover's first commit, not before the takeover: a
//!   node that claims the counter from another node does so only once that node's lease has run out on the claimant's
//!   own wall clock (`peer_read`), which is past every commit the old holder made in it, so a clock behind at the claim
//!   only puts the claim off. A restart on its own node, or a claim after a handoff, takes the actor at once: the first
//!   keeps its machine's clock, which the try's advance has run past the old life's commits, and the second isn't drawn
//!   here, so a takeover's first commit behind the commit before it is not reached. What it can break is
//!   `commit_time_moves_only_forward`'s to say at each step, of that commit after the one before it; the try says
//!   which commit it placed (`note: ... clock back: ...`). A bump told anything but committed, no later epoch's holder,
//!   or a second commit later than the first is a race not placed, said with "nothing tested", and the next try goes on
//!   a fresh counter, the stopped holder resumed or booted again first; with none of `MOVED_TRIES` placed, the run fails
//!   with the last try's words. A keyed write held twice it leaves to the suite's `a_repeat_gets_its_first_receipt`,
//!   which holds at every step that no key is in two commits of one log.
//! - A life of a node begun where its last life began. On the counter's app again, whose data key the storm's own setup
//!   made before any fault, as a schedule whose subject is not installing sets up (decision 207), the faults on after it:
//!   a node runs its wall clock as far ahead of the run's as a skew can, crashes, and stays down past any lease it held,
//!   while the platform writes one of the app's vault keys at another node, so the holders that write asks are up; it
//!   boots, and its program begins at a wall ms; the platform writes another of the app's keys at exactly that node's
//!   front, one try at a time, which its shell seals on its own vault before it answers; its clock then steps back to
//!   that ms, as a clock an operator or a time server puts back does, and it crashes and boots at once, so its next life
//!   begins at the same ms on its clock; and the platform writes a third key there the same way. The race is placed when
//!   both lives began at one ms and each of their writes was answered done at that node in that life, said at its end
//!   (`note: ... life: ...`). The two values are under one data key, and `a_nonce_seals_under_a_key_once` says at each
//!   step whether their nonces were one (DST-FINDINGS 233): a node's draws keyed on its boot's wall ms draw them alike.
//!   A life whose ms differs, a node that leaves its life on the way, or a write not answered done is a race not placed,
//!   said with "nothing tested", and the next try goes on; with none of `MOVED_TRIES` placed, the run fails with the
//!   last try's words.
//!
//! It names no SPEC promise until a plant registered for it shows it can fail (run/unit-notes/new-dst-design.md); what
//! each of the counter's holds is S-COMMIT-03's, but the clock-back schedule's, which is S-COMMIT-01's, and what the
//! wait's holds is S-WORK-02's.
use super::apps::{self, Place};
use super::caller::Claims;
use super::front;
use super::invariant::{Sees, ServedLog};
use super::storm::Run;
use crate::Ending;
use crate::client::{Asked, To};
use temper_api::kernel_routes::VAULT_EXPECTED_HEADER;
use temper_ir::kinds::principal::CallerKind;
use temper_ir::values::{Name, Time, Value};
use temper_kernel::commit::{CommitKey, CommitRecord};
use temper_kernel::outcome::WriteOutcome;
use temper_kernel::served::ServedMachine;
use temper_sim::{DRIVE_STEPS, Failure, IoId, Request, Schedule, Sim, Step, StoreKind, WIDEST_SKEW_MS};
use temper_step::Planned;

/// How many of the holder's upload requests reach the bucket before it stops, each as likely: a schedule draw.
const UPLOAD_LANDED: [usize; 4] = [0, 1, 2, 3];
/// How far past the latest a lease can last on any running node's clock the run's clock is moved, so that it has run out
/// there (a paused node's own clock stands still), as temperd's own takeover schedule moves its clock `LEASE_MS + 1`
/// (vendor/temperd/crates/dst/src/scenarios/mod.rs).
const PAST_IT_MS: u64 = 1;
/// How the takeover schedule's holder stops, each as likely: a schedule draw.
const STOPS: [Stop; 2] = [Stop::Pause, Stop::Crash];

/// How a holder stops at the race.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    Pause,
    Crash,
}
/// How many fresh counters a schedule places its race on before it says nothing was tested.
const TRIES: usize = 3;

/// How one try at a race ended, if not in its being judged and holding.
enum Missed {
    /// The seed's faults kept the race from being placed: nothing was tested on this counter, which is placed again.
    Placing(Failure),
    /// The race was reached, and what it left can't be read now, or a step of its own didn't come: nothing was tested,
    /// and it is not placed again, since what can't be read, or didn't come, may be what broke.
    Unjudged(Failure),
    /// The race was reached, or the run failed on the way, and this is what broke.
    Broke(Failure),
}

impl From<Failure> for Missed {
    fn from(failure: Failure) -> Self {
        Self::Broke(failure)
    }
}

type Tried = Result<(), Missed>;

/// The record type a schedule moves: the counter fixture's one record.
const COUNTER: &str = "Counter";

/// Where the counters a schedule moves are: the first counter app the storm's setup installed through the front.
fn place_of(run: &Run) -> Option<Place> {
    run.places.iter().find_map(|tenant| tenant.counter)
}

/// The runtime name of this counter's actor, as the door names it.
fn actor_of(run: &Run, counter: &str) -> String {
    place_of(run).map_or_else(|| counter.to_owned(), |place| place.record(COUNTER, counter))
}

/// A move of this counter by a person of its tenant, under this key.
fn move_of(
    run: &Run,
    seed: u64,
    counter: &str,
    (action, input): (&str, Vec<(String, temper_ir::values::Value)>),
    key: &str,
) -> Result<Request, Failure> {
    let Some(place) = place_of(run) else {
        return Err(failed(
            run,
            seed,
            "nothing tested: the storm's setup installed no counter through the front to place a race on".to_owned(),
        ));
    };
    let principal = apps::caller(place.tenant, CallerKind::Person);
    apps::a_move(place, (COUNTER, counter), (action, input), principal, key).map_err(|why| failed(run, seed, why))
}

/// What this node is writing to the bucket under the counter's name, still on its way: its upload, which a schedule
/// holds back. Its reads and listings go on, so its handlers run as they would.
fn upload_of(run: &Run, node: u64, counter: &str) -> Vec<IoId> {
    let prefix = Sim::<ServedMachine>::bucket_prefix(&actor_of(run, counter));
    let pending = run.sim.pending_store_ops().into_iter();
    let ours = pending.filter(|op| op.node == node && op.kind == StoreKind::Put && op.key.starts_with(&prefix));
    ours.map(|op| op.id).collect()
}

/// Everything moves along but this node's upload of the counter, which stays on its way, with the seed's faults drawn
/// as a drive draws them, and bounded as a drive is.
fn holding_the_upload(run: &mut Run, seed: u64, node: u64, counter: &str) -> Result<(), Failure> {
    for _ in 0..DRIVE_STEPS {
        let held = upload_of(run, node, counter);
        if !run.drive_one(|step| !matches!(step, Step::Apply(id) if held.contains(id)))? {
            return Ok(());
        }
    }
    let said = format!("a drive holding node {node}'s upload of {counter} was still going after {DRIVE_STEPS} steps");
    Err(failed(run, seed, said))
}

/// As much of this node's upload of the counter as the seed draws reaches the bucket, a request at a time.
fn some_of_the_upload(run: &mut Run, seed: u64, node: u64, counter: &str) -> Result<(), Failure> {
    let landed = UPLOAD_LANDED[Schedule::stream(seed, "upload landed").choose(UPLOAD_LANDED.len())];
    for _ in 0..landed {
        let Some(id) = upload_of(run, node, counter).first().copied() else {
            break;
        };
        run.apply(Step::Apply(id))?;
        holding_the_upload(run, seed, node, counter)?;
    }
    Ok(())
}

/// This node's upload of the counter never reaches the store, and its sender is told so: the network dropped it.
fn the_upload_lost(run: &mut Run, node: u64, counter: &str) -> Result<(), Failure> {
    for id in upload_of(run, node, counter) {
        run.apply(Step::Drop(id))?;
    }
    Ok(())
}

fn failed(run: &Run, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}

/// What kept the race from being placed on this counter, unless a node that serves it holds a caller's keyed write twice
/// already: that broke whatever the race did, and fails at once.
fn not_placed(run: &Run, seed: u64, counter: &str, message: String) -> Missed {
    if let Err(broke) = never_twice(run, seed, counter) {
        return broke;
    }
    Missed::Placing(failed(run, seed, format!("{message}: nothing tested")))
}

/// What the race reached left, which can't be read now.
fn unjudged(run: &Run, seed: u64, message: String) -> Missed {
    Missed::Unjudged(failed(run, seed, format!("{message}: nothing tested")))
}

/// No node that serves the counter holds any caller's keyed write more than once, whatever its key.
fn never_twice(run: &Run, seed: u64, counter: &str) -> Result<(), Missed> {
    for (node, log) in served(run, seed, counter)? {
        let mut at: std::collections::BTreeMap<&str, Vec<u64>> = std::collections::BTreeMap::new();
        for (_, commit) in &log {
            if let CommitKey::Caller(key) = &commit.key {
                at.entry(key.as_str()).or_default().push(commit.position);
            }
        }
        if let Some((key, held)) = at.iter().find(|(_, held)| held.len() > 1) {
            let said = format!("node {node}, one that serves {counter}, holds the write under {key} at {held:?}");
            return Err(Missed::Broke(failed(run, seed, said)));
        }
    }
    Ok(())
}

/// The nodes there are, as a caller can list them.
fn nodes(run: &Run) -> Vec<u64> {
    run.sim.world().nodes().iter().map(temper_sim::NodeView::id).collect()
}

/// Past any lease on any node's clock: one clock as far ahead as a skew can put it, another as far behind.
fn past_the_lease(run: &Run) -> u64 {
    run.sim.lease_ms() + WIDEST_SKEW_MS + WIDEST_SKEW_MS + PAST_IT_MS
}

/// What the client was told of a write, if it was told anything.
fn told(asked: &Asked) -> Option<WriteOutcome> {
    asked.ended.as_ref().and_then(|ended| ended.write_outcome())
}

/// The positions of the commits under this key in a log as a node serves it.
fn keyed_in(log: &ServedLog, key: &str) -> Vec<u64> {
    let keyed = log
        .iter()
        .filter(|(_, commit)| matches!(&commit.key, CommitKey::Caller(held) if held.as_str() == key));
    keyed.map(|(_, commit)| commit.position).collect()
}

/// Each node's log of the counter, of the nodes that serve one now.
fn served(run: &Run, seed: u64, counter: &str) -> Result<Vec<(u64, ServedLog)>, Failure> {
    let actor = actor_of(run, counter);
    let read = run.observed(|seen| {
        let mut logs = vec![];
        for node in seen.nodes() {
            if let Some(log) = seen.log(node, &actor)? {
                logs.push((node, log));
            }
        }
        Ok::<_, String>(logs)
    });
    read.map_err(|why| failed(run, seed, why))
}

/// The counter is started, and its start committed. Returns the two nodes a schedule plays: the one that holds the
/// counter now, as its served log says, and another, which takes it over.
fn started(run: &mut Run, seed: u64, counter: &str) -> Result<(u64, u64), Missed> {
    let input = vec![("from_count".to_owned(), apps::int(0))];
    let key = format!("{counter}-start");
    let start = move_of(run, seed, counter, ("start", input), &key)?;
    let said = told(&run.ask(To::Any, &start)?);
    if !matches!(said, Some(WriteOutcome::Committed { .. })) {
        return Err(not_placed(
            run,
            seed,
            counter,
            format!("{counter}'s start was told {said:?}"),
        ));
    }
    let holding = served(run, seed, counter)?;
    let holder = holding
        .iter()
        .find(|(_, log)| keyed_in(log, &key).len() == 1)
        .map(|(node, _)| *node);
    let other = holder.and_then(|holder| nodes(run).into_iter().find(|node| *node != holder));
    match (holder, other) {
        (Some(holder), Some(other)) => {
            never_twice(run, seed, counter)?;
            Ok((holder, other))
        }
        _ => Err(not_placed(
            run,
            seed,
            counter,
            format!("{counter} was started, and no node serves its start once with another node beside it"),
        )),
    }
}

/// A bump under this key.
fn bump(run: &Run, seed: u64, counter: &str, key: &str) -> Result<Request, Failure> {
    let input = vec![("amount".to_owned(), apps::int(1))];
    move_of(run, seed, counter, ("bump", input), key)
}

/// The holder is sent the write under `key` and decides it onto its own disk, its upload held back. Returns the
/// position it decided it for.
fn decided_on(run: &mut Run, seed: u64, node: u64, counter: &str, write: (&str, &Request)) -> Result<u64, Missed> {
    let (key, request) = write;
    run.send_now(node, request)?;
    // The write goes in at the node's front, whose answer comes when the shell's own bound runs out, so its upload may
    // have landed by then: with none of it still on its way there is no upload to hold, and no race was placed.
    if upload_of(run, node, counter).is_empty() {
        let said = format!("node {node}'s upload of the write under {key} had landed before it could be held");
        return Err(not_placed(run, seed, counter, said));
    }
    holding_the_upload(run, seed, node, counter)?;
    let logs = served(run, seed, counter)?;
    let log = logs.iter().find(|(serving, _)| *serving == node).map(|(_, log)| log);
    if let Some([position]) = log.map(|log| keyed_in(log, key)).as_deref() {
        never_twice(run, seed, counter)?;
        return Ok(*position);
    }
    let actions: Option<Vec<&str>> = log.map(|log| log.iter().map(|(_, commit)| commit.action.as_str()).collect());
    let said = format!(
        "node {node} was to hold the write under {key} on its own disk with its upload held, and its log of {counter} \
         holds {actions:?}"
    );
    Err(not_placed(run, seed, counter, said))
}

/// The epoch the bucket's owner record of the counter names now, as anyone who reads the bucket can see it.
fn epoch_of(run: &Run, counter: &str) -> Option<u64> {
    run.sim.world().owner(&actor_of(run, counter)).map(|(_, epoch)| epoch)
}

/// The counter was taken over since its owner record named this epoch: a later epoch's holder, as the record names it.
/// Where the race is still being placed, none is a race not placed, unless a keyed write is held twice; past it,
/// none is a race whose outcome can't be read.
fn taken_over(run: &Run, seed: u64, counter: &str, since: Option<u64>, past_it: bool) -> Result<u64, Missed> {
    let owner = run.sim.world().owner(&actor_of(run, counter));
    match owner {
        Some((Some(holder), epoch)) if since.is_some_and(|since| epoch > since) => Ok(holder),
        // Taken over, and given up or drained since: the race was placed, and there is no holder now to judge it by.
        Some((None, epoch)) if since.is_some_and(|since| epoch > since) => Err(unjudged(
            run,
            seed,
            format!("{counter}'s owner record says epoch {epoch} with no holder, past epoch {since:?} at the race"),
        )),
        _ => {
            let said = format!("{counter}'s owner record says {owner:?}, and it said epoch {since:?} at the race");
            Err(if past_it {
                unjudged(run, seed, said)
            } else {
                not_placed(run, seed, counter, said)
            })
        }
    }
}

/// The holder the owner record names holds the write under `key` at most once, where a receipt the client heard for it
/// says, and not at all if the client heard it refused or failed (S-COMMIT-02: nothing of it committed). Returns where
/// it holds it.
fn held_where_told(
    run: &Run,
    seed: u64,
    (holder, counter): (u64, &str),
    key: &str,
    told: Option<&WriteOutcome>,
) -> Result<Option<u64>, Missed> {
    let logs = served(run, seed, counter)?;
    let Some((_, log)) = logs.iter().find(|(node, _)| *node == holder) else {
        let said = format!("{counter}'s owner record names node {holder}, which serves no log of it");
        return Err(unjudged(run, seed, said));
    };
    let held = keyed_in(log, key);
    if held.len() > 1 {
        let said =
            format!("the holder, node {holder}, holds the write under {key} at {held:?} in its log of {counter}");
        return Err(Missed::Broke(failed(run, seed, said)));
    }
    if let Some(WriteOutcome::Committed { receipt }) = told
        && held != [receipt.position]
    {
        let said = format!(
            "the write under {key} was told committed at {}, and node {holder}'s log of {counter} holds it at {held:?}",
            receipt.position
        );
        return Err(Missed::Broke(failed(run, seed, said)));
    }
    if matches!(told, Some(WriteOutcome::Refused { .. } | WriteOutcome::Failed { .. })) && !held.is_empty() {
        let said = format!(
            "the write under {key} was told {told:?}, and node {holder}'s log of {counter} holds it at {held:?}"
        );
        return Err(Missed::Broke(failed(run, seed, said)));
    }
    Ok(held.first().copied())
}

fn takeover_with_an_upload_in_flight(run: &mut Run, seed: u64, counter: &str) -> Tried {
    let (old, new) = started(run, seed, counter)?;
    let key = format!("{counter}-bump");
    let bumped = bump(run, seed, counter, &key)?;
    let epoch = epoch_of(run, counter);
    decided_on(run, seed, old, counter, (&key, &bumped))?;
    some_of_the_upload(run, seed, old, counter)?;
    let stop = STOPS[Schedule::stream(seed, "how the holder stops").choose(STOPS.len())];
    run.apply(match stop {
        Stop::Pause => Step::Pause(old),
        Stop::Crash => Step::Crash(old),
    })?;
    run.apply(Step::Advance(past_the_lease(run)))?;
    let again = told(&run.ask(To::Prefer(new), &bumped)?);
    let holder = taken_over(run, seed, counter, epoch, false)?;
    held_where_told(run, seed, (holder, counter), &key, again.as_ref())?;
    never_twice(run, seed, counter)?;
    if stop == Stop::Pause {
        run.apply(Step::Resume(old))?;
    }
    Ok(())
}

fn stale_permit_after_a_commit_moves_the_log_on(run: &mut Run, seed: u64, counter: &str) -> Tried {
    let (old, new) = started(run, seed, counter)?;
    let (first_key, second_key) = (format!("{counter}-first"), format!("{counter}-second"));
    let first = bump(run, seed, counter, &first_key)?;
    let epoch = epoch_of(run, counter);
    let decided_for = decided_on(run, seed, old, counter, (&first_key, &first))?;
    // Paused at once, with no step of its own between, so that no try of the old holder's to send its upload again can
    // go out before it runs again (a paused node can't be told of a drop).
    the_upload_lost(run, old, counter)?;
    run.apply(Step::Pause(old))?;
    run.apply(Step::Advance(past_the_lease(run)))?;
    let second = bump(run, seed, counter, &second_key)?;
    let told_second = told(&run.ask(To::Prefer(new), &second)?);
    let holder = taken_over(run, seed, counter, epoch, false)?;
    let at = held_where_told(run, seed, (holder, counter), &second_key, told_second.as_ref())?;
    // The race: the new holder's commit fills the position the old one decided for.
    if at != Some(decided_for) {
        let said =
            format!("the second bump is held at {at:?}, not at {decided_for}, where the old holder decided the first");
        return Err(not_placed(run, seed, counter, said));
    }
    never_twice(run, seed, counter)?;
    run.apply(Step::Resume(old))?;
    let told_first = told(&run.ask(To::Prefer(new), &first)?);
    let holder = taken_over(run, seed, counter, epoch, true)?;
    held_where_told(run, seed, (holder, counter), &first_key, told_first.as_ref())?;
    held_where_told(run, seed, (holder, counter), &second_key, told_second.as_ref())?;
    never_twice(run, seed, counter)?;
    Ok(())
}

fn two_writes_to_one_record_at_once(run: &mut Run, seed: u64, counter: &str) -> Tried {
    let (holder, other) = started(run, seed, counter)?;
    let keys = [format!("{counter}-first"), format!("{counter}-second")];
    let bumps = [
        (holder, bump(run, seed, counter, &keys[0])?),
        (other, bump(run, seed, counter, &keys[1])?),
    ];
    let said = run.together(&bumps)?;
    // The race: an ask of the counter for each bump, both in flight at once.
    let actor = actor_of(run, counter);
    let its_asks = |key: &str| -> Vec<(usize, usize)> {
        let of_it = run
            .judge
            .heard
            .iter()
            .filter(|heard| heard.actor == actor && heard.the_move().is_some_and(|asked| asked.key == key));
        of_it
            .filter_map(|heard| Some((heard.sent_at, heard.ended_at?)))
            .collect()
    };
    let (first, second) = (its_asks(&keys[0]), its_asks(&keys[1]));
    let together = first.iter().any(|(sent, ended)| {
        second
            .iter()
            .any(|(other_sent, other_ended)| sent < other_ended && other_sent < ended)
    });
    if !together {
        let said = format!(
            "the two bumps' asks of {counter} were never in flight at once: the first's {first:?}, the second's \
             {second:?}, as sent and ended"
        );
        return Err(not_placed(run, seed, counter, said));
    }
    let Some((Some(holder), _)) = run.sim.world().owner(&actor) else {
        let said = format!("{counter}'s owner record names no holder after the two bumps");
        return Err(unjudged(run, seed, said));
    };
    let mut receipts = vec![];
    for (key, asked) in keys.iter().zip(&said) {
        let told = told(asked);
        held_where_told(run, seed, (holder, counter), key, told.as_ref())?;
        if let Some(WriteOutcome::Committed { receipt }) = told {
            receipts.push(receipt.position);
        }
    }
    if let [one, other] = receipts.as_slice()
        && one == other
    {
        let said = format!(
            "both bumps of {counter}, under {} and {}, were told committed at {one}",
            keys[0], keys[1]
        );
        return Err(Missed::Broke(failed(run, seed, said)));
    }
    never_twice(run, seed, counter)?;
    Ok(())
}

/// The waits fixture's record type, and the timer its step arms on Waiting (scenarios/suite/apps/waits.qnt).
const WAIT: &str = "Wait";
const LAPSING: &str = "lapsing";

/// Where the waits a schedule moves are: the first waits app the storm's setup installed through the front.
fn waits_place(run: &Run) -> Option<Place> {
    run.places.iter().find_map(|tenant| tenant.waits)
}

/// A move of this wait by a person of its tenant, under this key: each of the waits' moves takes no input.
fn wait_move(run: &Run, seed: u64, wait: &str, action: &str, key: &str) -> Result<Request, Failure> {
    let Some(place) = waits_place(run) else {
        return Err(failed(
            run,
            seed,
            "nothing tested: the storm's setup installed no waits through the front to place a race on".to_owned(),
        ));
    };
    let principal = apps::caller(place.tenant, CallerKind::Person);
    apps::a_move(place, (WAIT, wait), (action, vec![]), principal, key).map_err(|why| failed(run, seed, why))
}

/// Each node's log of this actor, of the nodes that serve one now.
fn logs_of(run: &Run, seed: u64, actor: &str) -> Result<Vec<(u64, ServedLog)>, Failure> {
    let read = run.observed(|seen| {
        let mut logs = vec![];
        for node in seen.nodes() {
            if let Some(log) = seen.log(node, actor)? {
                logs.push((node, log));
            }
        }
        Ok::<_, String>(logs)
    });
    read.map_err(|why| failed(run, seed, why))
}

/// A time as milliseconds, if it reads as a count of them.
fn ms_of(time: &Time) -> Option<u64> {
    time.0.small().and_then(|ms| u64::try_from(ms).ok())
}

/// The commit under this key, of the one log of the wait that holds it once at the position its receipt named.
fn committed_at<'a>(logs: &'a [(u64, ServedLog)], key: &str, position: u64) -> Option<&'a CommitRecord> {
    logs.iter().find_map(|(_, log)| {
        let keyed = keyed_in(log, key);
        (keyed == [position])
            .then(|| {
                log.iter()
                    .map(|(_, commit)| commit)
                    .find(|commit| commit.position == position)
            })
            .flatten()
    })
}

/// What a wait's move was told, if it was told it committed: the position its receipt names.
fn committed(said: Option<&WriteOutcome>) -> Option<u64> {
    match said {
        Some(WriteOutcome::Committed { receipt }) => Some(receipt.position),
        _ => None,
    }
}

/// Each wait a try of this run moved, by the try, as the schedule names it.
fn wait_named(at: usize) -> String {
    format!("w-settled-{at}")
}

/// Each wait the tries up to this one moved, asked once more (a poke, which a wait no longer waiting refuses) until a
/// node that holds it serves its log, up to `TRIES` asks of each, as a caller asks again: the schedule runs on under its
/// faults past its last ask, so a node that decided a wait's moves may be gone by its end, and a log no node shows
/// judges nothing (`grants_reach_in_time` holds each answered move to a look that reads it). Returns this try's wait's
/// logs as the nodes that serve one show them then.
fn shown_again(run: &mut Run, seed: u64, place: Place, at: usize) -> Result<Vec<(u64, ServedLog)>, Missed> {
    let mut logs = vec![];
    for one in 0..=at {
        let wait = wait_named(one);
        let actor = place.record(WAIT, &wait);
        let look = wait_move(run, seed, &wait, "poke", &format!("{wait}-look"))?;
        for _ in 0..TRIES {
            run.ask(To::Any, &look)?;
            let held = run.sim.world().owner(&actor).and_then(|(holder, _)| holder);
            logs = logs_of(run, seed, &actor)?;
            if held.is_some_and(|holder| logs.iter().any(|(node, _)| *node == holder)) {
                break;
            }
        }
    }
    Ok(logs)
}

fn settled_before_its_timer(run: &mut Run, seed: u64, at: usize) -> Tried {
    let wait = &wait_named(at);
    let Some(place) = waits_place(run) else {
        return Err(Missed::Placing(failed(
            run,
            seed,
            "the storm's setup installed no waits: nothing tested".to_owned(),
        )));
    };
    let actor = place.record(WAIT, wait);
    let lapsing = Name::parse(LAPSING).map_err(|why| failed(run, seed, format!("{LAPSING}: {why:?}")))?;
    let placing = |run: &Run, said: String| Missed::Placing(failed(run, seed, format!("{said}: nothing tested")));
    let (open_key, settle_key) = (format!("{wait}-open"), format!("{wait}-settle"));
    let open = wait_move(run, seed, wait, "open", &open_key)?;
    let opened = told(&run.ask(To::Any, &open)?);
    let Some(armed_at) = committed(opened.as_ref()) else {
        return Err(placing(run, format!("{wait}'s open was told {opened:?}")));
    };
    // The arming the open made, as the log that holds the open serves it: its due time.
    let logs = logs_of(run, seed, &actor)?;
    let due = committed_at(&logs, &open_key, armed_at).and_then(|commit| {
        commit.follow_ons.iter().find_map(|one| match one {
            Planned::ArmTimer {
                timer,
                at: Value::Time(at),
                ..
            } if *timer == lapsing => ms_of(at),
            _ => None,
        })
    });
    let Some(due) = due else {
        return Err(placing(
            run,
            format!("no log of {wait} holds its open at {armed_at} arming {LAPSING}"),
        ));
    };
    let settle = wait_move(run, seed, wait, "settle", &settle_key)?;
    let settled = told(&run.ask(To::Any, &settle)?);
    let Some(settled_at) = committed(settled.as_ref()) else {
        return Err(placing(run, format!("{wait}'s settle was told {settled:?}")));
    };
    // The race: the settle committed before the arming was due, and its commit cancels it.
    let logs = logs_of(run, seed, &actor)?;
    let Some(commit) = committed_at(&logs, &settle_key, settled_at) else {
        return Err(placing(
            run,
            format!("no log of {wait} holds its settle once at {settled_at}"),
        ));
    };
    let cancels = commit
        .follow_ons
        .iter()
        .any(|one| matches!(one, Planned::CancelTimer { timer } if *timer == lapsing));
    let when = ms_of(&commit.commit_time);
    if !cancels || when.is_none_or(|when| when >= due) {
        let said = format!(
            "{wait}'s settle at {settled_at}, at {when:?}, cancels {LAPSING}: {cancels}, and the open's arming is due at \
             {due}"
        );
        return Err(placing(run, said));
    }
    // The seed's own steps, its faults on, until the clock with no skew is past the old arming's due time by a lease and
    // the widest skew: by then a holder whose clock is that far behind has had a lease to deliver it.
    let past = due.saturating_add(WIDEST_SKEW_MS).saturating_add(run.sim.lease_ms());
    for _ in 0..DRIVE_STEPS {
        if run.sim.world().wall_ms() >= past {
            break;
        }
        run.steps(1)?;
    }
    if run.sim.world().wall_ms() < past {
        let said = format!("the run's clock was not past {past} after {DRIVE_STEPS} of the seed's steps");
        return Err(Missed::Unjudged(failed(run, seed, format!("{said}: nothing tested"))));
    }
    // What the race can break, said of each log of the wait as far as its settle: a fire of the arming the settle
    // cancelled. With none that far, what it holds can't be read.
    let logs = shown_again(run, seed, place, at)?;
    if !logs
        .iter()
        .any(|(_, log)| log.iter().any(|(_, commit)| commit.position >= settled_at))
    {
        let said = format!("no node serves {wait}'s log as far as its settle at {settled_at} at the end");
        return Err(Missed::Unjudged(failed(run, seed, format!("{said}: nothing tested"))));
    }
    for (node, log) in logs {
        let fired = log
            .iter()
            .map(|(_, commit)| commit)
            .find(|commit| commit.fired.as_ref() == Some(&lapsing) && commit.caused_by == Some(armed_at));
        if let Some(fire) = fired {
            let said = format!(
                "node {node}'s log of {wait} holds a fire of the arming of {LAPSING} its open made at {armed_at}, at \
                 {}, which its settle at {settled_at} had cancelled",
                fire.position
            );
            return Err(Missed::Broke(failed(run, seed, said)));
        }
    }
    Ok(())
}

/// How many pokes the inherited-fire schedule's wait takes before its holder stops: one, so the fire's record has moved
/// since the open, and the open, it, the next holder's poke and the fire are four rows, past the two a fold that reads
/// too few stops at, in as few asks as the seed's faults, which answer most asks unavailable, let through before the
/// lapse is due. A count, not a bound.
const POKES: usize = 1;

/// How many fresh waits the inherited-fire schedule places its race on before it fails, as many as
/// tools/first-run/outside.sh tries the race checks/44-serve-outside judges: a try needs three asks through the front
/// told committed, the first two before its lapse is due, and the seed's faults answer most asks unavailable. A count,
/// not a bound. The clock-back schedule takes as many fresh counters, each three asks told committed too.
const MOVED_TRIES: usize = 12;

/// The step of the inherited-fire schedule's race a try that didn't place it names.
const TAKEOVER: &str = "the takeover";

/// Each wait a try of the inherited-fire schedule moved, by the try.
fn wait_moved(at: usize) -> String {
    format!("w-moved-{at}")
}

/// The race of the inherited-fire schedule not placed at this step, said by name: the next try goes on a fresh wait.
fn not_placed_at(run: &Run, seed: u64, step: &str, said: String) -> Missed {
    Missed::Placing(failed(run, seed, format!("{step} wasn't placed: {said}")))
}

/// This wait's move under this key, asked first at the node `to` names, told committed: the position its receipt names.
/// Told anything else, the step it was for wasn't placed.
fn moved(
    run: &mut Run,
    seed: u64,
    wait: &str,
    (action, key): (&str, &str),
    (to, step): (To, &str),
) -> Result<u64, Missed> {
    let asked = wait_move(run, seed, wait, action, key)?;
    let said = told(&run.ask(to, &asked)?);
    committed(said.as_ref()).ok_or_else(|| {
        not_placed_at(
            run,
            seed,
            step,
            format!("{wait}'s {action} under {key} was told {said:?}"),
        )
    })
}

/// When the arming of the lapse the open at this position made is due, as the log that holds the open serves it.
fn lapse_due(logs: &[(u64, ServedLog)], (key, armed_at): (&str, u64), lapsing: &Name) -> Option<u64> {
    committed_at(logs, key, armed_at).and_then(|commit| {
        commit.follow_ons.iter().find_map(|one| match one {
            Planned::ArmTimer {
                timer,
                at: Value::Time(at),
                ..
            } if timer == lapsing => ms_of(at),
            _ => None,
        })
    })
}

fn fire_on_the_rows_a_new_holder_inherited(run: &mut Run, seed: u64, at: usize) -> Tried {
    let wait = wait_moved(at);
    let wait = wait.as_str();
    let Some(place) = waits_place(run) else {
        let said = "the storm's setup installed no waits".to_owned();
        return Err(not_placed_at(run, seed, TAKEOVER, said));
    };
    let actor = place.record(WAIT, wait);
    let lapsing = Name::parse(LAPSING).map_err(|why| failed(run, seed, format!("{LAPSING}: {why:?}")))?;
    // The open, which arms the lapse, and the pokes, each a row the lapse's record has changed in.
    let open_key = format!("{wait}-open");
    let armed_at = moved(run, seed, wait, ("open", &open_key), (To::Any, TAKEOVER))?;
    let logs = logs_of(run, seed, &actor)?;
    let Some(due) = lapse_due(&logs, (&open_key, armed_at), &lapsing) else {
        let said = format!("no log of {wait} holds its open at {armed_at} arming {LAPSING}");
        return Err(not_placed_at(run, seed, TAKEOVER, said));
    };
    let mut last = armed_at;
    for poke in 0..POKES {
        let key = format!("{wait}-poke-{poke}");
        last = moved(run, seed, wait, ("poke", &key), (To::Any, TAKEOVER))?;
    }
    // The holder stops while the lapse is due on no clock, so it can't have fired it, and the clock moves past its
    // lease.
    let (old, epoch) = match run.sim.world().owner(&actor) {
        Some((Some(old), epoch)) => (old, epoch),
        owner => {
            let said = format!("{wait}'s owner record says {owner:?} after its last poke at {last}");
            return Err(not_placed_at(run, seed, TAKEOVER, said));
        }
    };
    if !running(run, old) {
        let said = format!("{wait}'s holder, node {old}, is not up and running to stop");
        return Err(not_placed_at(run, seed, TAKEOVER, said));
    }
    let Some(other) = nodes(run).into_iter().find(|node| *node != old) else {
        let said = format!("no node but {wait}'s holder, node {old}, to take it over");
        return Err(not_placed_at(run, seed, TAKEOVER, said));
    };
    let wall = run.sim.world().wall_ms();
    if wall.saturating_add(WIDEST_SKEW_MS) >= due {
        let said = format!("{wait}'s last poke ended at {wall}, within the widest skew of its lapse, due at {due}");
        return Err(not_placed_at(run, seed, TAKEOVER, said));
    }
    let stop = STOPS[Schedule::stream(seed, "how the wait's holder stops").choose(STOPS.len())];
    run.apply(match stop {
        Stop::Pause => Step::Pause(old),
        Stop::Crash => Step::Crash(old),
    })?;
    let placed = taken_over_then_fired(
        run,
        seed,
        (wait, actor.as_str()),
        (old, other, epoch),
        (armed_at, last, due),
    );
    // The holder comes back, so the next try has every node: resumed from its pause, or booted again after its crash,
    // unless the seed's own steps already have.
    let stalled = run
        .sim
        .world()
        .nodes()
        .iter()
        .any(|view| view.id() == old && view.stalled());
    match stop {
        Stop::Pause if stalled => run.apply(Step::Resume(old))?,
        Stop::Crash if !nodes(run).contains(&old) => run.apply(Step::Boot(old))?,
        Stop::Pause | Stop::Crash => {}
    }
    placed
}

/// This node is up, its process booted and not paused.
fn running(run: &Run, node: u64) -> bool {
    run.sim
        .world()
        .nodes()
        .iter()
        .any(|view| view.id() == node && !view.stalled())
}

/// Past the old holder's stop: the clock past its lease, another node's poke the next holder's first move, and the
/// seed's own steps until the lapse is past due; then a fire of the open's arming, past the last poke, in a log of the
/// wait. Past the takeover, what didn't come judged nothing (`Missed::Unjudged`), and is not placed again.
fn taken_over_then_fired(
    run: &mut Run,
    seed: u64,
    (wait, actor): (&str, &str),
    (old, other, epoch): (u64, u64, u64),
    (armed_at, last, due): (u64, u64, u64),
) -> Tried {
    run.apply(Step::Advance(past_the_lease(run)))?;
    let key = format!("{wait}-poke-after");
    let after = moved(run, seed, wait, ("poke", &key), (To::Prefer(other), TAKEOVER))?;
    match run.sim.world().owner(actor) {
        Some((Some(holder), later)) if later > epoch && holder != old => {}
        owner => {
            let said = format!(
                "{wait}'s owner record says {owner:?} after the poke at {after}, where node {old} held it at epoch \
                 {epoch}"
            );
            return Err(not_placed_at(run, seed, TAKEOVER, said));
        }
    }
    let past = due.saturating_add(WIDEST_SKEW_MS).saturating_add(run.sim.lease_ms());
    for _ in 0..DRIVE_STEPS {
        if run.sim.world().wall_ms() >= past {
            break;
        }
        run.steps(1)?;
    }
    let no_fire =
        |said: String| format!("the takeover was placed, and {said}, so the fire on the inherited rows didn't come");
    if run.sim.world().wall_ms() < past {
        let said = format!("the run's clock was not past {past} after {DRIVE_STEPS} of the seed's steps");
        return Err(unjudged(run, seed, no_fire(said)));
    }
    let lapsing = Name::parse(LAPSING).map_err(|why| failed(run, seed, format!("{LAPSING}: {why:?}")))?;
    let logs = logs_of(run, seed, actor)?;
    let fired = logs.iter().any(|(_, log)| {
        log.iter().any(|(_, commit)| {
            commit.fired.as_ref() == Some(&lapsing) && commit.caused_by == Some(armed_at) && commit.position > last
        })
    });
    if !fired {
        let said = format!(
            "no node's log of {wait} holds a fire of the arming its open made at {armed_at} past its last poke before \
             the takeover, at {last}, once the clock is past {past}"
        );
        return Err(unjudged(run, seed, no_fire(said)));
    }
    Ok(())
}

/// The step of the clock-back schedule's race a try that didn't place it names.
const STEPPED_BACK: &str = "the step back";

/// This node's wall clock stepped to `offset_ms` from the run's own clock by a clock step (`Step::SkewWall`), which
/// holds it to nothing in the suite's runs, whose seam is off: `offset_ms` is what keeps it within the widest skew. The
/// offset is read from the node's wall clock as a caller reads it, a jump ahead in force included. Whether the node had
/// a clock to step.
fn clock_to(run: &mut Run, node: u64, offset_ms: i64) -> Result<bool, Failure> {
    let now = {
        let world = run.sim.world();
        let run_ms = i64::try_from(world.wall_ms()).unwrap_or(i64::MAX);
        let node_ms = world
            .nodes()
            .iter()
            .find(|view| view.id() == node)
            .and_then(|view| view.wall_ms());
        node_ms.map(|ms| i64::try_from(ms).unwrap_or(i64::MAX).saturating_sub(run_ms))
    };
    match now {
        Some(now) => run
            .apply(Step::SkewWall(node, offset_ms.saturating_sub(now)))
            .map(|()| true),
        None => Ok(false),
    }
}

/// The clock-back schedule's race not placed at this step: nothing tested on this counter, and the next try goes on.
fn clock_missed(run: &Run, seed: u64, step: &str, said: &str) -> Missed {
    not_placed_at(run, seed, step, format!("{said}: nothing tested"))
}

fn a_commit_after_its_holders_clock_steps_back(run: &mut Run, seed: u64, counter: &str) -> Tried {
    let (old, other) = started(run, seed, counter)?;
    let widest = i64::try_from(WIDEST_SKEW_MS).unwrap_or(i64::MAX);
    // Whichever node takes the counter over runs its clock as far ahead as a skew can, so it has the widest room to step
    // back once it holds it.
    for node in nodes(run) {
        clock_to(run, node, widest)?;
    }
    let epoch = epoch_of(run, counter);
    let stop = STOPS[Schedule::stream(seed, "how the counter's holder stops").choose(STOPS.len())];
    run.apply(match stop {
        Stop::Pause => Step::Pause(old),
        Stop::Crash => Step::Crash(old),
    })?;
    let placed = taken_over_then_stepped_back(run, seed, counter, (old, other, epoch), widest);
    // The holder comes back, so the next try has every node: resumed from its pause, or booted again after its crash,
    // unless the seed's own steps already have.
    let stalled = run
        .sim
        .world()
        .nodes()
        .iter()
        .any(|view| view.id() == old && view.stalled());
    match stop {
        Stop::Pause if stalled => run.apply(Step::Resume(old))?,
        Stop::Crash if !nodes(run).contains(&old) => run.apply(Step::Boot(old))?,
        Stop::Pause | Stop::Crash => {}
    }
    placed
}

/// A bump of this counter under this key, asked first at this node, told committed: the position its receipt names.
/// Told anything else, the step it was for wasn't placed.
fn bumped_at(run: &mut Run, seed: u64, counter: &str, (key, node, step): (&str, u64, &str)) -> Result<u64, Missed> {
    let asked = bump(run, seed, counter, key)?;
    let said = told(&run.ask(To::Prefer(node), &asked)?);
    committed(said.as_ref()).ok_or_else(|| {
        let said = format!("{counter}'s bump under {key} was told {said:?}");
        clock_missed(run, seed, step, &said)
    })
}

/// Past the old holder's stop: the clock past its lease, a bump at the other node the first move of the counter's new
/// holder, whichever node the owner record names at a later epoch, that node's clock stepped back as far behind the
/// run's as a skew can, and another bump there, which is the race when it commits at the time of the commit before it.
fn taken_over_then_stepped_back(
    run: &mut Run,
    seed: u64,
    counter: &str,
    (old, other, epoch): (u64, u64, Option<u64>),
    widest: i64,
) -> Tried {
    run.apply(Step::Advance(past_the_lease(run)))?;
    let after = bumped_at(run, seed, counter, (&format!("{counter}-after"), other, TAKEOVER))?;
    let actor = actor_of(run, counter);
    let holder = match run.sim.world().owner(&actor) {
        Some((Some(holder), later)) if epoch.is_some_and(|epoch| later > epoch) => holder,
        owner => {
            let said = format!(
                "{counter}'s owner record says {owner:?} after the bump at {after}, where node {old} held it at epoch \
                 {epoch:?}"
            );
            return Err(clock_missed(run, seed, TAKEOVER, &said));
        }
    };
    if !clock_to(run, holder, widest.saturating_neg())? {
        let said = format!("{counter}'s holder, node {holder}, has no clock to step back");
        return Err(clock_missed(run, seed, STEPPED_BACK, &said));
    }
    let back_key = format!("{counter}-back");
    let back = bumped_at(run, seed, counter, (&back_key, holder, STEPPED_BACK))?;
    // The race: on the new holder's log, the commit at `back` has the time of the commit before it.
    let logs = served(run, seed, counter)?;
    let log = logs.iter().find(|(node, _)| *node == holder).map(|(_, log)| log);
    let commits: Vec<&CommitRecord> = log
        .map(|log| log.iter().map(|(_, commit)| commit).collect())
        .unwrap_or_default();
    let at = commits.iter().position(|commit| commit.position == back);
    let keyed = log.is_some_and(|log| keyed_in(log, &back_key) == [back]);
    let (Some(this), Some(before), true) = (
        at.and_then(|at| commits.get(at)),
        at.and_then(|at| at.checked_sub(1)).and_then(|at| commits.get(at)),
        keyed,
    ) else {
        let said = format!(
            "node {holder}'s log of {counter} holds no commit before its bump under {back_key} at {back}, or holds the \
             bump elsewhere"
        );
        return Err(clock_missed(run, seed, STEPPED_BACK, &said));
    };
    let (time, last) = (&this.commit_time, &before.commit_time);
    if time < last {
        let said = format!(
            "node {holder}'s log of {counter} holds its bump at {back} at time {:?}, before the commit at {} at {:?}",
            ms_of(time),
            before.position,
            ms_of(last)
        );
        return Err(Missed::Broke(failed(run, seed, said)));
    }
    if time > last {
        let said = format!(
            "node {holder}'s bump of {counter} at {back} committed at {:?}, after the commit at {} at {:?}: its clock \
             was not behind",
            ms_of(time),
            before.position,
            ms_of(last)
        );
        return Err(clock_missed(run, seed, STEPPED_BACK, &said));
    }
    eprintln!(
        "note: seed {seed} clock back: {actor} at {back} on node {holder}, its clock stepped back, committed at {:?} ms, \
         the time of the commit at {} before it",
        ms_of(time),
        before.position
    );
    Ok(())
}

pub fn a_commit_after_its_new_holders_clock_steps_back(seed: u64) -> Ending {
    let mut run = match Run::start(seed) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    // Its apps come in through the front, as the storm's do, under the same faults, until it has a counter to race on.
    if let Err(failure) = run.set_up_a_counter() {
        return run.ended(Some(failure));
    }
    tried_up_to(run, MOVED_TRIES, |run, at| {
        let tried = a_commit_after_its_holders_clock_steps_back(run, seed, &format!("c-clock-{at}"));
        if let Err(Missed::Placing(failure)) = &tried {
            eprintln!("note: seed {seed} try {at} missed: {}", failure.message);
        }
        tried
    })
}

pub fn a_fire_on_the_rows_a_new_holder_inherited(seed: u64) -> Ending {
    let mut run = match Run::start(seed) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    // Its apps come in through the front, as the storm's do, under the same faults, until it has waits to race on.
    if let Err(failure) = run.set_up_the_waits() {
        return run.ended(Some(failure));
    }
    tried_up_to(run, MOVED_TRIES, |run, at| {
        fire_on_the_rows_a_new_holder_inherited(run, seed, at)
    })
}

pub fn a_wait_settled_before_its_timer(seed: u64) -> Ending {
    let mut run = match Run::start(seed) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    // Its apps come in through the front, as the storm's do, under the same faults, until it has waits to race on.
    if let Err(failure) = run.set_up_the_waits() {
        return run.ended(Some(failure));
    }
    tried(run, |run, at| settled_before_its_timer(run, seed, at))
}

pub fn two_writes_to_one_record_from_two_nodes_at_once(seed: u64) -> Ending {
    scheduled(seed, "two", two_writes_to_one_record_at_once)
}

pub fn a_takeover_with_an_upload_in_flight(seed: u64) -> Ending {
    scheduled(seed, "takeover", takeover_with_an_upload_in_flight)
}

pub fn a_stale_permit_after_a_commit_moves_the_log_on(seed: u64) -> Ending {
    scheduled(seed, "stale", stale_permit_after_a_commit_moves_the_log_on)
}

/// The step of the life schedule's race a try that didn't place it names.
const BEGUN_AGAIN: &str = "the life begun again";

/// The counter's app, by its tenant's id and its own as the API named them: the app whose data key the install path
/// made, whose keys the life schedule writes.
fn counter_app(run: &Run) -> Option<(String, String)> {
    let place = place_of(run)?;
    let hex = |id: &str| u128::from_str_radix(id, 16).ok();
    run.made.iter().find_map(|made| {
        let (_, app) = made.apps.iter().find(|(_, app)| hex(app) == Some(place.app))?;
        (hex(&made.tenant) == Some(place.tenant)).then(|| (made.tenant.clone(), app.clone()))
    })
}

/// This node's own wall clock now, as a caller reads it: none for a node with no process.
fn wall_of(run: &Run, node: u64) -> Option<u64> {
    let world = run.sim.world();
    world
        .nodes()
        .iter()
        .find(|view| view.id() == node)
        .and_then(|view| view.wall_ms())
}

/// The platform's first write of this key of the counter's app, at version 0, under its own key, as the install path
/// writes an app's own key (`Install::AppKey`), signed now.
fn a_key_written(run: &Run, (tenant, app): (&str, &str), handle: &str, now_ms: u64) -> temper_api::ApiRequest {
    let path = format!("/tenants/{tenant}/apps/{app}/vault/{handle}");
    let credential = run.platform.signed(&Claims::of("platform", "operator", now_ms));
    let mut request = front::post(&path, handle, Some(&credential), &format!("the value of {handle}"));
    request.headers.push((VAULT_EXPECTED_HEADER.to_owned(), "0".to_owned()));
    request
}

/// What an answer says, for a try's words.
fn told_of(answer: Option<&temper_api::ApiAnswer>) -> String {
    answer.map_or_else(
        || "no answer".to_owned(),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

/// That write at whichever node takes work, by the one client's rule, asked again under its key up to `TRIES` times
/// until it is answered done: nothing then, or else what it was told last.
fn written_anywhere(run: &mut Run, app: (&str, &str), handle: &str) -> Result<Option<String>, Failure> {
    let mut told = String::new();
    for _ in 0..TRIES {
        let platform = run.platform.clone();
        let (path, key) = (
            format!("/tenants/{}/apps/{}/vault/{handle}", app.0, app.1),
            handle.to_owned(),
        );
        let request_of = move |now_ms: u64| {
            let credential = platform.signed(&Claims::of("platform", "operator", now_ms));
            let mut request = front::post(&path, &key, Some(&credential), &format!("the value of {key}"));
            request.headers.push((VAULT_EXPECTED_HEADER.to_owned(), "0".to_owned()));
            request
        };
        let answer = run.at_a_front(To::Any, None, Box::new(request_of))?;
        if answer.as_ref().is_some_and(front::done) {
            return Ok(None);
        }
        told = told_of(answer.as_ref());
    }
    Ok(Some(told))
}

/// That write at exactly this node's front, one try at a time and none at any other node, asked again under its key
/// while the node stays in the life it is in, until the run's clock is past a lease from its first try, so a lease the
/// node's last life held has run out, and for no more than `DRIVE_STEPS` tries: nothing once it is answered done, so
/// that node's shell sealed every value it sealed for it, on its own vault, in this life, before it answered; else what
/// it was told, and where.
fn sealed_at(run: &mut Run, node: u64, app: (&str, &str), handle: &str) -> Result<Option<String>, Failure> {
    let life_of = |run: &Run| {
        run.sim
            .world()
            .nodes()
            .iter()
            .find(|view| view.id() == node)
            .map(temper_sim::NodeView::boots)
    };
    let life = life_of(run);
    let mut told = String::new();
    let until_ms = run.sim.world().elapsed_ms().saturating_add(past_the_lease(run));
    for _ in 0..DRIVE_STEPS {
        if run.sim.world().elapsed_ms() > until_ms {
            break;
        }
        let request = a_key_written(run, app, handle, run.sim.world().elapsed_ms());
        let answer = run.once_at_a_front(node, request)?;
        if life_of(run) != life {
            return Ok(Some(format!(
                "node {node} left its life {life:?} while the write of {handle} went on"
            )));
        }
        if answer.as_ref().is_some_and(front::done) {
            return Ok(None);
        }
        told = told_of(answer.as_ref());
    }
    Ok(Some(format!(
        "the platform's write of {handle} at node {node}'s front was told {told}"
    )))
}

/// The life schedule's race not placed at this step: nothing tested on this try, and the next goes on.
fn life_missed(run: &Run, seed: u64, step: &str, said: &str) -> Missed {
    not_placed_at(run, seed, step, format!("{said}: nothing tested"))
}

/// A node booted, its clock first where this offset from the run's puts it and the node crashed, if it is up: the ms
/// its program began at, on its own clock, as it reads it once the boot is taken (the program begins in that step).
fn booted_at(run: &mut Run, node: u64, offset_ms: i64) -> Result<Option<u64>, Failure> {
    if nodes(run).contains(&node) {
        if !clock_to(run, node, offset_ms)? {
            return Ok(None);
        }
        run.apply(Step::Crash(node))?;
    }
    run.apply(Step::Boot(node))?;
    Ok(wall_of(run, node))
}

fn a_life_begun_where_the_last_began(run: &mut Run, seed: u64, at: usize) -> Tried {
    let Some(app) = counter_app(run) else {
        let said = "the storm's setup made no counter app through the front whose keys to write";
        return Err(life_missed(run, seed, BEGUN_AGAIN, said));
    };
    // A node up to place it on, the seed's own steps taken until one is, as its faults bring nodes back.
    for _ in 0..DRIVE_STEPS {
        if !nodes(run).is_empty() {
            break;
        }
        run.steps(1)?;
    }
    let up = nodes(run);
    let drawn = Schedule::stream(seed, &format!("which node lives twice, try {at}")).choose(up.len().max(1));
    let Some(&node) = up.get(drawn) else {
        let said = format!("no node was up after {DRIVE_STEPS} of the seed's steps");
        return Err(life_missed(run, seed, BEGUN_AGAIN, &said));
    };
    let placed = two_lives_begun_at_one_ms(run, seed, at, (node, &app));
    // The node comes back, so the next try has every node, unless the seed's own steps already have.
    if !nodes(run).contains(&node) {
        run.apply(Step::Boot(node))?;
    }
    placed
}

/// The race on this node, the counter's app's keys written there in each of two lives begun at one ms on its clock.
fn two_lives_begun_at_one_ms(run: &mut Run, seed: u64, at: usize, (node, app): (u64, &(String, String))) -> Tried {
    let widest = i64::try_from(WIDEST_SKEW_MS).unwrap_or(i64::MAX);
    let (tenant, id) = (app.0.as_str(), app.1.as_str());
    // Its clock as far ahead as a skew can put it, so it has the widest room to step back to the ms its next life begins
    // at, and down past any lease its last life held; meanwhile the platform writes a key of the app at another node,
    // whose holders of the app's control actor and its tenant's log are then up, so this life's own write waits on none.
    if !clock_to(run, node, widest)? {
        return Err(life_missed(
            run,
            seed,
            BEGUN_AGAIN,
            &format!("node {node} has no clock to step"),
        ));
    }
    run.apply(Step::Crash(node))?;
    run.apply(Step::Advance(past_the_lease(run)))?;
    if let Some(told) = written_anywhere(run, (tenant, id), &format!("life_{at}_before"))? {
        let said = format!("the platform's write of life_{at}_before at any node's front was told {told}");
        return Err(life_missed(run, seed, BEGUN_AGAIN, &said));
    }
    let Some(first) = booted_at(run, node, widest)? else {
        return Err(life_missed(
            run,
            seed,
            BEGUN_AGAIN,
            &format!("node {node} did not boot"),
        ));
    };
    if let Some(said) = sealed_at(run, node, (tenant, id), &format!("life_{at}_first"))? {
        return Err(life_missed(run, seed, BEGUN_AGAIN, &said));
    }
    // Its clock back to the ms its last life began at, and a new life at once.
    let before = wall_of(run, node).unwrap_or(first);
    let run_ms = i64::try_from(run.sim.world().wall_ms()).unwrap_or(i64::MAX);
    let back = i64::try_from(first).unwrap_or(i64::MAX).saturating_sub(run_ms);
    let second = booted_at(run, node, back)?;
    if second != Some(first) {
        let said = format!("node {node}'s next life began at {second:?} ms on its clock, not at {first}");
        return Err(life_missed(run, seed, BEGUN_AGAIN, &said));
    }
    if let Some(said) = sealed_at(run, node, (tenant, id), &format!("life_{at}_second"))? {
        return Err(life_missed(run, seed, BEGUN_AGAIN, &said));
    }
    eprintln!(
        "note: seed {seed} life: node {node}'s two lives began at {first} ms on its clock, stepped back {} ms between \
         them, and each sealed a key of app {id} of tenant {tenant} at its front",
        before.saturating_sub(first)
    );
    Ok(())
}

pub fn a_life_begun_where_its_last_life_began(seed: u64) -> Ending {
    scheduled_on_lives(seed)
}

/// The life schedule's run: its apps installed by the storm's own setup with the seed's faults held, and the faults
/// begun, as a written schedule whose subject is not installing starts (decision 207), and its race tried under them
/// until it is placed or `MOVED_TRIES` have missed.
fn scheduled_on_lives(seed: u64) -> Ending {
    let run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    tried_up_to(run, MOVED_TRIES, |run, at| {
        let tried = a_life_begun_where_the_last_began(run, seed, at);
        if let Err(Missed::Placing(failure)) = &tried {
            eprintln!("note: seed {seed} try {at} missed: {}", failure.message);
        }
        tried
    })
}

/// A run started as the storm starts one, and this schedule in place of its step mix, placed on a fresh counter until
/// it is reached or `TRIES` have missed; and its ending.
fn scheduled(seed: u64, name: &str, schedule: fn(&mut Run, u64, &str) -> Tried) -> Ending {
    let mut run = match Run::start(seed) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    // Its apps come in through the front, as the storm's do, under the same faults, until it has a counter to race on.
    if let Err(failure) = run.set_up_a_counter() {
        return run.ended(Some(failure));
    }
    tried(run, |run, at| schedule(run, seed, &format!("c-{name}-{at}")))
}

/// A schedule placed on a fresh record until it is reached or `TRIES` have missed, and the run's end.
fn tried(run: Run, schedule: impl FnMut(&mut Run, usize) -> Tried) -> Ending {
    tried_up_to(run, TRIES, schedule)
}

/// A schedule placed on a fresh record until it is reached or `tries` have missed, and the run's end.
fn tried_up_to(mut run: Run, tries: usize, mut schedule: impl FnMut(&mut Run, usize) -> Tried) -> Ending {
    let mut missed = vec![];
    for at in 0..tries {
        match schedule(&mut run, at) {
            Ok(()) => return run.ended(None),
            Err(Missed::Broke(failure) | Missed::Unjudged(failure)) => return run.ended(Some(failure)),
            Err(Missed::Placing(failure)) => missed.push(failure),
        }
    }
    let last = missed.pop().map(|failure| Failure {
        message: format!("in {tries} tries, none placed its race; the last: {}", failure.message),
        ..failure
    });
    run.ended(last)
}
