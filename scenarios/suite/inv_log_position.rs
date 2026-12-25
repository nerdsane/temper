//! Every move in an actor's one log was checked against that actor's state at the exact position it fills, and a row,
//! once written, stays where it is (S-LOG-01). It rebuilds what scenarios/kernel/commit-core's three S-LOG-01 scenarios
//! judged (every_move_is_checked_at_the_position_it_fills, a_row_stays_once_written and
//! a_fire_is_checked_at_the_position_it_fills, frozen by decision 189) on the storm's apps, nodes and faults, and is to
//! be the program half of `checks/49-log-checked-at-its-position` in their place once the suite reaches what they
//! reached: S-LOG-01's two plants caught by its name, on storm seeds and on seeds of the written schedule
//! a_fire_on_the_rows_a_new_holder_inherited (scenarios/suite/schedules.rs) that place its race. Until then 49 runs the
//! three scenarios, and this judges every storm and every written schedule beside the suite's other invariants.
//!
//! After every step, on each node's log of each actor, as that node serves it (the moves run again are an app actor's):
//! - **A row stays once written.** While one node holds an actor, by its status at the epoch the bucket's owner record
//!   names (`Sees::holding`), from one look to the next, every row it showed is still there, the same bytes under the
//!   same key, and its log is no shorter. A row that changed or went breaks it, "a row moved or vanished once written".
//!   An app's index may take out its log before its latest checkpoint (S-LOG-10): the rows it showed before the one
//!   its log starts at now went by that rule, and the rest must stay. So may any other actor's log before its one
//!   checkpoint row (a record actor's, S-LOG-10): when the log's first row is at P past 0 and the node's store holds
//!   `checkpoint/P` and no other checkpoint row, read in the same look (`Sees::checkpoints`), the rows it showed before
//!   P went by that rule; a row at or past P that moved or went, or a start past 0 with no such checkpoint, breaks it as
//!   before. A checkpoint read that fails is deferred as a failed log read is (`Unread::keep`). (t-v2-actor-db-cap.)
//! - **Each row is at its position.** The commit of row `i` is at position `i`, past the position an index's log starts
//!   at.
//! - **Each request and each fire was checked at its position.** For the commit at row `i` of a caller's request or of
//!   a timer's fire, the move is built again as the machine builds it, by production's own `move_of`, at the commit's
//!   time, and production's own one step (`temper_step::step`) runs it on the records the rows before `i` leave, under
//!   the app of the bundle the commit names. The step must give that commit: a commit that made its move holds what the
//!   step writes, record for record, and the follow-ons it plans, in order (the kernel adds only the give-ups of a
//!   unique key a move changed, after them); a fire the step refuses there must be journaled refused for the step's own
//!   reason, and one the step makes must not be. A move decided on any other state is one the step refuses at its
//!   position, or one that writes or plans something else there, and breaks it, "a request not decided at its position"
//!   or "a fire not decided at its position".
//! - **Each request refused by its step was refused at its position.** A refused request commits nothing, so its reply
//!   is what shows it: one the client heard refused for a reason only the step gives (a status, a record there already,
//!   a guard, a rule, a child), whose reply names the position it was decided on, is run again by the same `move_of`
//!   and step on the records the rows to that position leave, under the bundle of the commit there, once some node's
//!   log shows that position, and the step must refuse it there for that reason; and one refused for no such record
//!   must not name a position whose rows hold that record. A request decided on an older state and refused for it
//!   breaks it, "a request not decided at its position". The reply holds no time, so the move is built at the commit
//!   time of the row it names, the earliest it can have been decided at: a guard that reads the time could differ (no
//!   app of the storm's has one).
//!
//! A request's move is the one the client sent of that actor under the commit's key, with the commit's action and
//! principal, unwrapped from every form a node's shell asks it in (plain, `Conditional`, `GrantedMove`, and either
//! under `AskedOfASet`, by the storm's own `storm::move_of`); if several asks carry that key with other moves, the
//! commit holds if it is the step's for one of them. A fire's move is the one its arming commit stored for it, as the
//! machine's `fire_of` builds it: the commit at `caused_by`, which must be among the rows before it, arms the timer the
//! fire names (`fired`), and the fire runs that timer's declared action on the record of the move that armed it, with
//! the input that arming gave it, as the principal that arming commit holds, under the key `fire_key` gives that
//! arming. The record of the move that armed it is the record of the request it was, or of the fire it was, found again
//! the same way.
//!
//! The rows a move is checked on are folded here, each row's written records stored as it holds them
//! (`ActorRecords::with_stored`), the fold the three scenarios made: so a defect in the kernel's own fold
//! (`LogSoFar::fold_commit`) shows too, as a move decided on what that fold left.
//!
//! A commit it can't re-run breaks it, named: a request no ask of the client's holds under its key, action and
//! principal, a request's commit that holds a refusal (a refused request commits nothing), a fire whose arming is not
//! among the rows before it or arms no such timer, a commit under a bundle the storm did not load, a row that does not
//! decode.
//!
//! What this doesn't judge, never passed over. The seed's report counts by name (`counted`) the moves of the other
//! causes, the fires whose arming's record it can't name, the commits refused outside the step, the moves on a record
//! that lacks a started field, and the refusals it can't place; the other four, what the kernel adds beside the step,
//! the kernel's own commits, the control and platform actors' moves, and rows across a change of holder, it counts not
//! at all, and says only here:
//! - **Moves of the other causes**: a message's, an intent's delivery, a module's answer and an effect's answer. Their
//!   move is built by the kernel's delivery and journal code from what another log or the journal holds, which this
//!   does not copy. Their rows still fold into what every later move is judged on, and they stay in place like any row.
//! - **A fire whose arming move's record this can't name**: armed by a move of one of those causes.
//! - **What the kernel decides outside the one step**: a commit refused by the policy (before the step or after it),
//!   for a record its actor may not hold where the rows before it don't hold it either, for a unique key, a claim or a
//!   child of another's past a step that made the move, or for a timer due at a time no seam takes, is counted; whether
//!   those were right is inv_authz's, inv_policy's and the claims' to judge. A commit refused for what only the step
//!   refuses for must be the step's own refusal at its position, and one refused for no such record while the rows
//!   before it hold that record, as an undeclared action its bundle declares, or for an input its schema takes there,
//!   breaks it.
//! - **What the kernel adds to a commit beside the step's writes and follow-ons**: the follow-ons' keys, the effects
//!   and module calls asked, `next_due`, claims, journals, the chain head (S-LOG-07's), and the give-ups' content.
//! - **A move on a record that lacks a field its bundle starts with a declared value**: production's fold fills such a
//!   field (S-EVOLVE-02) and this fold doesn't, so the move is counted, not run. A first move's step fills them, so
//!   only a deploy that adds a field leaves one; other records a guard reads are not looked at for this.
//! - **The kernel's own commits** (conversions, give-ups, claims, bookkeeping): no app's step makes them. They fold.
//! - **A refusal the kernel decides outside the step**, or whose reply names no position, and one at a position no look
//!   of a node showed by the run's end.
//! - **The moves of each app's control actor and each tenant's platform log**: the control and platform machines decide
//!   those, not an app's step, so none is run again. Their rows are held in place and at their positions as any log's
//!   are.
//! - **What a checkpoint took out before a look read it** (a record actor's, S-LOG-10; t-v2-actor-db-cap): a node's walk
//!   that reads a record actor's log starting past the rows it folded (first past 0, at its checkpoint, or again after
//!   its rows were not those it walked, as after a restore) has not the records the rows taken out leave, so it holds
//!   the rows in place and at their positions and runs none of that log's moves again on that node from then on; each
//!   is counted by name, unless another node's walk that folded the rows before it judged it. A fire whose arming is
//!   before its log's first row, and a refusal whose position only such a log shows, are counted by name too. A row
//!   committed and taken out between two looks, which no look shows, is neither judged nor counted, as the known gap
//!   below says.
//! - **Rows across a change of holder**: a node that does not hold an actor at some look, or whose disk a fault
//!   changed, is not held to the rows it showed before, since a restore may leave out a tail no one was answered for
//!   (S-COMMIT-03): rows that are not those it walked are walked again from the first. Two looks with one node holding
//!   the actor at each look between them are compared.
//!
//! While the run goes on it reads, after each transition, each node's log of each actor a commit or a restore of that
//! transition changed, from that node as it serves it (decision 208: `Seen::shown`, `Unread::look_at`), and at the
//! run's end every log a node serves; which node holds each log is read at every look, so a log one holder held at
//! every look between two reads of it is held to the rows it showed at the first. A log a look can't read is deferred,
//! never skipped (scenarios/suite/unread.rs), as is every log of a node whose disk a fault changed where it lay, which
//! shows nothing of what a commit left: read again at every later look and judged at the first that reads it, and one
//! still unread at the run's end breaks this. Known gap: a row written and gone again between two reads of its log, or
//! taken before any look reads it, is never seen.
//!
//! A look carries each node's log of each actor as it last walked it: its rows, its commits and the records they leave,
//! so a later look whose rows start with those same rows walks only the new ones. Each request the client sent is read
//! once. Its state is in a `RefCell`, taken with `try_borrow_mut`, and a look that finds it in use fails closed.
//!
//! It names no SPEC promise in `covers`: S-LOG-01's route is proven, so only checks/49-log-checked-at-its-position can
//! meet its row, and that check is what S-LOG-01's plants name.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use super::inv_no_gap::view_starts_at;
use super::invariant::{
    Broken, Invariant, LogUnread, Observed, Seen, Sees, Snapshot, SpecId, checkpoints_and_waits, decoded_row,
};
use super::unread::Unread;
use temper_ir::kinds::App;
use temper_ir::kinds::action::Action;
use temper_ir::kinds::principal::Cause;
use temper_ir::values::{OpaqueId, Time, Value};
use temper_kernel::Row;
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::index::is_index_actor;
use temper_kernel::commit::{
    CommitKey, CommitRecord, MoveReply, MoveRequest, RefusedFor, WrittenRecord, fire_key, move_of,
};
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::scope::{RunningScope, mint_running};
use temper_sim::Event;
use temper_step::{ActorRecords, Moved, Planned, StepOutcome, TransitionTable, step};

#[derive(Debug, Default)]
pub struct CheckedAtItsPosition {
    unread: Unread,
    state: RefCell<Walks>,
}

/// What the looks so far carry to the next.
#[derive(Debug, Default)]
struct Walks {
    /// Each node's log of each actor as the last look that read it walked it.
    walked: BTreeMap<(u64, String), Walk>,
    /// How many of the client's finished asks have been read for their moves: what it heard is only ever added to.
    heard_read: usize,
    /// Each move the client sent, by the actor it asked and the key it was sent under: each other move under one key
    /// once.
    sent: BTreeMap<(String, String), Vec<MoveRequest>>,
    /// The table of each bundle a commit named, by its hash.
    tables: BTreeMap<String, TransitionTable>,
    /// What became of each commit of a move judged or counted, by its actor and position: the first that walk found.
    judged: BTreeMap<(String, u64), (Cause, Verdict)>,
    /// Each row a holder showed again unmoved at a later look, by its actor and position.
    kept: BTreeSet<(String, u64)>,
    /// How many of the client's finished asks have been read for a refusal.
    answers_read: usize,
    /// Each refusal the client heard that says what the records at its position were, not yet judged: no log a look
    /// walked showed its position.
    told: Vec<Told>,
    /// How many refusals were judged at their position, and how many were counted, by why.
    refusals: BTreeMap<String, u64>,
    /// Each actor whose log the bucket held at the first look, as an upgraded cluster's does (scenarios/upgrade), until a
    /// commit of it under a key the client sent: what its log held before is the release before's to have decided.
    left_before: BTreeSet<String>,
}

/// A request the client heard refused for a reason only the step gives, with the position its reply says it was decided
/// on.
#[derive(Debug)]
struct Told {
    actor: String,
    request: MoveRequest,
    reason: RefusedFor,
    at: u64,
}

/// How a refusal judged at its position is counted.
const REFUSAL_JUDGED: &str = "judged";
/// How a refusal is counted, not judged, when the only logs that show its position start past 0, at a checkpoint that
/// took out rows its records need (S-LOG-10, t-v2-actor-db-cap).
const REFUSED_PAST_START: &str = "a refusal at a position whose log a checkpoint took out the rows before";
/// A fire counted, not run again, as its arming is before its log's first row, taken out behind a checkpoint.
const ARMED_BEFORE: &str = "a fire whose arming a checkpoint took out";

/// One node's log of one actor, as a look walked it.
#[derive(Debug, Default)]
struct Walk {
    /// Each row as the node served it, a key and a value, as `temper_kernel::Row` is, spelled out: checks/dst-guards
    /// reads a type the end look holds by its last name, and inv_policy.rs has a `Row` of its own.
    rows: Vec<(Vec<u8>, Vec<u8>)>,
    commits: Vec<CommitRecord>,
    /// The records its rows leave, as the fold here stores them.
    records: ActorRecords,
    /// Whether that node held the actor at the look that last walked these rows, and at every look since.
    held: bool,
    /// How many of its rows are counted as shown again in place.
    kept: usize,
    /// The position past the last row its records fold, 0 before any: a log that now starts past it was taken out
    /// behind rows this walk never folded. Added for t-v2-actor-db-cap.
    next: u64,
    /// Whether its records miss rows before its first, as a walk that first read a log past 0 at its checkpoint does:
    /// its moves are counted, not run again ([`UNFOLDED`]). Added for t-v2-actor-db-cap.
    unfolded: bool,
}

/// A move counted, not run again, as its walk's records miss rows before it that a checkpoint took out.
const UNFOLDED: &str = "a move whose rows before it a checkpoint took out before this node's walk folded them";

/// What became of one commit of a move. It holds owned text, as what the look after the quiet phase holds takes no
/// reference (checks/60-no-phase-without-faults).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Verdict {
    /// The step at its position made it, as its commit holds.
    Made,
    /// The step at its position refused it, for the reason its commit holds.
    Refused,
    /// Its commit is refused for something the kernel decides outside the step, named.
    Outside(String),
    /// It was not run, for the reason named.
    Counted(String),
}

/// A commit not run again, for this.
fn not_run(why: &str) -> Verdict {
    Verdict::Counted(why.to_owned())
}

/// A commit refused for this, which the kernel decides outside the step.
fn beside_the_step(why: &str) -> Verdict {
    Verdict::Outside(why.to_owned())
}

impl Invariant for CheckedAtItsPosition {
    /// The name a storm's failure line gives its break, by which checks/49-log-checked-at-its-position is to read it.
    fn name(&self) -> &'static str {
        "every_move_checked_at_its_position"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn saw(&self, new: &Seen<'_>, now: &Observed<'_>) -> Result<(), Broken> {
        self.look(Some(new), now)
    }
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn left_before(&self, actors: &BTreeSet<String>) {
        if let Ok(mut state) = self.state.try_borrow_mut() {
            state.left_before.clone_from(actors);
        }
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(None, seen)?;
        self.unread.none_left().map_err(|what| self.broken(what))
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(state) = self.state.try_borrow() else {
            return vec![];
        };
        let (made, refused_fires, _) = state.tally();
        let refusals = state.refusals.get(REFUSAL_JUDGED).copied().unwrap_or_default();
        vec![
            ("requests", made.0.saturating_add(refusals)),
            ("fires", made.1.saturating_add(refused_fires)),
            ("rows a holder showed again in place", len_of(state.kept.len())),
        ]
    }
    fn counted(&self) -> Option<String> {
        let state = self.state.try_borrow().ok()?;
        let (made, refused_fires, mut other) = state.tally();
        for (why, count) in &state.refusals {
            if why.as_str() != REFUSAL_JUDGED {
                other.insert(format!("{why}: refused"), *count);
            }
        }
        let past = state.told.iter().filter(|told| state.past_its_start(told)).count();
        if past > 0 {
            other.insert(REFUSED_PAST_START.to_owned(), len_of(past));
        }
        if state.told.len() > past {
            other.insert(
                "a refusal at a position no look showed".to_owned(),
                len_of(state.told.len().saturating_sub(past)),
            );
        }
        let other: Vec<String> = other.iter().map(|(what, count)| format!("{what}: {count}")).collect();
        Some(format!(
            "{} request(s) and {} fire(s) made at their positions, {refused_fires} fire(s) refused there and {} \
             request(s) heard refused there, and {} row(s) a holder showed again in place; counted, not judged: {}",
            made.0,
            made.1,
            state.refusals.get(REFUSAL_JUDGED).copied().unwrap_or_default(),
            state.kept.len(),
            if other.is_empty() {
                "none".to_owned()
            } else {
                other.join(", ")
            }
        ))
    }
}

impl CheckedAtItsPosition {
    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }

    /// One look: each log a commit or a restore of this transition changed (`new`, decision 208), or at the run's end
    /// each log every node serves, and each kept from an earlier look, walked past what was walked. Which node holds
    /// each log it walked is read at every look, so a log one holder held at every look between two reads of it is held
    /// to the rows it showed at the first.
    fn look(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<(), Broken> {
        let no_look = |_| None;
        let read = match new {
            Some(new) => self.unread.look_at(new, seen, no_look),
            None => self.unread.look(seen, no_look),
        }
        .map_err(|what| self.broken(what))?;
        let mut state = self
            .state
            .try_borrow_mut()
            .map_err(|_| self.broken("this check's state is already in use by another look".to_owned()))?;
        let mut holding: BTreeSet<(u64, String)> = BTreeSet::new();
        for node in seen.nodes() {
            holding.extend(seen.holding(node).into_iter().map(|actor| (node, actor)));
        }
        for (at, walk) in &mut state.walked {
            walk.held &= holding.contains(at);
        }
        for (node, actor, rows) in read {
            let held = holding.contains(&(node, actor.clone()));
            let checkpoints = match checkpoints_beside(seen, (node, &actor), &rows) {
                Ok(checkpoints) => checkpoints,
                Err(LogUnread::Poisoned(why)) => return Err(self.broken(why)),
                Err(LogUnread::Failed(why)) => {
                    self.unread
                        .keep((node, &actor), why)
                        .map_err(|what| self.broken(what))?;
                    continue;
                }
            };
            state
                .walk(seen, (node, &actor), (&rows, &checkpoints), held)
                .map_err(|what| self.broken(what))?;
        }
        state.hear(seen);
        state.judge_told(seen).map_err(|what| self.broken(what))
    }
}

impl Walks {
    /// The commits of a move judged or counted so far: the requests and fires made at their positions, the fires refused
    /// there, and how many of each other verdict, by what it says.
    fn tally(&self) -> ((u64, u64), u64, BTreeMap<String, u64>) {
        let mut made = (0_u64, 0_u64);
        let mut refused_fires = 0_u64;
        let mut other: BTreeMap<String, u64> = BTreeMap::new();
        for (cause, verdict) in self.judged.values() {
            let what = match verdict {
                Verdict::Made if *cause == Cause::Request => {
                    made.0 = made.0.saturating_add(1);
                    continue;
                }
                Verdict::Made if *cause == Cause::TimerFire => {
                    made.1 = made.1.saturating_add(1);
                    continue;
                }
                Verdict::Refused if *cause == Cause::TimerFire => {
                    refused_fires = refused_fires.saturating_add(1);
                    continue;
                }
                Verdict::Made | Verdict::Refused => format!("{cause:?} run"),
                Verdict::Outside(why) | Verdict::Counted(why) => why.clone(),
            };
            let count = other.entry(what).or_default();
            *count = count.saturating_add(1);
        }
        (made, refused_fires, other)
    }

    /// This node's log of this actor as it reads now: what was walked of it still in place while one holder held it,
    /// and each row past that judged at its position.
    fn walk(
        &mut self,
        seen: &dyn Sees,
        (node, actor): (u64, &str),
        (rows, checkpoints): (&[Row], &[Vec<u8>]),
        held: bool,
    ) -> Result<(), String> {
        let at = (node, actor.to_owned());
        let mut walk = self.walked.remove(&at).unwrap_or_default();
        // An app's index may take out its log before its latest checkpoint, and any other actor before its one
        // checkpoint row (S-LOG-10): the rows the walk showed before the one its log starts at now went by that rule,
        // not moved, and the rows left are judged from there.
        let start = log_starts_at(node, actor, rows, checkpoints)?;
        let taken_out = walk.commits.iter().take_while(|commit| commit.position < start).count();
        walk.rows.drain(..taken_out);
        walk.commits.drain(..taken_out);
        walk.kept = walk.kept.saturating_sub(taken_out);
        let unmoved = walk.rows.len() <= rows.len() && walk.rows.iter().zip(rows).all(|(was, now)| was == now);
        if !unmoved && walk.held && held {
            return Err(moved_or_vanished((node, actor), &walk, rows));
        }
        if unmoved && walk.held && held {
            let shown_again = walk.commits.get(walk.kept..).unwrap_or_default();
            self.kept
                .extend(shown_again.iter().map(|commit| (actor.to_owned(), commit.position)));
            walk.kept = walk.commits.len();
        }
        if !unmoved {
            walk = Walk::default();
        }
        // A record actor's log that now starts past the rows this walk folded was taken out behind rows it never
        // folded: its records miss them, so from here it runs no move again (t-v2-actor-db-cap). An index's walk is
        // as it was.
        if start > walk.next && !is_index_actor(mint_running(actor).ok().as_ref()) {
            walk.records = ActorRecords::default();
            walk.next = start;
            walk.unfolded = true;
        }
        // What it walks now, it shows at this look: a holder's from here on, if this node holds it now.
        walk.held = held;
        for (index, row) in rows.iter().enumerate().skip(walk.rows.len()) {
            let commit = decoded_row(node, actor, &row.1)?;
            if u64::try_from(index).ok().and_then(|index| index.checked_add(start)) != Some(commit.position) {
                return Err(format!(
                    "{actor} on node {node}: row {index} of its log, which starts at {start}, holds the commit at \
                     position {}",
                    commit.position
                ));
            }
            if let Some(cause) = commit.cause.of_move().filter(|_| is_an_apps_actor(actor)) {
                let verdict = if walk.unfolded {
                    Ok(not_run(UNFOLDED))
                } else {
                    self.judged_one(seen, actor, (&walk, &commit), cause)
                };
                let verdict = verdict.map_err(|why| {
                    let what = if cause == Cause::TimerFire {
                        "a fire"
                    } else {
                        "a request"
                    };
                    format!(
                        "{what} not decided at its position: {actor} on node {node}, {} at position {}: {why}",
                        commit.action.as_str(),
                        commit.position
                    )
                })?;
                // The first verdict a walk found stands, but one counted for a walk's missing fold, which a walk that
                // folded the rows before it replaces with its own (t-v2-actor-db-cap).
                let judged = self
                    .judged
                    .entry((actor.to_owned(), commit.position))
                    .or_insert((cause, verdict.clone()));
                if judged.1 == not_run(UNFOLDED) {
                    *judged = (cause, verdict);
                }
            }
            for written in &commit.written {
                let records = core::mem::take(&mut walk.records);
                walk.records = records.with_stored(&written.record, &written.id, written.fields.clone());
            }
            walk.next = commit.position.saturating_add(1);
            walk.commits.push(commit);
            walk.rows.push(row.clone());
        }
        self.walked.insert(at, walk);
        Ok(())
    }

    /// What becomes of this commit of a move, on the records the rows before it leave: the move it was, run again by
    /// the one step there.
    fn judged_one(
        &mut self,
        seen: &dyn Sees,
        actor: &str,
        (walk, commit): (&Walk, &CommitRecord),
        cause: Cause,
    ) -> Result<Verdict, String> {
        let Some(app) = seen.app_of(&commit.bundle) else {
            return Err(format!(
                "its commit names the bundle {:?}, which is none the storm loaded",
                commit.bundle
            ));
        };
        let asked = match cause {
            Cause::Request => {
                if let Some(reason) = &commit.refused {
                    return Err(format!(
                        "its commit holds the refusal {reason:?}, and a refused request commits nothing"
                    ));
                }
                if self.decided_before(seen, actor, commit) {
                    return Ok(not_run("a request the release before decided"));
                }
                self.requests_of(seen, actor, commit)?
            }
            Cause::TimerFire if armed_before(&walk.commits, commit) => return Ok(not_run(ARMED_BEFORE)),
            Cause::TimerFire => match self.fire_of(seen, actor, &walk.commits, commit)? {
                Some(fire) => vec![fire],
                None => return Ok(not_run("a fire whose arming move's record this can't name")),
            },
            Cause::IntentDelivery => return Ok(not_run("an intent's delivery")),
            Cause::Message => return Ok(not_run("a message")),
            Cause::ModuleAnswer => return Ok(not_run("a module's answer")),
            Cause::EffectAnswer => return Ok(not_run("an effect's answer")),
        };
        let table = self
            .tables
            .entry(commit.bundle.clone())
            .or_insert_with(|| TransitionTable::new(app.clone()));
        let mut first = None;
        for request in &asked {
            match decided_at(table, (request, cause), commit, &walk.records) {
                Ok(verdict) => return Ok(verdict),
                Err(why) => {
                    first.get_or_insert(why);
                }
            }
        }
        Err(first.unwrap_or_else(|| "no move to run".to_owned()))
    }

    /// Whether this request's commit is the release before's: of an actor whose log the bucket held at the first look,
    /// under a key the client sent no move of it under, and before any commit of it under a key it did.
    fn decided_before(&mut self, seen: &dyn Sees, actor: &str, commit: &CommitRecord) -> bool {
        let CommitKey::Caller(key) = &commit.key else {
            return false;
        };
        self.read_asks(seen);
        if self.sent.contains_key(&(actor.to_owned(), key.clone())) {
            self.left_before.remove(actor);
            return false;
        }
        self.left_before.contains(actor)
    }

    /// Each move the client sent of this actor under this request's commit's key, with its action and principal.
    fn requests_of(&mut self, seen: &dyn Sees, actor: &str, commit: &CommitRecord) -> Result<Vec<MoveRequest>, String> {
        let CommitKey::Caller(key) = &commit.key else {
            return Err(format!(
                "its commit keeps the key {:?}, which is no caller's",
                commit.key
            ));
        };
        // Every ask read first, whatever it found before: a key asked again with other input, as the storm's key-again
        // step asks one whose first ask never committed, adds a move a commit under it may run (DST-FINDINGS 245).
        self.read_asks(seen);
        let at = (actor.to_owned(), key.clone());
        let alike = |request: &&MoveRequest| request.action == commit.action && request.principal == commit.principal;
        let found: Vec<MoveRequest> = self
            .sent
            .get(&at)
            .into_iter()
            .flatten()
            .filter(alike)
            .cloned()
            .collect();
        if found.is_empty() {
            return Err(format!(
                "no move the client sent of it under the key {key:?} has its action and principal, so it can't be run \
                 again"
            ));
        }
        Ok(found)
    }

    /// The moves among the client's asks not read before, kept by their actor and key: each finished ask once, as what
    /// the client heard is only ever added to (`HeardLog`), and each ask still in flight, a few at most, again.
    fn read_asks(&mut self, seen: &dyn Sees) {
        let heard = seen.heard();
        let finished = heard.get(self.heard_read..).unwrap_or_default();
        for one in finished.iter().chain(seen.asking()) {
            let Some(request) = super::storm::move_of(&one.body) else {
                continue;
            };
            let under = self.sent.entry((one.actor.clone(), request.key.clone())).or_default();
            if !under.contains(&request) {
                under.push(request);
            }
        }
        self.heard_read = heard.len();
    }

    /// Each of the client's asks finished since the last look that it heard refused: one for a reason only the step
    /// gives, kept to judge at its position, and any other counted.
    fn hear(&mut self, seen: &dyn Sees) {
        let heard = seen.heard();
        for one in heard.get(self.answers_read..).unwrap_or_default() {
            let (Some(Event::Answered { reply, .. }), Some(request)) = (&one.ended, super::storm::move_of(&one.body))
            else {
                continue;
            };
            let Ok((MoveReply::Refused { reason }, at)) = MoveReply::reflecting(reply) else {
                continue;
            };
            if !is_an_apps_actor(&one.actor) {
                continue;
            }
            let counted = match (says_what_its_position_held(&reason), at) {
                (true, Some(at)) => {
                    self.told.push(Told {
                        actor: one.actor.clone(),
                        request,
                        reason,
                        at,
                    });
                    continue;
                }
                (true, None) => "a refusal whose reply names no position",
                (false, _) => "a refusal the kernel decides outside the step",
            };
            let count = self.refusals.entry(counted.to_owned()).or_default();
            *count = count.saturating_add(1);
        }
        self.answers_read = heard.len();
    }

    /// Each refusal kept whose position some node's log a look walked shows, judged there by the one step; the rest
    /// kept for a later look.
    fn judge_told(&mut self, seen: &dyn Sees) -> Result<(), String> {
        let mut left = Vec::new();
        for told in core::mem::take(&mut self.told) {
            // The log of the node that holds the actor now, if it shows the position, else any node's that shows it.
            // Only a walk whose rows start at position 0 has every row before it to rebuild its records from: a
            // refusal only a log past 0, at a checkpoint (S-LOG-10), shows is kept, and counted by name at the report
            // if no such walk shows it by then (`past_its_start`, t-v2-actor-db-cap).
            let upto = usize::try_from(told.at).ok().and_then(|at| at.checked_add(1));
            let from_0 = |walk: &Walk| walk.commits.first().is_some_and(|first| first.position == 0) && !walk.unfolded;
            let showing = |held: bool| {
                self.walked.iter().find_map(|((node, actor), walk)| {
                    let rows = walk.commits.get(..upto?).filter(|_| from_0(walk))?;
                    (*actor == told.actor && walk.held == held).then_some((*node, rows))
                })
            };
            let shown = showing(true).or_else(|| showing(false));
            let Some((node, rows)) = shown else {
                left.push(told);
                continue;
            };
            let Some(last) = rows.last() else {
                left.push(told);
                continue;
            };
            let Some(app) = seen.app_of(&last.bundle) else {
                return Err(format!(
                    "{} on node {node}: the commit at position {} names the bundle {:?}, which is none the storm \
                     loaded",
                    told.actor, told.at, last.bundle
                ));
            };
            let mut records = ActorRecords::new();
            for written in rows.iter().flat_map(|commit| &commit.written) {
                records = records.with_stored(&written.record, &written.id, written.fields.clone());
            }
            let table = self
                .tables
                .entry(last.bundle.clone())
                .or_insert_with(|| TransitionTable::new(app.clone()));
            let judged = refused_at(table, &told, &last.commit_time, &records).map_err(|why| {
                format!(
                    "a request not decided at its position: {} on node {node}, {} heard refused at position {}: {why}",
                    told.actor,
                    told.request.action.as_str(),
                    told.at
                )
            })?;
            let count = self.refusals.entry(judged.to_owned()).or_default();
            *count = count.saturating_add(1);
        }
        self.told = left;
        Ok(())
    }

    /// Whether a log a look walked shows this refusal's position only past its start, at a checkpoint that took out
    /// the rows its records need (S-LOG-10): counted by name, not as one no look showed. Added for t-v2-actor-db-cap.
    fn past_its_start(&self, told: &Told) -> bool {
        self.walked.iter().any(|((_, actor), walk)| {
            *actor == told.actor
                && walk.commits.first().is_some_and(|first| first.position > 0)
                && walk.commits.last().is_some_and(|last| last.position >= told.at)
        })
    }

    /// The move this fire's arming stored for it, as the machine's `fire_of` builds it, or `None` if the record of the
    /// move that armed it can't be named.
    fn fire_of(
        &mut self,
        seen: &dyn Sees,
        actor: &str,
        before: &[CommitRecord],
        commit: &CommitRecord,
    ) -> Result<Option<MoveRequest>, String> {
        let (Some(timer), Some(armed_at)) = (&commit.fired, commit.caused_by) else {
            return Err("its commit names no arming it fired".to_owned());
        };
        let Some(arming) = at_position(before, armed_at) else {
            return Err(format!(
                "the arming it names, at position {armed_at}, is not among the rows before it"
            ));
        };
        let Some(declared) = seen.app_of(&arming.bundle).and_then(|app| app.timer(timer)) else {
            return Err(format!(
                "the bundle its arming at position {armed_at} ran under declares no timer {}",
                timer.as_str()
            ));
        };
        if declared.fires != commit.action {
            return Err(format!(
                "its timer {} fires {}",
                timer.as_str(),
                declared.fires.as_str()
            ));
        }
        let armed = arming.follow_ons.iter().rev().find_map(|one| {
            if let Planned::ArmTimer {
                timer: named, input, ..
            } = one
                && named == timer
            {
                Some(input)
            } else {
                None
            }
        });
        let Some(input) = armed else {
            return Err(format!(
                "the commit at position {armed_at}, which it names as its arming, arms no {}",
                timer.as_str()
            ));
        };
        let Some(record) = self.record_of(seen, actor, before, armed_at) else {
            return Ok(None);
        };
        Ok(Some(MoveRequest {
            set: declared.record.clone(),
            action: declared.fires.clone(),
            record,
            input: input
                .iter()
                .map(|(key, value)| (String::from(key.as_str()), value.clone()))
                .collect(),
            principal: arming.principal.clone(),
            key: fire_key(armed_at, timer),
            trace_context: Vec::new(),
            platform_positions: Vec::new(),
            stored_bytes: None,
            only_roles: None,
            standing: CauseStanding::MayChangeApps,
            asked: None,
        }))
    }

    /// The record the move at this position of this log moved: a request's, or a fire's, which is its arming move's.
    fn record_of(&mut self, seen: &dyn Sees, actor: &str, log: &[CommitRecord], position: u64) -> Option<OpaqueId> {
        let mut at = position;
        loop {
            let commit = at_position(log, at)?;
            match commit.cause.of_move()? {
                Cause::Request => {
                    let found = self.requests_of(seen, actor, commit).ok()?;
                    let record = found.first()?.record.clone();
                    return found.iter().all(|one| one.record == record).then_some(record);
                }
                Cause::TimerFire => at = commit.caused_by.filter(|armed| *armed < at)?,
                Cause::IntentDelivery | Cause::Message | Cause::ModuleAnswer | Cause::EffectAnswer => return None,
            }
        }
    }
}

/// What this move comes to at this commit's position: its move built by production's `move_of` at the commit's time,
/// and the one step run on the records the rows before it leave, held to what its commit holds.
fn decided_at(
    table: &TransitionTable,
    (request, cause): (&MoveRequest, Cause),
    commit: &CommitRecord,
    before: &ActorRecords,
) -> Result<Verdict, String> {
    let app = table.app();
    let Some(declared) = app.action(&request.set, &request.action) else {
        return match &commit.refused {
            Some(RefusedFor::UndeclaredAction) => Ok(Verdict::Refused),
            Some(_) | None => Err(format!(
                "its bundle declares no {} of {}, and its commit holds {}",
                request.action.as_str(),
                request.set.as_str(),
                held(commit)
            )),
        };
    };
    let one = match move_of(app, request, declared, cause, &commit.commit_time) {
        Ok(one) => one,
        Err(why) => {
            return match &commit.refused {
                Some(RefusedFor::BadInput { .. }) => Ok(Verdict::Refused),
                Some(_) | None => Err(format!(
                    "at its position its schema refuses its input ({why:?}), and its commit holds {}",
                    held(commit)
                )),
            };
        }
    };
    if lacks_a_started_field(app, declared, before, request) {
        return Ok(not_run(
            "a move on a record that lacks a field its bundle starts with a value",
        ));
    }
    let outcome = step(table, before, &one);
    match (&outcome, &commit.refused) {
        (StepOutcome::Applied(moved), None) => made_as_held(moved, commit),
        (StepOutcome::Refused(refused), None) => Err(format!(
            "at its position the step refuses it for {:?}, and its commit holds it as made",
            refused.refusal
        )),
        (StepOutcome::Refused(refused), Some(reason)) if RefusedFor::from(refused.refusal.clone()) == *reason => {
            Ok(Verdict::Refused)
        }
        (StepOutcome::Applied(_) | StepOutcome::Refused(_), Some(reason)) => {
            refused_beside_the_step(&outcome, reason, (before, declared, request))
        }
    }
}

/// A move the step made at its position, held to what its commit holds: the same records written, and the same
/// follow-ons planned, in order, with only the give-ups of a unique key it changed after them.
fn made_as_held(moved: &Moved, commit: &CommitRecord) -> Result<Verdict, String> {
    let wrote = what_it_wrote(moved);
    if wrote != commit.written {
        return Err(format!(
            "at its position the step writes {wrote:?}, and its commit holds {:?}",
            commit.written
        ));
    }
    let planned = moved.follow_ons();
    let (same, after) = commit
        .follow_ons
        .split_at_checked(planned.len())
        .unwrap_or((commit.follow_ons.as_slice(), &[]));
    let gives_up = |one: &Planned<Value>| matches!(one, Planned::GiveUp { .. });
    if same != planned || !after.iter().all(gives_up) {
        return Err(format!(
            "at its position the step plans {planned:?}, and its commit holds {:?}",
            commit.follow_ons
        ));
    }
    Ok(Verdict::Made)
}

/// A commit refused for another reason than the step's own at its position: one the kernel decides outside the step is
/// counted, and one only the step gives, or one the rows before it say can't hold, breaks it.
fn refused_beside_the_step(
    outcome: &StepOutcome,
    reason: &RefusedFor,
    (before, declared, request): (&ActorRecords, &Action, &MoveRequest),
) -> Result<Verdict, String> {
    let step_said = || match outcome {
        StepOutcome::Applied(moved) => format!("makes it, writing {:?}", what_it_wrote(moved)),
        StepOutcome::Refused(refused) => format!("refuses it for {:?}", refused.refusal),
    };
    let made = matches!(outcome, StepOutcome::Applied(_));
    match reason {
        RefusedFor::RecordExists
        | RefusedFor::WrongStatus
        | RefusedFor::Guard { .. }
        | RefusedFor::NoSuchChild { .. }
        | RefusedFor::ChildExists { .. }
        | RefusedFor::RuleBroken { .. }
        | RefusedFor::RuleUnreadable { .. }
        | RefusedFor::CouldNotRun { .. } => Err(format!(
            "its commit says it was refused for {reason:?}, which only the step refuses for, and at its position the \
             step {}",
            step_said()
        )),
        RefusedFor::UndeclaredAction => Err(format!(
            "its commit says it is no action of its bundle, and its bundle declares it; at its position the step {}",
            step_said()
        )),
        RefusedFor::BadInput { .. } => Err(format!(
            "its commit says its input was refused, and at its position its schema takes it and the step {}",
            step_said()
        )),
        RefusedFor::NoSuchRecord if before.record(&declared.record, &request.record).is_some() => Err(format!(
            "its commit says there is no such record, and the rows before it hold {} {}; at its position the step {}",
            declared.record.as_str(),
            request.record,
            step_said()
        )),
        RefusedFor::NoSuchRecord => Ok(beside_the_step("refused for a record its actor may not hold")),
        RefusedFor::ChildOfAnother { .. }
        | RefusedFor::KeyHeld { .. }
        | RefusedFor::NeedsClaims { .. }
        | RefusedFor::EffectCannotApply { .. }
            if made =>
        {
            Ok(beside_the_step(
                "refused past its step for a key, a claim, a child of another's or a timer",
            ))
        }
        RefusedFor::ChildOfAnother { .. }
        | RefusedFor::KeyHeld { .. }
        | RefusedFor::NeedsClaims { .. }
        | RefusedFor::EffectCannotApply { .. } => Err(format!(
            "its commit says it was refused for {reason:?}, past a step that made it, and at its position the step {}",
            step_said()
        )),
        RefusedFor::PolicyRefused | RefusedFor::EngineError { .. } => Ok(beside_the_step("refused by the policy")),
        RefusedFor::InvalidId
        | RefusedFor::DispatchTransient
        | RefusedFor::NoKey
        | RefusedFor::KeyConflict
        | RefusedFor::RecordMoved
        | RefusedFor::AppHeld => Err(format!(
            "its commit says it was refused for {reason:?}, which only a caller's request is refused for, and a \
             refused request commits nothing"
        )),
    }
}

/// Whether a refusal for this says what the records at its position were: one only the step refuses for, or no such
/// record, which the kernel's may-hold rule gives beside the step only for a record its actor's rows don't hold.
const fn says_what_its_position_held(reason: &RefusedFor) -> bool {
    match reason {
        RefusedFor::RecordExists
        | RefusedFor::WrongStatus
        | RefusedFor::Guard { .. }
        | RefusedFor::NoSuchChild { .. }
        | RefusedFor::ChildExists { .. }
        | RefusedFor::RuleBroken { .. }
        | RefusedFor::RuleUnreadable { .. }
        | RefusedFor::CouldNotRun { .. }
        | RefusedFor::NoSuchRecord => true,
        RefusedFor::UndeclaredAction
        | RefusedFor::InvalidId
        | RefusedFor::BadInput { .. }
        | RefusedFor::ChildOfAnother { .. }
        | RefusedFor::EffectCannotApply { .. }
        | RefusedFor::NeedsClaims { .. }
        | RefusedFor::KeyHeld { .. }
        | RefusedFor::DispatchTransient
        | RefusedFor::PolicyRefused
        | RefusedFor::EngineError { .. }
        | RefusedFor::NoKey
        | RefusedFor::KeyConflict
        | RefusedFor::RecordMoved
        | RefusedFor::AppHeld => false,
    }
}

/// A request heard refused, run again at the position its reply names: the step on the records the rows to there leave
/// must refuse it for the reason heard, and a refusal for no such record must name a position whose rows don't hold it,
/// which the kernel's may-hold rule refuses beside the step. Comes back with how it is counted.
fn refused_at(
    table: &TransitionTable,
    told: &Told,
    now: &Time,
    records: &ActorRecords,
) -> Result<&'static str, String> {
    let (app, request, reason) = (table.app(), &told.request, &told.reason);
    let Some(declared) = app.action(&request.set, &request.action) else {
        return Err(format!(
            "its reply says refused for {reason:?}, and its bundle there declares no {} of {}",
            request.action.as_str(),
            request.set.as_str()
        ));
    };
    if *reason == RefusedFor::NoSuchRecord {
        if records.record(&declared.record, &request.record).is_some() {
            return Err(format!(
                "its reply says there is no such record, and the rows to that position hold {} {}",
                declared.record.as_str(),
                request.record
            ));
        }
        return Ok("refused for a record its actor may not hold");
    }
    let one = move_of(app, request, declared, Cause::Request, now).map_err(|why| {
        format!("its reply says refused for {reason:?}, and there its schema refuses its input first ({why:?})")
    })?;
    if lacks_a_started_field(app, declared, records, request) {
        return Ok("a refusal on a record that lacks a field its bundle starts with a value");
    }
    match step(table, records, &one) {
        StepOutcome::Refused(refused) if RefusedFor::from(refused.refusal.clone()) == *reason => Ok(REFUSAL_JUDGED),
        StepOutcome::Refused(refused) => Err(format!(
            "its reply says refused for {reason:?}, and at that position the step refuses it for {:?}",
            refused.refusal
        )),
        StepOutcome::Applied(moved) => Err(format!(
            "its reply says refused for {reason:?}, and at that position the step makes it, writing {:?}",
            what_it_wrote(&moved)
        )),
    }
}

/// A count as a number of things counted.
fn len_of(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// Whether the record this move names, as the rows before it leave it, lacks a field its bundle declares a starting
/// value for, which production's fold fills and this one does not.
fn lacks_a_started_field(app: &App, declared: &Action, before: &ActorRecords, request: &MoveRequest) -> bool {
    let Some(fields) = before.record(&declared.record, &request.record) else {
        return false;
    };
    let declared_fields = app
        .record(&declared.record)
        .into_iter()
        .flat_map(|record| &record.fields);
    declared_fields
        .filter(|field| field.initial.is_some())
        .any(|field| !fields.contains_key(&field.name))
}

/// What a move left, as a commit holds it: each record it wrote, in the order it wrote them, as its next records hold
/// it.
fn what_it_wrote(moved: &Moved) -> Vec<WrittenRecord> {
    let each = moved.written().iter().filter_map(|(record, id)| {
        let Value::Id { id, .. } = id else {
            return None;
        };
        let fields = moved.next_records().record(record, id)?;
        Some(WrittenRecord {
            record: record.clone(),
            id: id.clone(),
            fields,
        })
    });
    each.collect()
}

/// What a commit holds of its move, said short.
fn held(commit: &CommitRecord) -> String {
    match &commit.refused {
        Some(reason) => format!("it refused for {reason:?}"),
        None => format!("it made, writing {:?}", commit.written),
    }
}

/// The break of a row that moved or went while one node held the actor: the first position whose row changed, or how
/// many rows went.
fn moved_or_vanished((node, actor): (u64, &str), walk: &Walk, rows: &[Row]) -> String {
    let first = walk.rows.iter().zip(rows).position(|(was, now)| was != now);
    let said = |row: &Row| match decoded_row(node, actor, &row.1) {
        Ok(commit) => format!("{} under the key {:?}", commit.action.as_str(), commit.key),
        Err(why) => format!("a row that does not decode ({why})"),
    };
    match first.and_then(|at| Some((walk.rows.get(at)?, rows.get(at)?, walk.commits.get(at)?))) {
        Some((was, now, commit)) => format!(
            "a row moved or vanished once written: {actor} on node {node}, held by that node since an earlier look: \
             position {} held {}, and now holds {}",
            commit.position,
            said(was),
            if was.0 == now.0 {
                said(now)
            } else {
                format!("a row under another key, {:?}", now.0)
            }
        ),
        None => format!(
            "a row moved or vanished once written: {actor} on node {node}, held by that node since an earlier look, \
             showed {} rows, and its log now holds {}",
            walk.rows.len(),
            rows.len()
        ),
    }
}

/// Where this node's log of this actor starts: an app's index's at its latest checkpoint, if it starts there
/// (`a_log_has_no_gap` judges it does); any other actor's at its first row's position P when `checkpoints`, the keys of
/// the checkpoint rows its node holds beside it, are `checkpoint/P` alone (S-LOG-10, t-v2-actor-db-cap); and every other
/// log at 0.
fn log_starts_at(node: u64, actor: &str, rows: &[Row], checkpoints: &[Vec<u8>]) -> Result<u64, String> {
    let (Some(first), Some(last)) = (rows.first(), rows.last()) else {
        return Ok(0);
    };
    let ends = [decoded_row(node, actor, &first.1)?, decoded_row(node, actor, &last.1)?];
    Ok(view_starts_at(actor, &ends, checkpoints).unwrap_or(0))
}

/// The keys of the checkpoint rows this node holds beside a log whose first row is past 0, of an actor that is no app's
/// index (`Sees::checkpoints`), and none to read for any other log; how the read failed if it failed. A first row that
/// does not decode reads none: the walk names it. Added for t-v2-actor-db-cap.
fn checkpoints_beside(seen: &dyn Sees, (node, actor): (u64, &str), rows: &[Row]) -> Result<Vec<Vec<u8>>, LogUnread> {
    let past_0 = rows
        .first()
        .and_then(|first| decoded_row(node, actor, &first.1).ok())
        .is_some_and(|first| first.position != 0);
    if !past_0 || is_index_actor(mint_running(actor).ok().as_ref()) {
        return Ok(vec![]);
    }
    Ok(checkpoints_and_waits(seen, (node, actor))?.unwrap_or_default())
}

/// The commit at this position of these rows, which run on one after another from the first's position: a log that
/// starts past 0, at a checkpoint (S-LOG-10), holds row `i` at the first's position plus `i`. Added for
/// t-v2-actor-db-cap.
fn at_position(rows: &[CommitRecord], position: u64) -> Option<&CommitRecord> {
    let first = rows.first()?.position;
    let at = rows.get(usize::try_from(position.checked_sub(first)?).ok()?)?;
    (at.position == position).then_some(at)
}

/// Whether this fire's arming is before these rows' first, taken out behind a checkpoint: the move it armed can't be
/// read, so the fire is counted ([`ARMED_BEFORE`]). Rows that start at 0 have none before them. Added for
/// t-v2-actor-db-cap.
fn armed_before(rows: &[CommitRecord], fire: &CommitRecord) -> bool {
    let first = rows.first().map_or(fire.position, |first| first.position);
    fire.caused_by.is_some_and(|armed| armed < first)
}

/// Whether this runtime name is an app's actor, not its control actor nor a tenant's platform log: the actors an app's
/// step decides.
fn is_an_apps_actor(actor: &str) -> bool {
    let Ok(RunningScope::Actor(scope)) = mint_running(actor) else {
        return false;
    };
    actor != format!("{}{CONTROL_ACTOR}", scope.app().app_key_prefix())
}
