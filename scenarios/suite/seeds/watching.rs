//! The checks a run of any loaded app holds, on every transition, inside each node. They read what they compare from
//! the run itself: what was sent from each call, and what a commit is from a log. Each commit a node's log shows must
//! be what the app's production authorizer says first and then the one step and that authorizer say of that move on the records
//! before it, asked by the kernel's own `asked_first`, so nothing here reads a statement or a record's absence; the app's own rules,
//! read off its table, must hold of what it leaves; every commit an answer named must be in every later restore; and
//! a repeat must get its first receipt. A refusal is held to them too, on the records the reply says it was decided
//! on, unless what decides it reads the clock, whose reading on that holder no one here can know, or the authorizer decided
//! it on rows a guard reads before it runs, which the step doesn't ask about.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::App;
use temper_ir::kinds::action::{ImportedTime, Sources};
use temper_ir::kinds::policy::What;
use temper_ir::kinds::principal::Cause;
use temper_ir::schema::{CheckedInput, InputRefusal, InputRefusalReason, InputSource, ServerSource, ServerValues};
use temper_ir::values::{Name, OpaqueId, Time, Value};
use temper_kernel::commit::index::{INDEX_ACTOR, entries_of, is_index_actor};
use temper_kernel::commit::{
    CommitCause, CommitKey, CommitRecord, KernelCause, MoveReply, MoveRequest, RefusedFor, asked_first,
};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::policy::PolicyAnswer;
use temper_kernel::read::UnderPolicy;
use temper_kernel::scope::mint_running;
use temper_policy::CedarAuthorizers;
use temper_sim::conformance::app_scope_of;
use temper_sim::{Event, NodeView, Scenario, World};
use temper_step::authorized::{AuthorizedMove, NotAuthorized, authorize};
use temper_step::interpret::Tables;
use temper_step::one_move::{rule_reads_true, step_rule_reads_true};
use temper_step::rule_checks::CheckOver;
use temper_step::{ActorRecords, Move, Moved, Planned, StepOutcome, TransitionTable, step};

use super::table_workload::Seen as RecordsSeen;

/// How a commit's actor read before it, as far as a check on that commit needs.
#[derive(Default, Clone)]
struct Fold {
    records: ActorRecords,
    tables: Tables<Value>,
    last_time: Option<Time>,
    /// What each commit of this log is and what it moved, by its position.
    commits: BTreeMap<u64, (CommitRecord, Option<OpaqueId>)>,
}

impl Fold {
    fn take(&mut self, commit: &CommitRecord, moved: Option<OpaqueId>) {
        for written in &commit.written {
            self.records =
                std::mem::take(&mut self.records).with_stored(&written.record, &written.id, written.fields.clone());
            let table = self
                .tables
                .entry(written.record.clone())
                .or_insert_with(|| Value::Map(Default::default()));
            if let Value::Map(rows) = table {
                let id = Value::Id {
                    record: written.record.clone(),
                    id: written.id.clone(),
                };
                rows.insert(id, Value::Record(written.fields.clone().into()));
            }
        }
        self.last_time = Some(commit.commit_time.clone());
        self.commits.insert(commit.position, (commit.clone(), moved));
    }
}

/// A log's records at one position, and its last commit time.
type ReadAs = (ActorRecords, Option<Time>);

/// A log's fold before a position, the digest of its rows to there and the caller keys they hold (`replayed`). Added
/// for t-v2-actor-db-cap.
type Replayed = (Fold, u64, BTreeSet<String>);

/// What every key of a record actor's checkpoint row starts with, its position following as a log key's does (S-LOG-10):
/// the kernel's `read_models::CHECKPOINT_PREFIX`, spelled here as the suite's `invariant::CHECKPOINT_ROWS` is, so this
/// compiles on a kernel that keeps no checkpoint yet, where no row is under it. Added for t-v2-actor-db-cap: a record
/// actor's log may start past 0 at its one checkpoint.
const CHECKPOINT_ROWS: &[u8] = b"checkpoint/";

/// The key a record actor's checkpoint at this position is under: [`CHECKPOINT_ROWS`] and the position's digits as
/// production's `log_key` writes them. Added for t-v2-actor-db-cap, as `CHECKPOINT_ROWS` is.
fn checkpoint_key(position: u64) -> Vec<u8> {
    let mut key = CHECKPOINT_ROWS.to_vec();
    key.extend_from_slice(log_key(position).get(LOG_PREFIX.len()..).unwrap_or_default());
    key
}

/// A commit compared already, as a log showed it: its position, the digest of its log before it, the commit and the
/// record it moved, the nodes that showed it there, and the order it was first shown in. A log that starts past 0 at its
/// checkpoint is folded from these, never judged again (S-LOG-10). Added for t-v2-actor-db-cap.
#[derive(Debug)]
struct Compared {
    position: u64,
    before: u64,
    commit: CommitRecord,
    moved: Option<OpaqueId>,
    shown_on: BTreeSet<u64>,
    order: usize,
}

/// A refusal waiting for the records it was decided on to be read.
#[derive(Debug)]
struct RefusalToCompare {
    actor: String,
    asked: MoveRequest,
    reason: RefusedFor,
    decided_on: Option<u64>,
}

/// What a run came to, for each scenario to judge.
#[derive(Debug, Default)]
pub struct Seen {
    /// Every commit a log has shown, each compared with the step.
    pub commits: u64,
    pub answered_applied: u64,
    pub answered_replayed: u64,
    pub answered_refused: u64,
    pub not_answered: u64,
    pub fires: u64,
    pub give_ups: u64,
    /// Commits of what a follow-on delivered, which have no request to compare.
    pub delivered: u64,
    pub refusals_compared: u64,
    pub refusals_by_rules: u64,
    pub restores_checked: u64,
    pub why_not: BTreeMap<String, u64>,
    pub records: BTreeSet<(Name, OpaqueId)>,
    pub actions: BTreeSet<Name>,
}

/// The checks of one run.
#[derive(Debug)]
pub struct Watching {
    table: TransitionTable,
    /// What each actor's machine decides under, by the app scope it is served in: the authorizer its host makes for it and the
    /// grants it holds (`UnderPolicy::of_the_host`, as `MoveMachine` takes at its start), so what the step applies goes
    /// through the very authorizer the machine's does.
    integrations: BTreeMap<String, UnderPolicy>,
    /// The app, for the authorizer of a scope not met yet.
    app: App,
    /// The actions a refusal of which depends on the clock, and whether any rule reads it.
    clocked: BTreeSet<Name>,
    rules_read_the_clock: bool,
    /// The actions a policy statement of which reads the clock in its condition. The kernel asks the policy before the
    /// step, so what it refuses for after the policy, its record's being there and its status too, hangs on the clock.
    policy_clocked: BTreeSet<Name>,
    /// The actions an input key of which the kernel stamps with the commit's time. A refusal's records are compared at a
    /// time at or before the kernel's, which the seed check never hears, so what reads the stamped time can't be asked
    /// of the step: its guard, and the pairs of an import's order check that read a stamped time. Its schema reads no
    /// time, and neither does a pair of two times its caller gives, so a refusal by either is compared as any other
    /// (review rv-8f26784eaf3cd2b90c9999587e819138f2429e7d).
    stamped: BTreeSet<Name>,
    /// What a client may name, which only a commit says.
    records_seen: RecordsSeen,
    /// Each request sent, by its key.
    sent: BTreeMap<String, MoveRequest>,
    pub seen: Seen,
    unread: BTreeSet<(u64, String)>,
    /// Each commit compared already, by its actor and a digest of its log up to it, kept whole so a log that starts at
    /// its checkpoint is folded from the commits before it that this run judged (S-LOG-10, t-v2-actor-db-cap).
    judged: BTreeMap<(String, u64), Compared>,
    /// Each log row a node committed (`Event::Committed`), restored or showed, by actor and node and then position, kept
    /// past the trim of a checkpoint that took it out: a commit can be taken out before any look reads it, and is
    /// judged from here (S-LOG-10). Added for t-v2-actor-db-cap.
    held: BTreeMap<(String, u64), BTreeMap<u64, Vec<u8>>>,
    /// The epoch each request last ran under, by actor and request.
    ran_in: BTreeMap<(String, Vec<u8>), u64>,
    /// What an answer named: each position of an actor's log, the key it holds and the epoch that showed it.
    pub answered: BTreeMap<String, BTreeMap<u64, (CommitKey, u64)>>,
    /// The first position each key was answered with, by actor and key.
    first_receipt: BTreeMap<(String, String), u64>,
    /// How each log read at each position, in any history a node has shown.
    states: BTreeMap<(String, u64), Vec<ReadAs>>,
    refusals: Vec<RefusalToCompare>,
    /// The actors restored since this was last cleared.
    pub restored: BTreeSet<String>,
    /// What the last call came to, for a script that asked it.
    pub reply: Option<Vec<u8>>,
    pub not_answered: Option<String>,
}

impl Watching {
    pub fn over(app: App, records_seen: RecordsSeen) -> Self {
        let says_the_clock = |text: String| text.contains("Context(Now)");
        let clocked = app.actions.iter().filter(|action| {
            says_the_clock(format!(
                "{:?} {:?} {:?}",
                action.guard, action.effects, action.follow_ons
            ))
        });
        let stamped: BTreeSet<Name> = app
            .actions
            .iter()
            .filter(|action| {
                action
                    .input
                    .keys
                    .iter()
                    .any(|key| key.source == InputSource::Server(ServerSource::CommitTime))
            })
            .map(|action| action.name.clone())
            .collect();
        let clocked = clocked
            .map(|action| action.name.clone())
            .chain(stamped.iter().cloned())
            .collect();
        let rules_read_the_clock = says_the_clock(format!("{:?}", app.rules));
        let policy_clocked = app
            .policy
            .statements
            .iter()
            .filter(|statement| {
                statement
                    .condition
                    .as_ref()
                    .is_some_and(|condition| says_the_clock(format!("{condition:?}")))
            })
            .filter_map(|statement| match &statement.what {
                What::Moves { actions, .. } => Some(actions),
                What::Reads { .. } | What::ReadsOfApp(_) | What::ChangesOfApp(_) => None,
            })
            .flatten()
            .map(|action| action.0.clone())
            .collect();
        Self {
            integrations: BTreeMap::new(),
            app: app.clone(),
            table: TransitionTable::new(app.clone()),
            clocked,
            rules_read_the_clock,
            policy_clocked,
            stamped,
            records_seen,
            sent: BTreeMap::new(),
            seen: Seen::default(),
            unread: BTreeSet::new(),
            judged: BTreeMap::new(),
            held: BTreeMap::new(),
            ran_in: BTreeMap::new(),
            answered: BTreeMap::new(),
            first_receipt: BTreeMap::new(),
            states: BTreeMap::new(),
            refusals: vec![],
            restored: BTreeSet::new(),
            reply: None,
            not_answered: None,
        }
    }

    /// The authorizer this actor's machine decides under, made the first time its app scope is met.
    fn authorized_ready(&mut self, actor: &str) {
        if let Some(scope) = app_scope_of(actor) {
            let app = &self.app;
            self.integrations
                .entry(scope.app_key_prefix())
                .or_insert_with(|| UnderPolicy::of_the_host(&CedarAuthorizers, app, &scope));
        }
    }

    /// The authorizer this actor's machine decides under, once [`Self::authorized_ready`] has made it.
    fn authorizer_for(&self, actor: &str) -> Option<&UnderPolicy> {
        self.integrations.get(&app_scope_of(actor)?.app_key_prefix())
    }

    /// Every actor an answer named has been back, since `restored` was last cleared.
    pub fn all_back(&self) -> bool {
        self.answered.keys().all(|actor| self.restored.contains(actor))
    }

    /// What the app's authorizer says of this request first, on these records, and if it lets it through, what the one step
    /// makes of it and what the authorizer says of what that applies. `now` is the kernel's own when `now_is_the_kernels`, as a
    /// commit's is; a refusal's is only a time at or before the kernel's, which the seed check never hears.
    fn step_says(
        &self,
        actor: &str,
        request: &MoveRequest,
        (cause, now_is_the_kernels): (Cause, bool),
        now: &Time,
        records: &ActorRecords,
    ) -> Result<Moved, RefusedFor> {
        let Some(declared) = self.table.app().action(&request.set, &request.action) else {
            return Err(RefusedFor::UndeclaredAction);
        };
        let server = ServerValues {
            principal: request.principal.clone(),
            commit_time: now.clone(),
            stored_bytes: request.stored_bytes.clone(),
        };
        let input = declared
            .input
            .check_request(&request.input, &server)
            .map_err(|why| RefusedFor::BadInput {
                why: format!("{why:?}"),
            })?;
        // An import's times out of order are refused before its step, as the kernel refuses them (S-EVOLVE-05). Without
        // the kernel's now only the order of its three times is asked, its last move against itself
        // (`last_move_after_now`).
        let last = ImportedTime::Last.input();
        let against = match input.get(&last) {
            Some(Value::Time(at)) if !now_is_the_kernels => at,
            _ => now,
        };
        // A stamped time at a refusal's records is not the kernel's, so there only the order of the two times its caller
        // gives is asked, a first move after its entry: the kernel's refusal for one that reads the stamped time is left
        // uncompared (`past_a_stamped_schema`).
        if declared.sources == Sources::Imported {
            let in_order = if now_is_the_kernels || !self.stamped.contains(&request.action) {
                input.imported_times_in_order(against)
            } else {
                callers_times_in_order(declared, &input)
            };
            in_order.map_err(|why| RefusedFor::BadInput {
                why: format!("{why:?}"),
            })?;
        }
        let one = Move {
            set: declared.record.clone(),
            action: request.action.clone(),
            record: request.record.clone(),
            input,
            now: now.clone(),
            principal: request.principal.clone(),
            cause,
        };
        let stands = records.record(&declared.record, &one.record);
        let authorizer = self.authorizer_for(actor).ok_or_else(|| RefusedFor::EngineError {
            why: format!("{actor} is served in no app scope, so no authorizer decides for it"),
        })?;
        let first = asked_first(
            &self.table,
            (authorizer.authorizer(), authorizer.authority()),
            (declared, &one, records, stands.as_ref()),
            |authorizer, asked| authorizer.decide(asked),
            |said| *said == PolicyAnswer::Permit,
        );
        match first {
            PolicyAnswer::Permit => {}
            PolicyAnswer::Refuse => return Err(RefusedFor::PolicyRefused),
            PolicyAnswer::EngineError { why } => return Err(RefusedFor::EngineError { why }),
        }
        match step(&self.table, records, &one) {
            StepOutcome::Applied(moved) => authorize(moved, records, &one, 0, authorizer)
                .map(AuthorizedMove::into_moved)
                .map_err(|stopped| match stopped {
                    NotAuthorized::Refused => RefusedFor::PolicyRefused,
                    NotAuthorized::Undecided { why } => RefusedFor::EngineError { why },
                }),
            StepOutcome::Refused(refused) => Err(refused.refusal.into()),
        }
    }

    /// The move behind this commit, as far as its log and the workload say, or none for what the kernel made.
    fn move_behind(&mut self, commit: &CommitRecord, fold: &Fold) -> Result<Option<(MoveRequest, Cause)>, String> {
        let Some(cause) = commit.cause.of_move() else {
            return Ok(None);
        };
        match cause {
            Cause::Request => {
                let CommitKey::Caller(key) = &commit.key else {
                    return Err(format!("{} keeps a key no caller sent", commit.action.as_str()));
                };
                let Some(sent) = self.sent.get(key) else {
                    return Err(format!(
                        "{} keeps the key {key}, which no request sent",
                        commit.action.as_str()
                    ));
                };
                Ok(Some((sent.clone(), cause)))
            }
            Cause::TimerFire => {
                self.seen.fires += 1;
                fire_behind(self.table.app(), commit, fold).map(|fire| Some((fire, cause)))
            }
            Cause::IntentDelivery | Cause::Message | Cause::ModuleAnswer | Cause::EffectAnswer => {
                self.seen.delivered += 1;
                Ok(None)
            }
        }
    }

    /// This commit is what the step says of its move, on the records before it.
    fn commit_is_what_the_step_says(
        &mut self,
        actor: &str,
        commit: &CommitRecord,
        fold: &Fold,
    ) -> Result<Option<OpaqueId>, String> {
        let Some((asked, cause)) = self.move_behind(commit, fold)? else {
            return Ok(None);
        };
        if asked.action != commit.action {
            return Err(format!(
                "its commit is of {} and the move behind it asked for {}",
                commit.action.as_str(),
                asked.action.as_str()
            ));
        }
        self.authorized_ready(actor);
        match self.step_says(actor, &asked, (cause, true), &commit.commit_time, &fold.records) {
            Err(reason) => {
                if commit.refused.as_ref() != Some(&reason) {
                    return Err(format!(
                        "{} committed {:?} and the step refuses it for {reason:?}",
                        commit.action.as_str(),
                        commit.refused
                    ));
                }
            }
            Ok(moved) => {
                if let Some(reason) = &commit.refused {
                    return Err(format!(
                        "{} committed a refusal for {reason:?} and the step applies it",
                        commit.action.as_str()
                    ));
                }
                let said = commit.written.iter();
                let said = said.map(|one| (one.record.clone(), one.id.clone(), one.fields.clone()));
                let said: Vec<_> = said.collect();
                let mut says = Vec::new();
                for (record, id) in moved.written() {
                    let Value::Id { id, .. } = id else {
                        return Err(format!("the step wrote a {} under no id", record.as_str()));
                    };
                    let fields = moved.next_records().record(record, id).unwrap_or_default();
                    says.push((record.clone(), id.clone(), fields));
                }
                if said != says {
                    return Err(format!(
                        "{} committed writes that differ from the step's: {said:?} against {says:?}",
                        commit.action.as_str()
                    ));
                }
                if moved.follow_ons() != commit.follow_ons.as_slice() {
                    return Err(format!(
                        "{} committed follow-ons that differ from the step's: {:?} against {:?}",
                        commit.action.as_str(),
                        commit.follow_ons,
                        moved.follow_ons()
                    ));
                }
            }
        }
        Ok(Some(asked.record))
    }

    /// The tables of this commit's entity group, with an empty one for each type that has no record yet.
    fn group_tables(&self, tables: &Tables<Value>, record: &Name) -> Tables<Value> {
        let app = self.table.app();
        let mut all = tables.clone();
        for declared in &app.records {
            if app.same_group(&declared.name, record) {
                all.entry(declared.name.clone())
                    .or_insert_with(|| Value::Map(Default::default()));
            }
        }
        all
    }

    /// Each rule the app's table generates a check from holds of what this commit left.
    fn rules_hold(&self, before: &Fold, after: &Fold, commit: &CommitRecord) -> Result<(), String> {
        let Some(first) = commit.written.first() else {
            return Ok(());
        };
        let app = self.table.app();
        let next = self.group_tables(&after.tables, &first.record);
        let was = self.group_tables(&before.tables, &first.record);
        let (now, who) = (&commit.commit_time, &commit.principal);
        for check in self.table.checks() {
            let holds = match check.over() {
                CheckOver::EachRecordWritten { record } => {
                    commit.written.iter().filter(|one| one.record == *record).all(|one| {
                        let row = Value::Record(one.fields.clone().into());
                        let id = Value::Id {
                            record: one.record.clone(),
                            id: one.id.clone(),
                        };
                        rule_reads_true(&self.table, check.holds(), &next, Some((&row, &id)), now, who)
                    })
                }
                CheckOver::NextTables { group } => {
                    group
                        .as_ref()
                        .is_some_and(|group| !app.same_group(group, &first.record))
                        || rule_reads_true(&self.table, check.holds(), &next, None, now, who)
                }
                CheckOver::BeforeAndAfter { group } => {
                    !app.same_group(group, &first.record)
                        || step_rule_reads_true(&self.table, check.holds(), (&was, &next), now, who)
                }
            };
            if !holds {
                return Err(format!(
                    "{} at {} leaves the rule {} broken",
                    commit.action.as_str(),
                    commit.position,
                    check.rule().as_str()
                ));
            }
        }
        Ok(())
    }

    /// One node's view of one actor's log: each commit in its place, and each it has not shown before compared. A log
    /// that starts past 0 starts at its one checkpoint (`log_starts_at`, given `checkpoints`, the keys of the rows beside
    /// it under [`CHECKPOINT_ROWS`]), and its fold before that is the commits this run judged there, folded again and not
    /// judged again (`replayed`). Changed for t-v2-actor-db-cap: S-LOG-10 takes out every commit before a checkpoint.
    fn read_log(
        &mut self,
        node: u64,
        actor: &str,
        rows: &[(Vec<u8>, Vec<u8>)],
        checkpoints: &[Vec<u8>],
    ) -> Result<(), String> {
        let mut commits = Vec::with_capacity(rows.len());
        for (key, row) in rows {
            let commit = CommitRecord::from_row(row)
                .map_err(|why| format!("{actor} on node {node}: a row of its log does not read: {why:?}"))?;
            commits.push((key, row, commit));
        }
        let (Some((_, _, first)), Some((_, _, last))) = (commits.first(), commits.last()) else {
            return Ok(());
        };
        let at_checkpoint =
            log_starts_at(actor, first, last, checkpoints).map_err(|why| format!("{actor} on node {node}: {why}"))?;
        self.hold(node, actor, rows, false);
        // The commits before its checkpoint this node committed and no look read before they were taken out are judged
        // here, from the rows it committed, on from where what this run judged before folds.
        let start = self.judged_from(node, actor, at_checkpoint)?;
        let held = self.held.get(&(actor.to_owned(), node));
        let earlier: Vec<(Vec<u8>, Vec<u8>)> = (start..at_checkpoint)
            .filter_map(|position| Some((log_key(position), held?.get(&position)?.clone())))
            .collect();
        let mut taken_out = Vec::with_capacity(earlier.len());
        for (key, row) in &earlier {
            let commit = CommitRecord::from_row(row)
                .map_err(|why| format!("{actor} on node {node}: a row it committed does not read: {why:?}"))?;
            taken_out.push((key, row, commit));
        }
        let (mut fold, mut digest, mut keys) = self.replayed(node, actor, start)?;
        for (at, (key, row, commit)) in taken_out.iter().chain(&commits).enumerate() {
            let expected = u64::try_from(at).ok().and_then(|at| start.checked_add(at));
            if expected != Some(commit.position) || **key != log_key(commit.position) {
                return Err(format!(
                    "{actor} on node {node}: row {at} under {} holds position {}",
                    String::from_utf8_lossy(key),
                    commit.position
                ));
            }
            if let CommitKey::Caller(key) = &commit.key
                && !keys.insert(key.clone())
            {
                return Err(format!(
                    "{actor} on node {node}: the key {key} is in two commits of one log"
                ));
            }
            let before = digest;
            digest = row
                .iter()
                .fold(digest, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3));
            let fresh = !self.judged.contains_key(&(actor.to_owned(), digest));
            let moved = self
                .moved_by(commit, &fold)
                .map_err(|why| format!("{actor} on node {node}, at {}: {why}", commit.position))?;
            let mut after = fold.clone();
            after.take(commit, moved.clone());
            if fresh {
                self.seen.commits += 1;
                self.seen.actions.insert(commit.action.clone());
                self.seen.give_ups +=
                    u64::from(matches!(commit.cause, CommitCause::Kernel(KernelCause::GiveUp { .. })));
                for written in &commit.written {
                    self.seen.records.insert((written.record.clone(), written.id.clone()));
                }
                self.records_seen.saw(self.table.app(), actor, commit);
                self.commit_is_what_the_step_says(actor, commit, &fold)
                    .and_then(|_| self.rules_hold(&fold, &after, commit))
                    .map_err(|why| format!("{actor} on node {node}, at {}: {why}", commit.position))?;
                let state = (after.records.clone(), after.last_time.clone());
                self.states
                    .entry((actor.to_owned(), commit.position))
                    .or_default()
                    .push(state);
            }
            let order = self.judged.len();
            let judged = self
                .judged
                .entry((actor.to_owned(), digest))
                .or_insert_with(|| Compared {
                    position: commit.position,
                    before,
                    commit: commit.clone(),
                    moved,
                    shown_on: BTreeSet::new(),
                    order,
                });
            judged.shown_on.insert(node);
            fold = after;
        }
        Ok(())
    }

    /// Keeps these rows of this actor's log on this node, each under its position, beside those kept before (`held`); a
    /// restore's (`fresh`) are its database's whole log, so they replace what this node held. Added for
    /// t-v2-actor-db-cap.
    fn hold(&mut self, node: u64, actor: &str, rows: &[(Vec<u8>, Vec<u8>)], fresh: bool) {
        let held = self.held.entry((actor.to_owned(), node)).or_default();
        if fresh {
            held.clear();
        }
        for (key, row) in rows {
            let digits = key
                .strip_prefix(LOG_PREFIX)
                .and_then(|digits| std::str::from_utf8(digits).ok());
            if let Some(position) = digits.and_then(|digits| digits.parse::<u64>().ok()) {
                held.insert(position, row.clone());
            }
        }
    }

    /// Where this node's log, which starts at its checkpoint at `at_checkpoint`, is judged from: the first position of
    /// the rows this node held without a gap up to it, at which what this run judged before folds on (`replayed`), the
    /// highest such. A log whose commits before it neither are held here nor were judged is refused. Added for
    /// t-v2-actor-db-cap (S-LOG-10).
    fn judged_from(&self, node: u64, actor: &str, at_checkpoint: u64) -> Result<u64, String> {
        let held = self.held.get(&(actor.to_owned(), node));
        let mut lowest = at_checkpoint;
        while let Some(before) = lowest.checked_sub(1) {
            if !held.is_some_and(|held| held.contains_key(&before)) {
                break;
            }
            lowest = before;
        }
        let this_actor = (actor.to_owned(), 0)..=(actor.to_owned(), u64::MAX);
        let judged_at = |position: u64| {
            self.judged
                .range(this_actor.clone())
                .any(|(_, judged)| judged.position == position)
        };
        let from = (lowest..=at_checkpoint)
            .rev()
            .find(|start| start.checked_sub(1).is_none_or(judged_at));
        from.ok_or_else(|| {
            format!(
                "{actor} on node {node}: its log starts at its checkpoint at position {at_checkpoint}, past commits \
                 this run never judged and this node was not heard committing"
            )
        })
    }

    /// The fold, digest and caller keys of this actor's log before `start`, from the commits this run judged there,
    /// folded again and not judged again: none at 0. Of the histories it judged up to `start - 1`, the one this node
    /// showed, else the one shown last. A start past commits this run never judged is refused, since what came before it
    /// is not known. Added for t-v2-actor-db-cap (S-LOG-10).
    fn replayed(&self, node: u64, actor: &str, start: u64) -> Result<Replayed, String> {
        let mut fold = Fold::default();
        let mut keys = BTreeSet::new();
        let Some(before) = start.checked_sub(1) else {
            return Ok((fold, 0xcbf2_9ce4_8422_2325_u64, keys));
        };
        let this_actor = (actor.to_owned(), 0)..=(actor.to_owned(), u64::MAX);
        let candidates = self
            .judged
            .range(this_actor)
            .filter(|(_, judged)| judged.position == before);
        let chosen = candidates.max_by_key(|(_, judged)| (judged.shown_on.contains(&node), judged.order));
        let Some(((_, end), _)) = chosen else {
            return Err(format!(
                "{actor} on node {node}: its log starts at its checkpoint at position {start}, past commits this run \
                 never judged"
            ));
        };
        let mut chain = Vec::new();
        let mut at = *end;
        loop {
            let Some(judged) = self.judged.get(&(actor.to_owned(), at)) else {
                return Err(format!(
                    "{actor} on node {node}: the history its checkpoint at {start} follows is not whole in what this \
                     run judged"
                ));
            };
            chain.push(judged);
            if judged.position == 0 {
                break;
            }
            at = judged.before;
        }
        for judged in chain.into_iter().rev() {
            if let CommitKey::Caller(key) = &judged.commit.key {
                keys.insert(key.clone());
            }
            fold.take(&judged.commit, judged.moved.clone());
        }
        Ok((fold, *end, keys))
    }

    /// The record this commit moved: a request's is what the workload sent, a fire's what armed it, and any other move's,
    /// an intent's, a message's, a module's or an effect's answer, the one it writes first, as the kernel reads a log,
    /// since a move writes its own record first. Where it names the commit of its log that asked for it, the row it writes
    /// first must be the record that commit named, as the kernel asks it there. So a timer any move armed fires on the
    /// record that move moved, as the kernel arms it. A commit of the kernel's own moved no record.
    fn moved_by(&mut self, commit: &CommitRecord, fold: &Fold) -> Result<Option<OpaqueId>, String> {
        match commit.cause {
            CommitCause::Move(Cause::Request) => {
                let CommitKey::Caller(key) = &commit.key else {
                    return Ok(None);
                };
                Ok(self.sent.get(key).map(|sent| sent.record.clone()))
            }
            CommitCause::Move(Cause::TimerFire) => {
                fire_behind(self.table.app(), commit, fold).map(|fire| Some(fire.record))
            }
            CommitCause::Move(_) => {
                let Some(own) = commit.written.first() else {
                    return Ok(None);
                };
                if let Some(at) = commit.caused_by {
                    let (record, id) = asked_on(commit, at, fold)?;
                    if own.record != record || own.id != id {
                        return Err(format!(
                            "{} wrote {} {} first, and the commit at {at} that asked for it named {} {id}",
                            commit.action.as_str(),
                            own.record.as_str(),
                            own.id,
                            record.as_str()
                        ));
                    }
                }
                Ok(Some(own.id.clone()))
            }
            CommitCause::Kernel(_) => Ok(None),
        }
    }

    /// An answer named this position under this key, so it stands, and a repeat has to be told the same.
    fn receipt(&mut self, actor: &str, body: &[u8], asked: &MoveRequest, position: u64) -> Result<(), String> {
        let at = (actor.to_owned(), asked.key.clone());
        let first = *self.first_receipt.entry(at).or_insert(position);
        if first != position {
            return Err(format!(
                "{actor}: {} under the key {} was answered with {first} and then with {position}",
                asked.action.as_str(),
                asked.key
            ));
        }
        let ran_in = self
            .ran_in
            .get(&(actor.to_owned(), body.to_vec()))
            .copied()
            .unwrap_or_default();
        let entry = (CommitKey::Caller(asked.key.clone()), ran_in);
        self.answered
            .entry(actor.to_owned())
            .or_default()
            .entry(position)
            .or_insert(entry);
        Ok(())
    }

    fn answered(&mut self, actor: &str, body: &[u8], reply: &[u8]) -> Result<(), String> {
        let Ok(asked) = MoveRequest::from_bytes(body) else {
            return Ok(());
        };
        let (said, decided_on) =
            MoveReply::reflecting(reply).map_err(|why| format!("{actor}: a reply does not read: {why:?}"))?;
        match said {
            MoveReply::Applied { position } => {
                self.seen.answered_applied += 1;
                self.receipt(actor, body, &asked, position)
            }
            MoveReply::Replayed { position } => {
                self.seen.answered_replayed += 1;
                self.receipt(actor, body, &asked, position)
            }
            MoveReply::Refused { reason } => {
                self.seen.answered_refused += 1;
                if matches!(reason, RefusedFor::RuleBroken { .. }) {
                    self.seen.refusals_by_rules += 1;
                }
                // A refusal decided before that commit can reach its caller after that commit's own answer.
                let first = self.first_receipt.get(&(actor.to_owned(), asked.key.clone()));
                if let Some(first) = first.filter(|first| decided_on.is_some_and(|on| on >= **first)) {
                    return Err(format!(
                        "{actor}: {} under the key {} was answered with {first} and then, on the log at {decided_on:?}, refused for {reason:?}",
                        asked.action.as_str(),
                        asked.key
                    ));
                }
                self.refusals.push(RefusalToCompare {
                    actor: actor.to_owned(),
                    asked,
                    reason,
                    decided_on,
                });
                Ok(())
            }
            // A move that stopped before its key was looked up is counted as one not answered is.
            MoveReply::BeforeItsKey { why } => {
                *self.seen.why_not.entry(why.chars().take(60).collect()).or_default() += 1;
                self.seen.not_answered += 1;
                Ok(())
            }
        }
    }

    /// Every commit an answer from an earlier epoch named is in what this restore gave, from where its log starts on: a
    /// log that starts at its one checkpoint holds no commit before it (S-LOG-10; `restored_from`, changed for
    /// t-v2-actor-db-cap), and any other is owed every one.
    fn restored(&mut self, node: u64, actor: &str, epoch: u64, rows: &[(Vec<u8>, Vec<u8>)]) -> Result<(), String> {
        self.restored.insert(actor.to_owned());
        let from = restored_from(actor, rows);
        let owed = self.answered.get(actor).into_iter().flatten();
        let owed: Vec<_> = owed
            .filter(|(position, (_, shown_in))| *shown_in < epoch && **position >= from)
            .collect();
        for (position, (key, shown_in)) in &owed {
            let wanted = log_key(**position);
            let row = rows
                .iter()
                .find(|(key, _)| key.starts_with(LOG_PREFIX) && *key == wanted);
            let Some((_, row)) = row else {
                return Err(format!(
                    "{actor} restored on node {node} at epoch {epoch} without the commit at {position}, answered in epoch {shown_in}"
                ));
            };
            let commit = CommitRecord::from_row(row).map_err(|why| format!("{actor}: a row does not read: {why:?}"))?;
            if commit.key != *key {
                return Err(format!(
                    "{actor} restored on node {node} at epoch {epoch} with {:?} at {position}, where an answer named {key:?}",
                    commit.key
                ));
            }
        }
        self.seen.restores_checked += u64::from(!owed.is_empty());
        Ok(())
    }

    fn guard_reads_a_table(&self, set: &Name, action: &Name) -> bool {
        self.table.app().action(set, action).is_some_and(|declared| {
            declared
                .guard
                .iter()
                .any(|link| !temper_step::rule_checks::Reads::of(&link.condition).tables.is_empty())
        })
    }

    /// Whether what decides this refusal reads the clock, so the step can't be asked what it said: a refusal is decided
    /// on what each part before it let through, so one after a clocked guard hangs on the clock as the guard does, and
    /// one after a clocked policy as the policy does.
    fn hangs_on_the_clock(&self, action: &Name, reason: &RefusedFor) -> bool {
        let reads_what = matches!(
            reason,
            RefusedFor::Guard { .. }
                | RefusedFor::RuleBroken { .. }
                | RefusedFor::RuleUnreadable { .. }
                | RefusedFor::EffectCannotApply { .. }
                | RefusedFor::CouldNotRun { .. }
                | RefusedFor::PolicyRefused
                | RefusedFor::EngineError { .. }
        );
        // What an effect refuses for, past the guard and before any rule, so a rule's reading of the clock decides none.
        let past_the_guard = matches!(reason, RefusedFor::NoSuchChild { .. } | RefusedFor::ChildExists { .. });
        let after_the_policy = reads_what
            || past_the_guard
            || matches!(
                reason,
                RefusedFor::RecordExists | RefusedFor::NoSuchRecord | RefusedFor::WrongStatus
            );
        (reads_what && (self.rules_read_the_clock || self.clocked.contains(action)))
            || (past_the_guard && self.clocked.contains(action))
            || (after_the_policy && self.policy_clocked.contains(action))
    }

    /// Whether this is the kernel's import order check refusing an import with a stamped key, its schema passing: that
    /// check reads the time the kernel stamped in, which a refusal's comparison never hears. Any other bad input of it,
    /// its schema's or its route's, is compared.
    fn past_a_stamped_schema(&self, request: &MoveRequest, reason: &RefusedFor) -> bool {
        let RefusedFor::BadInput { why } = reason else {
            return false;
        };
        if !self.stamped.contains(&request.action) {
            return false;
        }
        let Some(declared) = self.table.app().action(&request.set, &request.action) else {
            return false;
        };
        // The kernel names the later time of the pair out of order: its last move for a pair with that or with its now,
        // and its entry for a first move after it, which reads the stamped time only if one of those two is stamped.
        let mut read_the_stamp = vec![ImportedTime::Last];
        let stamped = stamped_keys(declared);
        if [ImportedTime::First, ImportedTime::Entered]
            .iter()
            .any(|time| stamped.contains(&time.input()))
        {
            read_the_stamp.push(ImportedTime::Entered);
        }
        let out_of_order: Vec<String> = read_the_stamp
            .into_iter()
            .map(|time| {
                let refused = InputRefusal {
                    key: String::from(time.input().as_str()),
                    reason: InputRefusalReason::OutOfOrder,
                };
                format!("{refused:?}")
            })
            .collect();
        if declared.sources != Sources::Imported || !out_of_order.contains(why) {
            return false;
        }
        // The schema gives a stamped key whatever time it is handed, so any time asks it what the kernel's did.
        let server = ServerValues {
            principal: request.principal.clone(),
            commit_time: Time(temper_ir::values::Int::from_i128(0)),
            stored_bytes: request.stored_bytes.clone(),
        };
        declared.input.check_request(&request.input, &server).is_ok()
    }

    /// Whether this is the refusal of an import whose last move is after the kernel's now, which the seed check never
    /// hears (`step_says`): it holds if that last move is after this state's time, at or before the kernel's, and the
    /// step, asked only the order of its times, finds its input sound.
    fn last_move_after_now(
        &self,
        asked: &MoveRequest,
        reason: &RefusedFor,
        now: &Time,
        said: Option<&RefusedFor>,
    ) -> bool {
        let last = ImportedTime::Last.input();
        let after_now = InputRefusal {
            key: String::from(last.as_str()),
            reason: InputRefusalReason::OutOfOrder,
        };
        let imported = self.table.app().action(&asked.set, &asked.action);
        *reason
            == (RefusedFor::BadInput {
                why: format!("{after_now:?}"),
            })
            && imported.is_some_and(|declared| declared.sources == Sources::Imported)
            && asked
                .input
                .iter()
                .any(|(key, value)| *key == last.as_str() && matches!(value, Value::Time(at) if at > now))
            && !matches!(said, Some(RefusedFor::BadInput { .. }))
    }

    /// Each refusal whose records have been read is what the step says on them, in some history a node has shown.
    fn compare_refusals(&mut self) -> Result<(), String> {
        for one in std::mem::take(&mut self.refusals) {
            self.authorized_ready(&one.actor);
            let start = (ActorRecords::new(), None);
            let states = match one.decided_on {
                None => Some(core::slice::from_ref(&start)),
                Some(position) => self.states.get(&(one.actor.clone(), position)).map(Vec::as_slice),
            };
            let Some(states) = states else {
                self.refusals.push(one);
                continue;
            };
            if self.hangs_on_the_clock(&one.asked.action, &one.reason)
                || self.past_a_stamped_schema(&one.asked, &one.reason)
            {
                continue;
            }
            // The read authorizer decides a guard's reads before the guard runs, on rows the step does not ask about.
            if matches!(one.reason, RefusedFor::PolicyRefused)
                && self.guard_reads_a_table(&one.asked.set, &one.asked.action)
            {
                continue;
            }
            self.seen.refusals_compared += 1;
            let told = |(records, last): &(ActorRecords, Option<Time>)| {
                let now = last
                    .clone()
                    .unwrap_or_else(|| Time(temper_ir::values::Int::from_i128(0)));
                let said = self
                    .step_says(&one.actor, &one.asked, (Cause::Request, false), &now, records)
                    .err();
                said == Some(one.reason.clone())
                    || self.last_move_after_now(&one.asked, &one.reason, &now, said.as_ref())
            };
            if !states.iter().any(told) {
                return Err(format!(
                    "{}: {} was refused for {:?} on the log at {:?}, and the step says otherwise",
                    one.actor,
                    one.asked.action.as_str(),
                    one.reason,
                    one.decided_on
                ));
            }
        }
        Ok(())
    }
}

/// Where this log starts: at 0, or past it only at its one checkpoint (S-LOG-10). For an app's index, whose checkpoints
/// are commits of its log, that is the commit its first and its last commit both name as its latest checkpoint; for any
/// other actor, its first commit's position P when the rows beside its log under [`CHECKPOINT_ROWS`] are `checkpoint/P`
/// alone, as the commit that stored it leaves them (`taken_out_before`). Any other start past 0 lost commits no
/// checkpoint holds. Added for t-v2-actor-db-cap.
fn log_starts_at(
    actor: &str,
    first: &CommitRecord,
    last: &CommitRecord,
    checkpoints: &[Vec<u8>],
) -> Result<u64, String> {
    let start = first.position;
    if start == 0 {
        return Ok(0);
    }
    if actor == INDEX_ACTOR || is_index_actor(mint_running(actor).ok().as_ref()) {
        let (named, latest) = (entries_of(first).1, entries_of(last).1);
        if named != Some(start) || latest != Some(start) {
            return Err(format!(
                "its log starts at position {start}, which is not its latest checkpoint: that commit names {named:?}, \
                 and its last commit names {latest:?}"
            ));
        }
        return Ok(start);
    }
    if checkpoints != [checkpoint_key(start)].as_slice() {
        let beside: Vec<_> = checkpoints
            .iter()
            .map(|key| String::from_utf8_lossy(key.as_slice()))
            .collect();
        return Err(format!(
            "its log starts at position {start}, which is not its one checkpoint: the rows beside it under checkpoint/ \
             are {beside:?}"
        ));
    }
    Ok(start)
}

/// Where the log a restore gave starts, by `log_starts_at`, or 0 where it starts at no checkpoint, so every commit is
/// owed there. Added for t-v2-actor-db-cap (S-LOG-10).
fn restored_from(actor: &str, rows: &[(Vec<u8>, Vec<u8>)]) -> u64 {
    let log = rows.iter().filter(|(key, _)| key.starts_with(LOG_PREFIX));
    let (first, last) = (
        log.clone().min_by(|a, b| a.0.cmp(&b.0)),
        log.max_by(|a, b| a.0.cmp(&b.0)),
    );
    let checkpoints: Vec<Vec<u8>> = rows
        .iter()
        .filter(|(key, _)| key.starts_with(CHECKPOINT_ROWS))
        .map(|(key, _)| key.clone())
        .collect();
    // Not `commit`, a phase file's function, which only the entry may call (60-no-phase-without-faults reads names).
    let commit_of_row = |row: Option<&(Vec<u8>, Vec<u8>)>| row.and_then(|(_, row)| CommitRecord::from_row(row).ok());
    match (commit_of_row(first), commit_of_row(last)) {
        (Some(first), Some(last)) => log_starts_at(actor, &first, &last, &checkpoints).unwrap_or(0),
        _ => 0,
    }
}

/// The keys of an action's input the kernel stamps with the commit's time.
fn stamped_keys(declared: &temper_ir::kinds::action::Action) -> Vec<Name> {
    let keys = declared.input.keys.iter();
    let stamped = keys.filter(|key| key.source == InputSource::Server(ServerSource::CommitTime));
    stamped.map(|key| key.name.clone()).collect()
}

/// An import's first move no later than its entry, where its caller gives both: the one pair of the kernel's order check
/// (`CheckedInput::imported_times_in_order`) that reads no time the kernel stamps, asked as the kernel asks it.
fn callers_times_in_order(
    declared: &temper_ir::kinds::action::Action,
    input: &CheckedInput,
) -> Result<(), InputRefusal> {
    let (first, entered) = (ImportedTime::First.input(), ImportedTime::Entered.input());
    let stamped = stamped_keys(declared);
    if stamped.contains(&first) || stamped.contains(&entered) {
        return Ok(());
    }
    match (input.get(&first), input.get(&entered)) {
        (Some(Value::Time(first)), Some(Value::Time(entered_at))) if entered_at < first => Err(InputRefusal {
            key: String::from(entered.as_str()),
            reason: InputRefusalReason::OutOfOrder,
        }),
        _ => Ok(()),
    }
}

/// The move a timer fired, which its arming commit stored.
fn fire_behind(app: &App, commit: &CommitRecord, fold: &Fold) -> Result<MoveRequest, String> {
    let (Some(timer), Some(armed_at)) = (&commit.fired, commit.caused_by) else {
        return Err("a fire names no timer or no arming".to_owned());
    };
    let Some(declared) = app.timer(timer) else {
        return Err(format!("{} is not a declared timer", timer.as_str()));
    };
    let Some((arming, Some(record))) = fold.commits.get(&armed_at) else {
        return Err(format!(
            "{} names an arming at {armed_at} that no commit there made",
            timer.as_str()
        ));
    };
    let armed = arming.follow_ons.iter().find_map(|planned| match planned {
        Planned::ArmTimer {
            timer: armed, input, ..
        } if armed == timer => Some(input),
        _ => None,
    });
    let Some(input) = armed else {
        return Err(format!("the commit at {armed_at} armed no {}", timer.as_str()));
    };
    Ok(MoveRequest {
        set: declared.record.clone(),
        action: commit.action.clone(),
        record: record.clone(),
        input: input
            .iter()
            .map(|(key, value)| (key.as_str().to_owned(), value.clone()))
            .collect(),
        principal: arming.principal.clone(),
        key: String::new(),
        trace_context: vec![],
        platform_positions: vec![],
        stored_bytes: None,
    })
}

/// The record the commit at this position asked this delivered move on, by its type and id, as the kernel asks it: an
/// intent on a child is on that child, and anything else is on the record the asking commit moved, of the type that
/// commit wrote first.
fn asked_on(commit: &CommitRecord, at: u64, fold: &Fold) -> Result<(Name, OpaqueId), String> {
    let Some((asking, moved)) = fold.commits.get(&at) else {
        return Err(format!(
            "{} names the commit at {at} as what asked for it, and no commit is there",
            commit.action.as_str()
        ));
    };
    if commit.cause == CommitCause::Move(Cause::IntentDelivery) {
        let step = asking.follow_on_keys.iter().position(|key| *key == commit.key);
        match step.and_then(|step| asking.follow_ons.get(step)) {
            Some(Planned::Intent {
                on: Some((child, Value::Id { id, .. })),
                ..
            }) => return Ok((child.clone(), id.clone())),
            Some(Planned::Intent { .. }) => {}
            _ => {
                return Err(format!(
                    "{} keeps a key that no intent of the commit at {at} stored",
                    commit.action.as_str()
                ));
            }
        }
    }
    let (Some(own), Some(moved)) = (asking.written.first(), moved) else {
        return Err(format!(
            "the commit at {at} asked for {} and moved no record",
            commit.action.as_str()
        ));
    };
    Ok((own.record.clone(), moved.clone()))
}

impl Scenario for Watching {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Called { body, .. } => {
                if let Ok(asked) = MoveRequest::from_bytes(body) {
                    self.sent.insert(asked.key.clone(), asked);
                }
            }
            Event::Finished {
                node,
                actor,
                epoch,
                body,
                ..
            } => {
                self.unread.insert((*node, actor.clone()));
                if let Some(body) = body {
                    self.ran_in.insert((actor.clone(), body.clone()), *epoch);
                }
            }
            Event::Restored {
                node,
                actor,
                epoch,
                rows,
            } => {
                self.unread.insert((*node, actor.clone()));
                self.hold(*node, actor, rows, true);
                self.restored(*node, actor, *epoch, rows)?;
            }
            // Each commit's rows, as it commits, so one a later commit's checkpoint takes out before a look reads it is
            // still judged (S-LOG-10, t-v2-actor-db-cap).
            Event::Committed { node, actor, made, .. } => self.hold(*node, actor, made, false),
            Event::Answered { actor, body, reply, .. } => {
                self.reply = Some(reply.clone());
                self.answered(actor, body, reply)?;
            }
            Event::NotAnswered { error, .. } => {
                *self.seen.why_not.entry(error.chars().take(60).collect()).or_default() += 1;
                self.not_answered = Some(error.clone());
                self.seen.not_answered += 1;
            }
            _ => {}
        }
        Ok(())
    }

    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if !self.unread.contains(&(node.id(), actor.clone())) {
                continue;
            }
            if let Some(rows) = node.rows(&actor, LOG_PREFIX)? {
                // A log that starts past 0 is read with the checkpoint rows beside it, where it must start (S-LOG-10,
                // t-v2-actor-db-cap); while they don't read, the log waits for the next look, as an unread log does.
                let past_0 = rows.first().is_some_and(|(key, _)| *key != log_key(0));
                let checkpoints: Vec<Vec<u8>> = if past_0 {
                    let Some(beside) = node.rows(&actor, CHECKPOINT_ROWS)? else {
                        continue;
                    };
                    beside.into_iter().map(|(key, _)| key).collect()
                } else {
                    vec![]
                };
                self.unread.remove(&(node.id(), actor.clone()));
                self.read_log(node.id(), &actor, &rows, &checkpoints)?;
            }
        }
        Ok(())
    }

    fn across_nodes(&mut self, _: &World<'_>) -> Result<(), String> {
        self.compare_refusals()
    }
}
