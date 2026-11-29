//! A record actor's commit that is due a checkpoint and stores none, since a dedup entry's chain head is in no row it can
//! read, is told to the operator: the node that confirmed it names in its status for that actor the commit and the
//! entry with no head, and counts it (S-CLUSTER-07); the move still commits, and none of the log is taken out (S-LOG-10,
//! focus a Forum post). Release 1 skipped such a checkpoint and said nothing of it (task
//! t-v2-checkpoint-miss-reported).
//!
//! No undamaged path leaves an entry with no head: a log is taken out only in the transaction that writes the
//! checkpoint holding the heads of the entries before it. Nor does a commit's row gone: the fold makes the dedup index
//! from the rows it reads, so the row's entry goes with it. What leaves an entry with no head is a row the fold reads
//! and the head's lookup does not: a commit filed under a key that is not its position's, which `commit_row_at` refuses.
//! The run makes that damage itself, as a store that misfiles one row would: production's machine for the suite's
//! `Things`, wrapped so that in the transaction of the one move named `b` its commit's row goes under its own key with
//! one byte after it, which sorts where its position's does.
//!
//! Under the seed's faults, a client moves one Thing with `a`, its first commit, which is always due a checkpoint, then
//! with `b`, the commit whose head the damage takes, at position P, then with `a` again up to `MOVES` times, each under
//! a key of its own and sent again under it until it is answered. After each it reads every node's status. It holds the
//! run to:
//! - at a release that writes checkpoints (`WRITES_CHECKPOINTS`), a node's status for the Thing names
//!   `CheckpointSkipped` with `head_at` P and the position of a commit after P, and counts one at least; and the
//!   Thing's log as the bucket holds it then has that commit, no checkpoint at P or after, and every commit from its
//!   checkpoint to its last, none taken out;
//! - at a release that writes none, no node's status names a miss, since no commit is due a checkpoint.
//!
//! A node's word dies with its life, so one that crashed since says nothing; but every commit due a checkpoint after P
//! misses it again, as the checkpoint never moves past P, so the run goes on until a node that heard one still runs.
//!
//! check = "a_skipped_checkpoint_is_reported"
//! covers = ["S-CLUSTER-07"]
//! route = "dst"

use std::collections::BTreeMap;

use crate::Ending;
use crate::suite::mbt::{ThingsMachine, a_things_actor, a_things_move};
use temper_kernel::commit::{CommitRecord, MoveReply, WRITES_CHECKPOINTS};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::overdue::OverduePace;
use temper_kernel::platform::PlatformMachine;
use temper_kernel::policy::MakesDoors;
use temper_kernel::read_models::{CHECKPOINT_PREFIX, checkpoint_key};
use temper_kernel::scope::{ActorScope, InputError, RunningScope, ScopeHandle};
use temper_kernel::served::FindsTables;
use temper_kernel::start::{NotRecovered, ReadAnswer, StartFailure, StartRead};
use temper_kernel::status::Missed;
use temper_kernel::{ActorMachine, DueTimer, MachineError, MakesMachine, OnNode, Txn};
use temper_sim::{Event, Failure, Options, Scenario, Sim, World};

/// The one Thing the client moves.
const ID: &str = "missed";
/// The move whose commit the damage files under a key that is not its position's.
const MISFILED: &str = "b";
/// How many moves after the damaged one the client makes, at most: enough that a checkpoint comes due, which by entries
/// is ten times the first checkpoint's, and that a node that heard a miss still runs.
const MOVES: usize = 60;
/// How many times a move not answered is sent again under its key, a lease apart.
const ATTEMPTS: usize = 8;

/// Production's machine for the suite's `Things`, filing the commit of each move named `b` under its own key with one
/// byte after it, in that move's own transaction.
#[derive(Debug)]
struct Misfiling(PlatformMachine);

/// What a node makes [`Misfiling`] from.
struct Misfiles;
impl MakesMachine for Misfiles {
    type Machine = Misfiling;
    fn machine() -> Misfiling {
        Misfiling(<ThingsMachine as MakesMachine>::machine())
    }
}

impl Misfiling {
    /// The log's last row, if its commit is a `b` still under its position's key, goes under that key and one byte.
    fn misfile(txn: &mut impl Txn) -> Result<(), MachineError> {
        let Some((key, row)) = txn.list(LOG_PREFIX, b"", usize::MAX)?.pop() else {
            return Ok(());
        };
        let commit = CommitRecord::from_row(&row)?;
        if commit.action.as_str() != MISFILED || key != log_key(commit.position) {
            return Ok(());
        }
        txn.delete(&key)?;
        let mut misfiled = key;
        misfiled.push(b'~');
        txn.put(&misfiled, &row)
    }
}

/// Everything goes to production's machine, and a move's transaction then misfiles a `b`.
impl ActorMachine for Misfiling {
    const STARTS_ON_ITS_FIRST_SNAPSHOT: bool = PlatformMachine::STARTS_ON_ITS_FIRST_SNAPSHOT;
    fn runs_in(&mut self, running: Result<RunningScope, InputError>) -> Result<(), MachineError> {
        self.0.runs_in(running)
    }
    fn serves(&mut self, given: &impl FindsTables, actor: &ScopeHandle<ActorScope>) {
        self.0.serves(given, actor);
    }
    fn can_serve(&mut self, txn: &mut impl OnNode) -> bool {
        self.0.can_serve(txn)
    }
    fn hears_its_grants(&mut self, given: &impl FindsTables, txn: &mut impl OnNode) -> bool {
        self.0.hears_its_grants(given, txn)
    }
    fn waits_for_its_grants(&mut self, request: &[u8], given: &impl FindsTables, txn: &mut impl OnNode) -> bool {
        self.0.waits_for_its_grants(request, given, txn)
    }
    fn follow_the_pointer(
        &mut self,
        row: Option<&[u8]>,
        given: &impl FindsTables,
        doors: &impl MakesDoors,
        running: Option<&RunningScope>,
    ) -> Result<(), MachineError> {
        self.0.follow_the_pointer(row, given, doors, running)
    }
    fn keeps_overdue_to(&mut self, pace: OverduePace) {
        self.0.keeps_overdue_to(pace);
    }
    fn overdue_pace(&self) -> Option<&OverduePace> {
        self.0.overdue_pace()
    }
    fn answers_through(&mut self, doors: &impl MakesDoors, running: &RunningScope) {
        self.0.answers_through(doors, running);
    }
    fn start(&mut self, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.0.start(txn)
    }
    fn recovered(&mut self, running: Option<&RunningScope>, txn: &mut impl Txn) -> Result<(), NotRecovered> {
        self.0.recovered(running, txn)
    }
    fn read_at_start(&self) -> Result<ReadAnswer, StartFailure> {
        self.0.read_at_start()
    }
    fn started_on(&mut self, read: StartRead) {
        self.0.started_on(read);
    }
    fn read_by_start(&self) -> StartRead {
        self.0.read_by_start()
    }
    fn told_on_nothing(
        &mut self,
        running: Option<&RunningScope>,
        request: &[u8],
        now_ms: u64,
    ) -> Result<Option<Vec<u8>>, MachineError> {
        self.0.told_on_nothing(running, request, now_ms)
    }
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let reply = self.0.handle(request, txn)?;
        Self::misfile(txn)?;
        Ok(reply)
    }
    fn handle_on_node(
        &mut self,
        request: &[u8],
        given: &impl FindsTables,
        doors: &impl MakesDoors,
        txn: &mut impl OnNode,
    ) -> Option<Result<Vec<u8>, MachineError>> {
        self.0.handle_on_node(request, given, doors, txn)
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.0.on_timer(timer, txn)
    }
    fn take_told(&mut self) -> Vec<temper_kernel::moved::MoveTold> {
        self.0.take_told()
    }
    fn take_missed(&mut self) -> Vec<Missed> {
        self.0.take_missed()
    }
    fn on_give_up(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<bool, MachineError> {
        self.0.on_give_up(timer, txn)
    }
}

/// What each answered call was told, by its id: its reply's bytes.
#[derive(Default)]
struct Calls {
    replies: BTreeMap<u64, Vec<u8>>,
}
impl Scenario for Calls {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if let Event::Answered { call, reply, .. } = event {
            self.replies.insert(*call, reply.clone());
        }
        Ok(())
    }
}

pub fn a_skipped_checkpoint_is_reported(seed: u64) -> Ending {
    let mut calls = Calls::default();
    let judged = Sim::<Misfiles>::start(seed, Options::default(), &mut calls)
        .and_then(|mut sim| reported(&mut sim, &mut calls, seed).map(|()| sim.trace_hash()));
    match judged {
        Ok(trace) => Ending::passed(trace),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

fn failed(sim: &Sim<Misfiles>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

/// The Thing moved under this key: the position its commit is at, once a send under the key is answered with it, or
/// nothing if none was in `ATTEMPTS` sends.
fn committed(
    sim: &mut Sim<Misfiles>,
    calls: &mut Calls,
    seed: u64,
    (key, move_name): (&str, &str),
) -> Result<Option<u64>, Failure> {
    let body = a_things_move(ID, key, move_name);
    let nodes = Options::default().nodes;
    for attempt in 0..ATTEMPTS {
        let from = nodes.get(attempt % nodes.len()).copied().unwrap_or(1);
        let call = sim.send(from, &a_things_actor(ID), &body, calls)?;
        let lease_ms = sim.lease_ms();
        sim.pass(lease_ms, &nodes, calls)?;
        let Some(reply) = calls.replies.get(&call) else {
            continue;
        };
        match MoveReply::from_bytes(reply) {
            Ok(MoveReply::Applied { position } | MoveReply::Replayed { position }) => return Ok(Some(position)),
            // Nothing of the move ran and nothing is decided: only a send again under its key settles it.
            Ok(MoveReply::BeforeItsKey { .. }) => {}
            Ok(refused @ MoveReply::Refused { .. }) => {
                return Err(failed(
                    sim,
                    seed,
                    format!("{ID}'s move under {key} was refused: {refused:?}"),
                ));
            }
            Err(why) => return Err(failed(sim, seed, format!("{ID}'s reply under {key} reads as {why:?}"))),
        }
    }
    Ok(None)
}

/// Each running node's word on the Thing that names a miss: the node, the latest miss and how many.
fn misses_heard(sim: &Sim<Misfiles>, runtime: &str) -> Vec<(u64, Missed, u64)> {
    let world = sim.world();
    let nodes = world.nodes();
    let heard = nodes.iter().flat_map(|node| {
        let reports = node.actor_reports().into_iter();
        let of_the_thing = reports.filter(|report| report.actor == runtime);
        of_the_thing.filter_map(move |report| Some((node.id(), report.missed?, report.misses)))
    });
    heard.collect()
}

fn reported(sim: &mut Sim<Misfiles>, calls: &mut Calls, seed: u64) -> Result<(), Failure> {
    let runtime = Sim::<Misfiles>::runtime_actor(&a_things_actor(ID));
    if committed(sim, calls, seed, (&format!("{ID}-first"), "a"))?.is_none() {
        return Err(failed(
            sim,
            seed,
            format!("nothing tested: {ID}'s first move was not answered in {ATTEMPTS} sends"),
        ));
    }
    let Some(damaged) = committed(sim, calls, seed, (&format!("{ID}-misfiled"), MISFILED))? else {
        return Err(failed(
            sim,
            seed,
            format!("nothing tested: {ID}'s move {MISFILED} was not answered in {ATTEMPTS} sends"),
        ));
    };
    for at in 0..MOVES {
        committed(sim, calls, seed, (&format!("{ID}-{at}"), "a"))?;
        let heard = misses_heard(sim, &runtime);
        if !WRITES_CHECKPOINTS {
            if let Some((node, missed, misses)) = heard.first() {
                return Err(failed(
                    sim,
                    seed,
                    format!(
                        "node {node}'s status for {ID} names {missed:?} ({misses} misses) at a release that writes no \
                         checkpoint, so no commit is due one"
                    ),
                ));
            }
            continue;
        }
        if let Some(&(node, missed, misses)) = heard.first() {
            return judged(sim, seed, (node, missed, misses), damaged);
        }
    }
    if !WRITES_CHECKPOINTS {
        return Ok(());
    }
    Err(failed(
        sim,
        seed,
        format!(
            "after {MOVES} moves past the one at {damaged}, whose commit's row is under a key not its position's, no \
             running node's status for {ID} names a skipped checkpoint"
        ),
    ))
}

/// A node's word on a miss, against the Thing's log as the bucket holds it: the miss names the entry with no head and a
/// commit after it, which is in the log, and the log keeps every commit from its checkpoint, which is before the entry.
fn judged(
    sim: &Sim<Misfiles>,
    seed: u64,
    (node, missed, misses): (u64, Missed, u64),
    damaged: u64,
) -> Result<(), Failure> {
    let Missed::CheckpointSkipped { position, head_at } = missed;
    if head_at != damaged || position <= damaged || misses == 0 {
        return Err(failed(
            sim,
            seed,
            format!(
                "node {node}'s status for {ID} names {missed:?} ({misses} misses), not a checkpoint skipped at a commit \
                 after {damaged} for the entry at {damaged}, whose commit's row is under a key not its position's"
            ),
        ));
    }
    let rows = sim
        .world()
        .rebuilt_rows(&a_things_actor(ID))
        .map_err(|why| failed(sim, seed, format!("{ID}'s files did not rebuild: {why}")))?
        .unwrap_or_default();
    let past_the_entry = checkpoint_key(damaged);
    let checkpoints: Vec<&Vec<u8>> = rows
        .iter()
        .map(|(key, _)| key)
        .filter(|key| key.starts_with(CHECKPOINT_PREFIX))
        .collect();
    let mut positions = Vec::new();
    for (key, row) in rows.iter().filter(|(key, _)| key.starts_with(LOG_PREFIX)) {
        let commit = CommitRecord::from_row(row)
            .map_err(|why| failed(sim, seed, format!("a row of {ID}'s log reads as {why:?}")))?;
        positions.push((commit.position, key == &log_key(commit.position)));
    }
    let first = positions.first().map(|(at, _)| *at).unwrap_or_default();
    let last = positions.last().map(|(at, _)| *at).unwrap_or_default();
    let whole = positions.iter().map(|(at, _)| *at).eq(first..=last);
    let has_it = positions.contains(&(position, true));
    let none_after = checkpoints.iter().all(|key| **key < past_the_entry);
    if !has_it || !whole || !none_after || checkpoints.is_empty() {
        return Err(failed(
            sim,
            seed,
            format!(
                "node {node}'s status for {ID} names {missed:?} ({misses} misses), but its log in the bucket holds \
                 commits {first} to {last} (whole: {whole}, the commit at {position} under its key: {has_it}) and \
                 {} checkpoints, {} at {damaged} or after: the move is to stay committed, and nothing taken out",
                checkpoints.len(),
                checkpoints.iter().filter(|key| ***key >= past_the_entry).count()
            ),
        ));
    }
    Ok(())
}
