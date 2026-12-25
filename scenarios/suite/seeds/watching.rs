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
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::schema::{CheckedInput, InputRefusal, InputRefusalReason, InputSource, ServerSource, ServerValues};
use temper_ir::values::{Name, OpaqueId, Time, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::chain::chain_head;
use temper_kernel::commit::index::{entries_of, is_index_actor, is_index_actor_name};
use temper_kernel::commit::{
    CommitCause, CommitKey, CommitRecord, KernelCause, MoveReply, MoveRequest, RefusedFor, asked_first,
};
use temper_kernel::control::{AdmissionOutcome, CONTROL_ACTOR, ControlReply, ControlRequest};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::policy::PolicyAnswer;
use temper_kernel::read::UnderPolicy;
use temper_kernel::scope::mint_running;
use temper_policy::CedarAuthorizers;
use temper_sim::conformance::app_scope_of;
use temper_sim::{Event, NodeView, ReadFailure, Request, Scenario, Schedule, StoreFailureKind, World};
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
    /// Highest bundle rank (1 = v1, 2 = v2) seen along this actor's log chain, for S-EVOLVE-03 monotonicity.
    max_bundle_rank: u8,
    /// What each commit of this log is and what it moved, by its position.
    commits: BTreeMap<u64, (CommitRecord, Option<OpaqueId>)>,
}

impl Fold {
    fn take(&mut self, commit: &CommitRecord, moved: Option<OpaqueId>, bundle_rank: u8) {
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
        self.max_bundle_rank = self.max_bundle_rank.max(bundle_rank);
        self.commits.insert(commit.position, (commit.clone(), moved));
    }
}

/// A log's records at one position, its last commit time, and the bundle hash that committed it.
type ReadAs = (ActorRecords, Option<Time>, String);

/// A log's fold before a position, the chain head at the commit before it and the caller keys they hold (`replayed`).
/// Changed from an FNV digest to the S-LOG-07 chain head so checkpoints never splice onto a discarded fork.
type Replayed = (Fold, Vec<u8>, BTreeSet<String>);

/// One unjudged commit row resolved from `held` before a checkpoint: log key, row bytes and decoded commit.
type UnjudgedRow = (Vec<u8>, Vec<u8>, CommitRecord);

/// Where judging resumes before a checkpoint: `(start_position, parent_chain_head, unjudged_rows_in_order)`.
type PrefixBefore = (u64, Vec<u8>, Vec<UnjudgedRow>);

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

/// A commit compared already, as a log showed it: its position, the commit and the record it moved, keyed in `judged`
/// by its actor and S-LOG-07 chain head (`chain_head(&commit.previous_hash, row)`). Its parent is under
/// `commit.previous_hash`, so a log that starts past 0 at its checkpoint is folded from its exact hash-chained history,
/// never judged again and never spliced onto a discarded fork (S-LOG-10, S-LOG-07).
#[derive(Debug)]
struct Compared {
    position: u64,
    commit: CommitRecord,
    moved: Option<OpaqueId>,
    bundle_rank: u8,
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
    /// Commits judged under the initial bundle (`v1`).
    pub v1_commits: u64,
    /// Commits judged under the second bundle deployed mid-run (`v2`).
    pub v2_commits: u64,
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

/// One admitted bundle's transition table and clock metadata, keyed in `Watching::bundles` by its bundle hash.
#[derive(Debug)]
struct BundleSpec {
    table: TransitionTable,
    app: App,
    clocked: BTreeSet<Name>,
    rules_read_the_clock: bool,
    policy_clocked: BTreeSet<Name>,
    stamped: BTreeSet<Name>,
    /// Monotonic deployment rank (1 = v1, 2 = v2) for S-EVOLVE-03 regression detection.
    rank: u8,
}

impl BundleSpec {
    fn from_app(app: App, rank: u8) -> Self {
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
            table: TransitionTable::new(app.clone()),
            app,
            clocked,
            rules_read_the_clock,
            policy_clocked,
            stamped,
            rank,
        }
    }
}

/// Mid-run `v2` deployment progress through the real control actor (`Propose` -> `EndAdmission` -> `Deploy`).
#[derive(Debug, Clone, PartialEq, Eq)]
enum DeployPhase {
    Propose,
    EndAdmission { proposal: u64 },
    Deploy { proposal: u64 },
    Deployed,
}

#[derive(Debug)]
struct SecondVersionDeploy {
    v1_hash: String,
    v2_hash: String,
    v2_verdict: String,
    principal: Principal,
    phase: DeployPhase,
    attempt: u64,
    in_flight: Option<Vec<u8>>,
}

/// The checks of one run.
#[derive(Debug)]
pub struct Watching {
    /// Default bundle hash (used by single-bundle unit tests where `commit.bundle` is empty).
    default_bundle: String,
    /// When true, every commit's `commit.bundle` must name a known entry in `bundles` (strict S-EVOLVE-03 judging).
    strict_bundles: bool,
    /// Known bundles by their hash (`v1`, and `v2` when deploying a second version mid-run).
    bundles: BTreeMap<String, BundleSpec>,
    /// What each actor's machine decides under, by `(bundle_hash, app_key_prefix)`: the authorizer its host makes for it and
    /// the grants it holds (`UnderPolicy::of_the_host`, as `MoveMachine` takes at its start).
    authorizers: BTreeMap<(String, String), UnderPolicy>,
    /// Optional mid-run 2nd-version deploy driver (real `ControlRequest` path via `begin_install`).
    deploy: Option<SecondVersionDeploy>,
    /// What a client may name, which only a commit says.
    records_seen: RecordsSeen,
    /// Each request sent, by its key.
    sent: BTreeMap<String, MoveRequest>,
    pub seen: Seen,
    unread: BTreeSet<(u64, String)>,
    /// Each commit compared already, by its actor and S-LOG-07 chain head (`chain_head(&commit.previous_hash, row)`),
    /// kept whole so a log that starts at its checkpoint is folded from the exact hash-chained commits before it
    /// (S-LOG-10, S-LOG-07).
    judged: BTreeMap<(String, Vec<u8>), Compared>,
    /// Each log row any node committed (`Event::Committed`), restored or showed, by actor and S-LOG-07 chain head, kept
    /// past the trim of a checkpoint that took it out: a commit can be taken out before any look reads it, and is
    /// resolved by `previous_hash` and judged from here (S-LOG-10, S-LOG-07).
    held: BTreeMap<(String, Vec<u8>), Vec<u8>>,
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
        let mut bundles = BTreeMap::new();
        bundles.insert(String::new(), BundleSpec::from_app(app, 1));
        Self {
            default_bundle: String::new(),
            strict_bundles: false,
            bundles,
            authorizers: BTreeMap::new(),
            deploy: None,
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

    /// Multi-bundle checks with a mid-run 2nd-version deploy through the real control actor and `BundleStore` path:
    /// every commit is judged by its exact `commit.bundle`, unknown bundle hashes fail the run, and per-actor bundle
    /// adoption is strictly monotonic (`S-EVOLVE-03`, never regressing `v2 -> v1`).
    pub fn over_versions(
        (v1_hash, v1_app): (String, App),
        (v2_hash, v2_app, v2_verdict): (String, App, String),
        records_seen: RecordsSeen,
    ) -> Self {
        let mut bundles = BTreeMap::new();
        bundles.insert(v1_hash.clone(), BundleSpec::from_app(v1_app, 1));
        bundles.insert(v2_hash.clone(), BundleSpec::from_app(v2_app, 2));
        let principal = Principal::verified(
            CallerKind::Person,
            OpaqueId::new("person-0".to_owned()),
            Some(OpaqueId::new("person-0".to_owned())),
        );
        Self {
            default_bundle: v1_hash.clone(),
            strict_bundles: true,
            bundles,
            authorizers: BTreeMap::new(),
            deploy: Some(SecondVersionDeploy {
                v1_hash,
                v2_hash,
                v2_verdict,
                principal,
                phase: DeployPhase::Propose,
                attempt: 0,
                in_flight: None,
            }),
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

    fn resolve_bundle<'a>(&'a self, bundle: &'a str) -> Result<(&'a str, &'a BundleSpec), String> {
        if let Some(spec) = self.bundles.get(bundle) {
            return Ok((bundle, spec));
        }
        if !self.strict_bundles
            && let Some(spec) = self.bundles.get(&self.default_bundle)
        {
            return Ok((self.default_bundle.as_str(), spec));
        }
        Err(format!("commit names unknown bundle {bundle:?}"))
    }

    /// The authorizer this actor's machine decides under for this bundle, made the first time `(bundle, scope)` is met.
    fn authorizer_ready(&mut self, bundle: &str, actor: &str) {
        if let Some(scope) = app_scope_of(actor)
            && let Some(spec) = self.bundles.get(bundle)
        {
            let app = &spec.app;
            self.authorizers
                .entry((bundle.to_owned(), scope.app_key_prefix()))
                .or_insert_with(|| UnderPolicy::of_the_host(&CedarAuthorizers, app, &scope));
        }
    }

    /// The authorizer this actor's machine decides under for this bundle, once [`Self::authorizer_ready`] has made it.
    fn authorizer_for(&self, bundle: &str, actor: &str) -> Option<&UnderPolicy> {
        self.authorizers
            .get(&(bundle.to_owned(), app_scope_of(actor)?.app_key_prefix()))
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
        bundle: &str,
        actor: &str,
        request: &MoveRequest,
        (cause, now_is_the_kernels): (Cause, bool),
        now: &Time,
        records: &ActorRecords,
    ) -> Result<Moved, RefusedFor> {
        let Some(spec) = self.bundles.get(bundle) else {
            return Err(RefusedFor::EngineError {
                why: format!("unknown bundle {bundle:?}"),
            });
        };
        let authorizer = self
            .authorizer_for(bundle, actor)
            .ok_or_else(|| RefusedFor::EngineError {
                why: format!("{actor} is served in no app scope, so no authorizer decides for it"),
            })?;
        // Match MoveMachine::policy_first (S-AUTH-02, S-POLICY-11): an anonymous caller never acts under an app's
        // policy, decided before action lookup or input schema checks.
        if !authorizer.authority().lets_act(&request.principal) {
            return Err(RefusedFor::PolicyRefused);
        }
        let Some(declared) = spec.table.app().action(&request.set, &request.action) else {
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
            let in_order = if now_is_the_kernels || !spec.stamped.contains(&request.action) {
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
        let first = asked_first(
            &spec.table,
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
        match step(&spec.table, records, &one) {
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
    fn move_behind(
        &mut self,
        bundle: &str,
        commit: &CommitRecord,
        fold: &Fold,
    ) -> Result<Option<(MoveRequest, Cause)>, String> {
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
                let (_, spec) = self.resolve_bundle(bundle)?;
                fire_behind(spec.table.app(), commit, fold).map(|fire| Some((fire, cause)))
            }
            Cause::IntentDelivery | Cause::Message | Cause::ModuleAnswer | Cause::EffectAnswer => {
                self.seen.delivered += 1;
                Ok(None)
            }
        }
    }

    /// This commit is what the step says of its move, on the records before it, under `bundle`.
    fn commit_is_what_the_step_says(
        &mut self,
        bundle: &str,
        actor: &str,
        commit: &CommitRecord,
        fold: &Fold,
    ) -> Result<Option<OpaqueId>, String> {
        let Some((asked, cause)) = self.move_behind(bundle, commit, fold)? else {
            return Ok(None);
        };
        if asked.action != commit.action {
            return Err(format!(
                "its commit is of {} and the move behind it asked for {}",
                commit.action.as_str(),
                asked.action.as_str()
            ));
        }
        self.authorizer_ready(bundle, actor);
        match self.step_says(bundle, actor, &asked, (cause, true), &commit.commit_time, &fold.records) {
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
    fn group_tables(spec: &BundleSpec, tables: &Tables<Value>, record: &Name) -> Tables<Value> {
        let app = spec.table.app();
        let mut all = tables.clone();
        for declared in &app.records {
            if app.same_group(&declared.name, record) {
                all.entry(declared.name.clone())
                    .or_insert_with(|| Value::Map(Default::default()));
            }
        }
        all
    }

    /// Each rule the app's table generates a check from holds of what this commit left, under `bundle`.
    fn rules_hold(&self, bundle: &str, before: &Fold, after: &Fold, commit: &CommitRecord) -> Result<(), String> {
        let Some(first) = commit.written.first() else {
            return Ok(());
        };
        let (_, spec) = self.resolve_bundle(bundle)?;
        let app = spec.table.app();
        let next = Self::group_tables(spec, &after.tables, &first.record);
        let was = Self::group_tables(spec, &before.tables, &first.record);
        let (now, who) = (&commit.commit_time, &commit.principal);
        for check in spec.table.checks() {
            let holds = match check.over() {
                CheckOver::EachRecordWritten { record } => {
                    commit.written.iter().filter(|one| one.record == *record).all(|one| {
                        let row = Value::Record(one.fields.clone().into());
                        let id = Value::Id {
                            record: one.record.clone(),
                            id: one.id.clone(),
                        };
                        rule_reads_true(&spec.table, check.holds(), &next, Some((&row, &id)), now, who)
                    })
                }
                CheckOver::NextTables { group } => {
                    group
                        .as_ref()
                        .is_some_and(|group| !app.same_group(group, &first.record))
                        || rule_reads_true(&spec.table, check.holds(), &next, None, now, who)
                }
                CheckOver::BeforeAndAfter { group } => {
                    !app.same_group(group, &first.record)
                        || step_rule_reads_true(&spec.table, check.holds(), (&was, &next), now, who)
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
        let first_prev = first.previous_hash.clone();
        self.hold(actor, rows);
        // Any commit before this checkpoint that no look read before it was taken out is walked back along its exact
        // S-LOG-07 hash chain (`previous_hash`) from `held` until reaching a commit already in `judged` (or position 0).
        let (start, parent_head, taken_out) = self.unjudged_before(node, actor, at_checkpoint, &first_prev)?;
        let (mut fold, mut prev_head, mut keys) = self.replayed(node, actor, start, &parent_head)?;
        let combined = taken_out
            .iter()
            .map(|(key, row, record)| (key.as_slice(), row.as_slice(), record))
            .chain(
                commits
                    .iter()
                    .map(|(key, row, record)| (key.as_slice(), row.as_slice(), record)),
            );
        for (at, (key, row, record)) in combined.enumerate() {
            let expected = u64::try_from(at).ok().and_then(|at| start.checked_add(at));
            if expected != Some(record.position) || key != log_key(record.position).as_slice() {
                return Err(format!(
                    "{actor} on node {node}: row {at} under {} holds position {}",
                    String::from_utf8_lossy(key),
                    record.position
                ));
            }
            if record.previous_hash != prev_head {
                return Err(format!(
                    "{actor} on node {node}: commit at position {} does not chain from the commit before it",
                    record.position
                ));
            }
            if let CommitKey::Caller(key) = &record.key
                && !keys.insert(key.clone())
            {
                return Err(format!(
                    "{actor} on node {node}: the key {key} is in two commits of one log"
                ));
            }
            let (bundle_key, bundle_rank) = {
                let (key, spec) = self
                    .resolve_bundle(&record.bundle)
                    .map_err(|why| format!("{actor} on node {node}, at {}: {why}", record.position))?;
                (key.to_owned(), spec.rank)
            };
            if bundle_rank < fold.max_bundle_rank {
                return Err(format!(
                    "{actor} on node {node}, at {}: S-EVOLVE-03 violated: commit under bundle {:?} (rank {bundle_rank}) regressed after rank {}",
                    record.position, record.bundle, fold.max_bundle_rank
                ));
            }
            let head = chain_head(&record.previous_hash, row);
            let fresh = !self.judged.contains_key(&(actor.to_owned(), head.clone()));
            let moved = self
                .moved_by(&bundle_key, record, &fold)
                .map_err(|why| format!("{actor} on node {node}, at {}: {why}", record.position))?;
            let mut after = fold.clone();
            after.take(record, moved.clone(), bundle_rank);
            if fresh {
                self.seen.commits += 1;
                if bundle_rank == 1 {
                    self.seen.v1_commits += 1;
                } else {
                    self.seen.v2_commits += 1;
                }
                self.seen.actions.insert(record.action.clone());
                self.seen.give_ups +=
                    u64::from(matches!(record.cause, CommitCause::Kernel(KernelCause::GiveUp { .. })));
                for written in &record.written {
                    self.seen.records.insert((written.record.clone(), written.id.clone()));
                }
                if let Some(spec) = self.bundles.get(&bundle_key) {
                    self.records_seen.saw(spec.table.app(), actor, record);
                }
                self.commit_is_what_the_step_says(&bundle_key, actor, record, &fold)
                    .and_then(|_| self.rules_hold(&bundle_key, &fold, &after, record))
                    .map_err(|why| format!("{actor} on node {node}, at {}: {why}", record.position))?;
                let state = (after.records.clone(), after.last_time.clone(), bundle_key.clone());
                self.states
                    .entry((actor.to_owned(), record.position))
                    .or_default()
                    .push(state);
            }
            self.judged
                .entry((actor.to_owned(), head.clone()))
                .or_insert_with(|| Compared {
                    position: record.position,
                    commit: record.clone(),
                    moved,
                    bundle_rank,
                });
            prev_head = head;
            fold = after;
        }
        Ok(())
    }

    /// Keeps each log row of this actor under its S-LOG-07 chain head (`held`), so competing forks at one position
    /// never overwrite each other and a commit taken out behind a checkpoint before any look read it is resolved by
    /// `previous_hash` (S-LOG-10, S-LOG-07).
    fn hold(&mut self, actor: &str, rows: &[(Vec<u8>, Vec<u8>)]) {
        for (key, row) in rows {
            if !key.starts_with(LOG_PREFIX) {
                continue;
            }
            if let Ok(record) = CommitRecord::from_row(row) {
                let head = chain_head(&record.previous_hash, row);
                self.held.insert((actor.to_owned(), head), row.clone());
            }
        }
    }

    /// Walks backwards along the S-LOG-07 hash chain from a log starting at `at_checkpoint` (whose first commit names
    /// `first_prev`) until hitting a commit already in `judged` at `pos - 1` with matching chain head, or position 0.
    /// Returns `(start, parent_head, taken_out)` where `taken_out` holds the unjudged commits in `start..at_checkpoint`
    /// in ascending order. Fails loudly if any link in the chain before `at_checkpoint` is neither judged nor held.
    fn unjudged_before(
        &self,
        node: u64,
        actor: &str,
        at_checkpoint: u64,
        first_prev: &[u8],
    ) -> Result<PrefixBefore, String> {
        let mut pos = at_checkpoint;
        let mut want_prev = first_prev.to_vec();
        let mut unjudged = Vec::new();
        while pos > 0 {
            let before = pos - 1;
            if self
                .judged
                .get(&(actor.to_owned(), want_prev.clone()))
                .is_some_and(|judged| judged.position == before)
            {
                break;
            }
            let Some(row) = self.held.get(&(actor.to_owned(), want_prev.clone())) else {
                return Err(format!(
                    "{actor} on node {node}: its log starts at its checkpoint at position {at_checkpoint}, past \
                     commits this run never judged and no node was heard committing on its chain"
                ));
            };
            let record = CommitRecord::from_row(row)
                .map_err(|why| format!("{actor} on node {node}: a row it committed does not read: {why:?}"))?;
            if record.position != before {
                return Err(format!(
                    "{actor} on node {node}: its log's chain before position {pos} names a commit at position {}",
                    record.position
                ));
            }
            want_prev = record.previous_hash.clone();
            unjudged.push((log_key(before), row.clone(), record));
            pos = before;
        }
        unjudged.reverse();
        Ok((pos, want_prev, unjudged))
    }

    /// The fold, chain head and caller keys of this actor's log before `start`, from the exact hash-chained commits
    /// this run judged ending at `parent_head`, folded again and not judged again: none at 0. A start past commits this
    /// run never judged on this chain, or a chain whose position 0 carries a non-empty previous hash, is refused
    /// (S-LOG-10, S-LOG-07).
    fn replayed(&self, node: u64, actor: &str, start: u64, parent_head: &[u8]) -> Result<Replayed, String> {
        let mut fold = Fold::default();
        let mut keys = BTreeSet::new();
        if start == 0 {
            if !parent_head.is_empty() {
                return Err(format!(
                    "{actor} on node {node}: its commit at position 0 names a non-empty previous hash"
                ));
            }
            return Ok((fold, Vec::new(), keys));
        }
        let mut chain = Vec::new();
        let mut at_pos = start - 1;
        let mut at_head = parent_head.to_vec();
        loop {
            let Some(judged) = self
                .judged
                .get(&(actor.to_owned(), at_head))
                .filter(|judged| judged.position == at_pos)
            else {
                return Err(format!(
                    "{actor} on node {node}: the history its checkpoint at {start} follows is not whole in what this \
                     run judged"
                ));
            };
            chain.push(judged);
            if judged.position == 0 {
                if !judged.commit.previous_hash.is_empty() {
                    return Err(format!(
                        "{actor} on node {node}: the history its checkpoint at {start} follows starts at position 0 \
                         with a non-empty previous hash"
                    ));
                }
                break;
            }
            at_pos -= 1;
            at_head = judged.commit.previous_hash.clone();
        }
        for judged in chain.into_iter().rev() {
            if let CommitKey::Caller(key) = &judged.commit.key {
                keys.insert(key.clone());
            }
            fold.take(&judged.commit, judged.moved.clone(), judged.bundle_rank);
        }
        Ok((fold, parent_head.to_vec(), keys))
    }

    /// The record this commit moved: a request's is what the workload sent, a fire's what armed it, and any other move's,
    /// an intent's, a message's, a module's or an effect's answer, the one it writes first, as the kernel reads a log,
    /// since a move writes its own record first. Where it names the commit of its log that asked for it, the row it writes
    /// first must be the record that commit named, as the kernel asks it there. So a timer any move armed fires on the
    /// record that move moved, as the kernel arms it. A commit of the kernel's own moved no record.
    fn moved_by(&mut self, bundle: &str, commit: &CommitRecord, fold: &Fold) -> Result<Option<OpaqueId>, String> {
        match commit.cause {
            CommitCause::Move(Cause::Request) => {
                let CommitKey::Caller(key) = &commit.key else {
                    return Ok(None);
                };
                Ok(self.sent.get(key).map(|sent| sent.record.clone()))
            }
            CommitCause::Move(Cause::TimerFire) => {
                let (_, spec) = self.resolve_bundle(bundle)?;
                fire_behind(spec.table.app(), commit, fold).map(|fire| Some(fire.record))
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

    fn guard_reads_a_table(&self, bundle: &str, set: &Name, action: &Name) -> bool {
        self.bundles
            .get(bundle)
            .and_then(|spec| spec.table.app().action(set, action))
            .is_some_and(|declared| {
                declared
                    .guard
                    .iter()
                    .any(|link| !temper_step::rule_checks::Reads::of(&link.condition).tables.is_empty())
            })
    }

    /// Whether what decides this refusal reads the clock, so the step can't be asked what it said: a refusal is decided
    /// on what each part before it let through, so one after a clocked guard hangs on the clock as the guard does, and
    /// one after a clocked policy as the policy does.
    fn hangs_on_the_clock(&self, bundle: &str, action: &Name, reason: &RefusedFor) -> bool {
        let Some(spec) = self.bundles.get(bundle) else {
            return false;
        };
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
        (reads_what && (spec.rules_read_the_clock || spec.clocked.contains(action)))
            || (past_the_guard && spec.clocked.contains(action))
            || (after_the_policy && spec.policy_clocked.contains(action))
    }

    /// Whether this is the kernel's import order check refusing an import with a stamped key, its schema passing: that
    /// check reads the time the kernel stamped in, which a refusal's comparison never hears. Any other bad input of it,
    /// its schema's or its route's, is compared.
    fn past_a_stamped_schema(&self, bundle: &str, request: &MoveRequest, reason: &RefusedFor) -> bool {
        let Some(spec) = self.bundles.get(bundle) else {
            return false;
        };
        let RefusedFor::BadInput { why } = reason else {
            return false;
        };
        if !spec.stamped.contains(&request.action) {
            return false;
        }
        let Some(declared) = spec.table.app().action(&request.set, &request.action) else {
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
        bundle: &str,
        asked: &MoveRequest,
        reason: &RefusedFor,
        now: &Time,
        said: Option<&RefusedFor>,
    ) -> bool {
        let Some(spec) = self.bundles.get(bundle) else {
            return false;
        };
        let last = ImportedTime::Last.input();
        let after_now = InputRefusal {
            key: String::from(last.as_str()),
            reason: InputRefusalReason::OutOfOrder,
        };
        let imported = spec.table.app().action(&asked.set, &asked.action);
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
        let bundle_keys: Vec<String> = self.bundles.keys().cloned().collect();
        for one in std::mem::take(&mut self.refusals) {
            for bundle in &bundle_keys {
                self.authorizer_ready(bundle, &one.actor);
            }
            let starts: Vec<ReadAs> = bundle_keys
                .iter()
                .map(|bundle| (ActorRecords::new(), None, bundle.clone()))
                .collect();
            let states = match one.decided_on {
                None => Some(starts.as_slice()),
                Some(position) => self.states.get(&(one.actor.clone(), position)).map(Vec::as_slice),
            };
            let Some(states) = states else {
                self.refusals.push(one);
                continue;
            };
            if states.iter().any(|(_, _, bundle)| {
                self.hangs_on_the_clock(bundle, &one.asked.action, &one.reason)
                    || self.past_a_stamped_schema(bundle, &one.asked, &one.reason)
                    || (matches!(one.reason, RefusedFor::PolicyRefused)
                        && self.guard_reads_a_table(bundle, &one.asked.set, &one.asked.action))
            }) {
                continue;
            }
            self.seen.refusals_compared += 1;
            let told = |(records, last, bundle): &ReadAs| {
                let now = last
                    .clone()
                    .unwrap_or_else(|| Time(temper_ir::values::Int::from_i128(0)));
                let said = self
                    .step_says(bundle, &one.actor, &one.asked, (Cause::Request, false), &now, records)
                    .err();
                said == Some(one.reason.clone())
                    || self.last_move_after_now(bundle, &one.asked, &one.reason, &now, said.as_ref())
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

    /// Advances the real `ControlRequest` mid-run `v2` deployment when the control actor answers.
    fn control_answered(&mut self, body: &[u8], reply: &[u8]) {
        let Some(deploy) = self.deploy.as_mut() else {
            return;
        };
        if deploy.in_flight.as_deref() != Some(body) {
            return;
        }
        deploy.in_flight = None;
        let Ok(control_reply) = ControlReply::from_bytes(reply) else {
            return;
        };
        match (&deploy.phase, control_reply) {
            (DeployPhase::Propose, ControlReply::Proposed { position }) => {
                deploy.phase = DeployPhase::EndAdmission { proposal: position };
            }
            (
                DeployPhase::EndAdmission { proposal },
                ControlReply::Admission {
                    outcome: AdmissionOutcome::Admitted,
                    ..
                },
            ) => {
                deploy.phase = DeployPhase::Deploy { proposal: *proposal };
            }
            (DeployPhase::EndAdmission { .. }, ControlReply::Admission { .. }) => {
                // Proposal ended Unknown (e.g. holder crashed mid-admission); propose again cleanly.
                deploy.phase = DeployPhase::Propose;
            }
            (DeployPhase::Deploy { .. }, ControlReply::Committed { .. }) => {
                deploy.phase = DeployPhase::Deployed;
            }
            (DeployPhase::Deploy { .. }, ControlReply::Conflict { head, .. }) if head == deploy.v2_hash => {
                deploy.phase = DeployPhase::Deployed;
            }
            _ => {}
        }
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
    if is_index_actor_name(actor) || is_index_actor(mint_running(actor).ok().as_ref()) {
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
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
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
                if actor != CONTROL_ACTOR {
                    self.unread.insert((*node, actor.clone()));
                    if let Some(body) = body {
                        self.ran_in.insert((actor.clone(), body.clone()), *epoch);
                    }
                }
            }
            Event::Restored {
                node,
                actor,
                epoch,
                rows,
            } => {
                if actor != CONTROL_ACTOR {
                    self.unread.insert((*node, actor.clone()));
                    self.hold(actor, rows);
                    self.restored(*node, actor, *epoch, rows)?;
                }
            }
            // Each commit's rows, as it commits, so one a later commit's checkpoint takes out before a look reads it is
            // still judged (S-LOG-10, t-v2-actor-db-cap).
            Event::Committed { actor, made, .. } => {
                if actor != CONTROL_ACTOR {
                    self.hold(actor, made);
                }
            }
            Event::Answered { actor, body, reply, .. } => {
                if actor == CONTROL_ACTOR {
                    self.control_answered(body, reply);
                } else {
                    self.reply = Some(reply.clone());
                    self.answered(actor, body, reply)?;
                }
            }
            Event::NotAnswered { actor, body, error, .. } => {
                if actor == CONTROL_ACTOR {
                    if let Some(deploy) = self.deploy.as_mut()
                        && deploy.in_flight.as_deref() == Some(body.as_slice())
                    {
                        deploy.in_flight = None;
                    }
                } else {
                    *self.seen.why_not.entry(error.chars().take(60).collect()).or_default() += 1;
                    self.not_answered = Some(error.clone());
                    self.seen.not_answered += 1;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn in_node(&mut self, _node: &NodeView<'_>) -> Result<(), String> {
        Ok(())
    }

    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        for node in world.nodes() {
            for actor in node.actors() {
                if actor == CONTROL_ACTOR || !self.unread.contains(&(node.id(), actor.clone())) {
                    continue;
                }
                let rows = match node.rows_or_failure(&actor, LOG_PREFIX) {
                    Ok(Some(rows)) => rows,
                    Ok(None) => continue,
                    Err(ReadFailure::Damaged(_)) if world.disk_damaged(node.id()) => continue,
                    Err(ReadFailure::Storage(f))
                        if f.kind == StoreFailureKind::DiskRefused && world.reads_failing(node.id()) =>
                    {
                        continue;
                    }
                    Err(ReadFailure::Poisoned(f) | ReadFailure::Storage(f) | ReadFailure::Damaged(f)) => {
                        return Err(f.said);
                    }
                };
                // A log that starts past 0 is read with the checkpoint rows beside it, where it must start (S-LOG-10,
                // t-v2-actor-db-cap); while they don't read under an injected disk/read fault, the log waits for the
                // next look, as an unread log does. Unprovoked corruption or refusal fails immediately.
                let past_0 = rows.first().is_some_and(|(key, _)| *key != log_key(0));
                let checkpoints: Vec<Vec<u8>> = if past_0 {
                    let beside = match node.rows_or_failure(&actor, CHECKPOINT_ROWS) {
                        Ok(Some(beside)) => beside,
                        Ok(None) => continue,
                        Err(ReadFailure::Damaged(_)) if world.disk_damaged(node.id()) => continue,
                        Err(ReadFailure::Storage(f))
                            if f.kind == StoreFailureKind::DiskRefused && world.reads_failing(node.id()) =>
                        {
                            continue;
                        }
                        Err(ReadFailure::Poisoned(f) | ReadFailure::Storage(f) | ReadFailure::Damaged(f)) => {
                            return Err(f.said);
                        }
                    };
                    beside.into_iter().map(|(key, _)| key).collect()
                } else {
                    vec![]
                };
                self.unread.remove(&(node.id(), actor.clone()));
                self.read_log(node.id(), &actor, &rows, &checkpoints)?;
            }
        }
        self.compare_refusals()
    }

    fn begin_install(&mut self, _rng: &mut Schedule) -> Option<Request> {
        if self.seen.v1_commits == 0 {
            return None;
        }
        let deploy = self.deploy.as_mut()?;
        if deploy.in_flight.is_some() || deploy.phase == DeployPhase::Deployed {
            return None;
        }
        deploy.attempt = deploy.attempt.saturating_add(1);
        let attempt = deploy.attempt;
        let control_req = match deploy.phase {
            DeployPhase::Propose => ControlRequest::Propose {
                bundle: deploy.v2_hash.clone(),
                parent: deploy.v1_hash.clone(),
                principal: deploy.principal.clone(),
                key: format!("seed-v2-propose-{attempt}"),
                source: None,
            },
            DeployPhase::EndAdmission { proposal } => ControlRequest::EndAdmission {
                proposal,
                verdict: deploy.v2_verdict.clone(),
            },
            DeployPhase::Deploy { proposal } => ControlRequest::Deploy {
                proposal,
                principal: deploy.principal.clone(),
                key: format!("seed-v2-deploy-{proposal}"),
            },
            DeployPhase::Deployed => return None,
        };
        let body = control_req.to_bytes().ok()?;
        deploy.in_flight = Some(body.clone());
        Some(Request {
            actor: CONTROL_ACTOR.to_owned(),
            body,
        })
    }

    fn installing(&self, _world: &World<'_>) -> bool {
        let Some(deploy) = self.deploy.as_ref() else {
            return false;
        };
        deploy.in_flight.is_some() || (deploy.phase == DeployPhase::Deployed && self.seen.v2_commits == 0)
    }
}

#[cfg(test)]
fn test_name(s: &str) -> Name {
    Name::parse(s).expect("valid test name")
}

#[cfg(test)]
fn test_person() -> temper_ir::kinds::principal::Principal {
    use temper_ir::kinds::principal::{CallerKind, Principal};
    Principal::verified(
        CallerKind::Person,
        OpaqueId::new("person-1".to_owned()),
        Some(OpaqueId::new("person-1".to_owned())),
    )
}

#[cfg(test)]
fn test_plain_field(field: &str, ty: temper_ir::values::Type) -> temper_ir::kinds::record::Field {
    temper_ir::kinds::record::Field {
        name: test_name(field),
        ty,
        index: false,
        server_derived: false,
        personal_to: None,
        initial: None,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    }
}

#[cfg(test)]
fn test_minimal_app() -> App {
    use temper_ir::kinds::action::{Action, Effect, Target};
    use temper_ir::kinds::expr::Expr;
    use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, Who};
    use temper_ir::kinds::principal::CallerKind;
    use temper_ir::kinds::record::Record;
    use temper_ir::schema::{InputKey, InputSchema};
    use temper_ir::sorted::SortedMap;
    use temper_ir::values::Type;

    let item = test_name("Item");
    let open = test_name("Open");
    let note = test_name("note");
    let status_ty = Type::Sum(SortedMap::from_iter([(open.clone(), None)]));
    let note_input = InputSchema {
        keys: vec![InputKey {
            name: note.clone(),
            ty: Type::Text,
            source: InputSource::Caller,
        }],
    };
    let open_val = Value::Sum {
        variant: open.clone(),
        payload: None,
    };
    let permit = |act: &str| Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Person),
        what: What::Moves {
            record: RecordRef(item.clone()),
            actions: vec![ActionRef(test_name(act))],
        },
        condition: None,
    };
    App {
        records: vec![Record {
            name: item.clone(),
            fields: vec![
                test_plain_field("status", status_ty),
                test_plain_field("note", Type::Text),
                test_plain_field("created", Type::Time),
                test_plain_field("updated", Type::Time),
            ],
            status: test_name("status"),
            status_sentences: SortedMap::default(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        actions: vec![
            Action {
                name: test_name("add"),
                record: item.clone(),
                sources: Sources::Absent,
                input: note_input.clone(),
                guard: vec![],
                effects: vec![
                    Effect::Set {
                        on: Target::This,
                        field: test_name("status"),
                        value: Expr::Literal(open_val),
                    },
                    Effect::Set {
                        on: Target::This,
                        field: note.clone(),
                        value: Expr::Input(note.clone()),
                    },
                ],
                follow_ons: vec![],
                published: false,
                sentence: None,
            },
            Action {
                name: test_name("set"),
                record: item.clone(),
                sources: Sources::Statuses(vec![open.clone()]),
                input: note_input,
                guard: vec![],
                effects: vec![Effect::Set {
                    on: Target::This,
                    field: note.clone(),
                    value: Expr::Input(note),
                }],
                follow_ons: vec![],
                published: false,
                sentence: None,
            },
            Action {
                name: test_name("keep"),
                record: item.clone(),
                sources: Sources::Statuses(vec![open]),
                input: InputSchema { keys: vec![] },
                guard: vec![],
                effects: vec![],
                follow_ons: vec![],
                published: false,
                sentence: None,
            },
        ],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![permit("add"), permit("set"), permit("keep")],
        },
        limits: vec![],
    }
}

#[cfg(test)]
fn test_stepped_row(
    watching: &mut Watching,
    before: &ActorRecords,
    position: u64,
    action: &str,
    key: &str,
    note_val: Option<&str>,
    previous_hash: Vec<u8>,
) -> (Vec<u8>, Vec<u8>, Vec<u8>, ActorRecords) {
    use temper_ir::values::Int;
    use temper_kernel::commit::WrittenRecord;

    let input = note_val
        .map(|val| vec![("note".to_owned(), Value::Text(val.into()))])
        .unwrap_or_default();
    let req = MoveRequest {
        set: test_name("Item"),
        action: test_name(action),
        record: OpaqueId::new("item-1".to_owned()),
        input,
        principal: test_person(),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    };
    watching.sent.insert(key.to_owned(), req.clone());
    let now = Time(Int::from_i128(i128::from(position + 1) * 10));
    let spec = watching.bundles.get(&watching.default_bundle).expect("default bundle");
    let declared = spec.table.app().action(&req.set, &req.action).expect("declared action");
    let server = ServerValues {
        principal: req.principal.clone(),
        commit_time: now.clone(),
        stored_bytes: None,
    };
    let checked = declared.input.check_request(&req.input, &server).expect("valid input");
    let one = Move {
        set: declared.record.clone(),
        action: req.action.clone(),
        record: req.record.clone(),
        input: checked,
        now: now.clone(),
        principal: req.principal.clone(),
        cause: Cause::Request,
    };
    let StepOutcome::Applied(moved) = step(&spec.table, before, &one) else {
        panic!("test step {action} at {position} must apply");
    };
    let next_records = moved.next_records().clone();
    let written: Vec<WrittenRecord> = moved
        .written()
        .iter()
        .map(|(record, id)| {
            let Value::Id { id, .. } = id else {
                panic!("written id");
            };
            WrittenRecord {
                record: record.clone(),
                id: id.clone(),
                fields: next_records.record(record, id).unwrap_or_default(),
            }
        })
        .collect();
    let record = CommitRecord {
        position,
        action: req.action,
        cause: CommitCause::Move(Cause::Request),
        principal: req.principal,
        commit_time: now,
        written,
        key: CommitKey::Caller(key.to_owned()),
        params_digest: vec![],
        bundle: String::new(),
        control_position: 0,
        platform_positions: vec![],
        follow_ons: vec![],
        follow_on_keys: vec![],
        next_due: None,
        trace_context: vec![],
        refused: None,
        fired: None,
        caused_by: None,
        claims: vec![],
        message_outcome: None,
        asked_effects: vec![],
        effect_journal: vec![],
        previous_hash,
        asked_modules: vec![],
        module_journal: vec![],
        egress_journal: vec![],
        moved: Some((test_name("Item"), OpaqueId::new("item-1".to_owned()))),
        standing: CauseStanding::MayChangeApps,
    };
    let row = record.to_row().expect("encode commit row");
    let head = chain_head(&record.previous_hash, &row);
    (log_key(position), row, head, next_records)
}

#[test]
fn checkpoint_takeover_follows_hash_chain_across_fork() {
    let mut watching = Watching::over(test_minimal_app(), RecordsSeen::default());
    let actor = "Item-item-1";
    let empty = ActorRecords::new();

    let (k0, r0, h0, s0) = test_stepped_row(&mut watching, &empty, 0, "add", "k0", Some("init"), vec![]);
    // Node 2 locally commits fork A at pos 1 under key "k-dup", later lost before durable upload.
    let (k1a, r1a, _h1a, _s1a) = test_stepped_row(&mut watching, &s0, 1, "set", "k-dup", Some("fork-a"), h0.clone());
    watching
        .read_log(2, actor, &[(k0.clone(), r0.clone()), (k1a, r1a)], &[])
        .expect("node 2 fork A judges cleanly");

    // Node 1 takes over from pos 0 and commits canonical branch B at pos 1 under "k-other".
    let (k1b, r1b, h1b, s1b) = test_stepped_row(&mut watching, &s0, 1, "set", "k-other", Some("branch-b"), h0);
    watching
        .read_log(1, actor, &[(k0, r0), (k1b, r1b)], &[])
        .expect("node 1 branch B judges cleanly");

    // Node 1 receives retried "k-dup", commits pos 2 + checkpoint/2 trimming 0..=1.
    let (k2, r2, _h2, _s2) = test_stepped_row(&mut watching, &s1b, 2, "set", "k-dup", Some("branch-b-2"), h1b);
    watching
        .read_log(1, actor, &[(k2.clone(), r2.clone())], &[checkpoint_key(2)])
        .expect("node 1 checkpoint at pos 2 judges cleanly");

    // Node 2 takes over and restores checkpoint/2 + pos 2: must follow branch B via previous_hash,
    // NOT node 2's discarded fork A (which already contained "k-dup").
    watching
        .read_log(2, actor, &[(k2, r2)], &[checkpoint_key(2)])
        .expect("node 2 takeover at checkpoint/2 must follow hash chain, not stale local fork");
}

#[test]
fn checkpoint_judges_unjudged_held_commit_over_discarded_judged_fork() {
    let mut watching = Watching::over(test_minimal_app(), RecordsSeen::default());
    let actor = "Item-item-1";
    let empty = ActorRecords::new();

    let (k0, r0, h0, s0) = test_stepped_row(&mut watching, &empty, 0, "add", "k0", Some("init"), vec![]);
    // Node 2 judges a discarded epoch's pos 1 ("stale").
    let (k1a, r1a, _h1a, _s1a) = test_stepped_row(&mut watching, &s0, 1, "set", "k-stale", Some("stale"), h0.clone());
    watching
        .read_log(2, actor, &[(k0, r0), (k1a, r1a)], &[])
        .expect("discarded pos 1 judges cleanly");

    // Next epoch restores pos 0, commits a new live pos 1 ("live") recorded only via hold (not yet read_log'd),
    // then immediately checkpoints at pos 2 (`keep`, preserving "live") trimming 0..=1.
    let (k1b, r1b, h1b, s1b) = test_stepped_row(&mut watching, &s0, 1, "set", "k-live", Some("live"), h0);
    watching.hold(actor, &[(k1b, r1b)]);
    let (k2, r2, _h2, _s2) = test_stepped_row(&mut watching, &s1b, 2, "keep", "k-keep", None, h1b);

    // Must walk back via previous_hash into `held`, judge live pos 1 ("live"), and judge pos 2 against "live".
    watching
        .read_log(2, actor, &[(k2, r2)], &[checkpoint_key(2)])
        .expect("checkpoint at pos 2 must judge unjudged live pos 1 from held instead of splicing discarded pos 1");
    assert_eq!(watching.seen.commits, 4, "all four unique commits must be judged");
}

#[test]
fn checkpoint_and_log_reject_mismatched_previous_hash() {
    let mut watching = Watching::over(test_minimal_app(), RecordsSeen::default());
    let actor = "Item-item-1";
    let empty = ActorRecords::new();

    let (k0, r0, h0, s0) = test_stepped_row(&mut watching, &empty, 0, "add", "k0", Some("init"), vec![]);
    let (k1, r1, _h1, s1) = test_stepped_row(&mut watching, &s0, 1, "set", "k1", Some("v1"), h0);
    watching
        .read_log(1, actor, &[(k0.clone(), r0.clone()), (k1, r1)], &[])
        .expect("initial log judges cleanly");

    // Sub-case A: checkpoint at pos 2 naming a previous_hash that matches no judged or held commit fails loudly.
    let (k2_bad, r2_bad, _, _) = test_stepped_row(&mut watching, &s1, 2, "keep", "k2-bad", None, vec![0xde; 32]);
    let err = watching
        .read_log(1, actor, &[(k2_bad, r2_bad)], &[checkpoint_key(2)])
        .expect_err("checkpoint with mismatched previous_hash must fail");
    assert!(
        err.contains("never judged and no node was heard committing on its chain"),
        "unexpected error: {err}"
    );

    // Sub-case B: contiguous log from pos 0 whose pos 1 breaks the hash chain fails loudly.
    let (k1_bad, r1_bad, _, _) = test_stepped_row(&mut watching, &s0, 1, "set", "k1-bad", Some("bad"), vec![0xad; 32]);
    let err = watching
        .read_log(3, actor, &[(k0, r0), (k1_bad, r1_bad)], &[])
        .expect_err("broken previous_hash in contiguous log must fail");
    assert!(
        err.contains("does not chain from the commit before it"),
        "unexpected error: {err}"
    );
}
