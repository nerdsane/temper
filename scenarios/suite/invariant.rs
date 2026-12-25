//! What the suite judges a run by. An invariant is checked after every step of a run, and reads only what an outside
//! observer could see: the answers the one client heard, the bucket's files, and each node's log as it serves it. Never
//! the simulator's private state. Each names the SPEC promises it holds (`covers`), for run/unit-notes/suite-coverage.md.
#![expect(
    dead_code,
    reason = "what an observer sees, for the suite's invariants that come next (run/unit-notes/new-dst-design.md)"
)]
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::client::{Asks, To};
use temper_ir::kinds::App;
use temper_kernel::MachineError;
use temper_kernel::commit::index::{entries_of, is_index_actor};
use temper_kernel::commit::{AskedOfASet, CommitRecord, Conditional, MoveRequest};
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_sim::{
    Event, GrantsHeard, HandlerPanic, NodeView, ReadFailure, Request, StoreFailure, StoreFailureKind, StoredFile, World,
};

/// A SPEC promise, by its id.
pub type SpecId = &'static str;

/// What every key of a record actor's checkpoint row starts with, its position following as a log key's does
/// (S-LOG-10): the kernel's `read_models::CHECKPOINT_PREFIX`, spelled here so the judges that read it hold on a tree
/// whose kernel keeps no checkpoint yet, where no row is under it. Added for t-v2-actor-db-cap: a record actor's log
/// may start past 0 at its one checkpoint.
pub const CHECKPOINT_ROWS: &[u8] = b"checkpoint/";

/// The key a record actor's checkpoint at this position is under: [`CHECKPOINT_ROWS`] and the position's digits as
/// production's `log_key` writes them.
#[must_use]
pub fn checkpoint_key(position: u64) -> Vec<u8> {
    let mut key = CHECKPOINT_ROWS.to_vec();
    key.extend_from_slice(log_key(position).get(LOG_PREFIX.len()..).unwrap_or_default());
    key
}

/// The position a checkpoint row's key names: [`CHECKPOINT_ROWS`] and the digits a log key holds after its prefix.
#[must_use]
pub fn checkpoint_position(key: &[u8]) -> Option<u64> {
    let digits = key.strip_prefix(CHECKPOINT_ROWS)?;
    let position: u64 = core::str::from_utf8(digits).ok()?.parse().ok()?;
    (checkpoint_key(position) == key).then_some(position)
}

/// What every key of a record actor's checkpoint wait starts with, its checkpoint's position following as a log key's
/// does: the kernel's `read_models::TRIM_WAIT_PREFIX`, spelled here as [`CHECKPOINT_ROWS`] is. A checkpoint whose
/// commits no file its holder stored holds yet keeps them, under its wait, until one does (S-LOG-10).
pub const TRIM_WAIT_ROWS: &[u8] = b"trim-wait/";

/// The key the wait of a record actor's checkpoint at this position is under: [`TRIM_WAIT_ROWS`] and the position's
/// digits as production's `log_key` writes them.
#[must_use]
pub fn trim_wait_key(position: u64) -> Vec<u8> {
    let mut key = TRIM_WAIT_ROWS.to_vec();
    key.extend_from_slice(log_key(position).get(LOG_PREFIX.len()..).unwrap_or_default());
    key
}

/// The keys of this node's checkpoint rows of this actor and of their waits, in one list (`Sees::checkpoints`, then
/// `Sees::trim_waits`): what `view_starts_at` (inv_no_gap.rs) reads to say where a record actor's log starts. `None`
/// when the node holds no such database, and how a read failed if one did.
pub fn checkpoints_and_waits(seen: &dyn Sees, (node, actor): (u64, &str)) -> CheckpointKeys {
    let Some(mut keys) = seen.checkpoints(node, actor)? else {
        return Ok(None);
    };
    keys.extend(seen.trim_waits(node, actor)?.unwrap_or_default());
    Ok(Some(keys))
}

/// The position a log row's key names, as production's `log_key` writes it.
#[must_use]
pub fn log_position(key: &[u8]) -> Option<u64> {
    let digits = key.strip_prefix(LOG_PREFIX)?;
    let position: u64 = core::str::from_utf8(digits).ok()?.parse().ok()?;
    (log_key(position) == key).then_some(position)
}

/// The positions of the checkpoints that stand for the rows before this node's log of this actor, whose first commit is
/// `first`: a record actor's checkpoint rows beside its log (`Sees::checkpoints`, none where that read fails), and an
/// app's index's, whose checkpoints are its commits, the one its first commit names. A record actor's first commit F
/// counts as one too where its log starts below its one checkpoint P whose wait keeps the commits between
/// (inv_no_gap's `view_starts_at`; a_log_has_no_gap, which runs before every judge that reads this, holds F to a
/// checkpoint it read).
#[must_use]
pub fn checkpoints_of(seen: &dyn Sees, (node, actor): (u64, &str), first: Option<&CommitRecord>) -> Vec<u64> {
    if is_index_actor(mint_running(actor).ok().as_ref()) {
        return first.and_then(|first| entries_of(first).1).into_iter().collect();
    }
    let Ok(Some(keys)) = checkpoints_and_waits(seen, (node, actor)) else {
        return vec![];
    };
    let mut positions: Vec<u64> = keys.iter().filter_map(|key| checkpoint_position(key)).collect();
    if let Some(first) = first
        && super::inv_no_gap::view_starts_at(actor, core::slice::from_ref(first), &keys) == Ok(first.position)
        && !positions.contains(&first.position)
    {
        positions.push(first.position);
    }
    positions
}

/// Whether a judge's walk of one node's log goes on from what it saw there at its last look: `walked`, the rows that
/// walk saw, and `now`, the rows read now, each in position order (`at` reads a row's position, and `same` holds two
/// rows the same only where their positions are too). A node takes out the rows before a checkpoint (S-LOG-10: on main
/// in the very commit that writes `checkpoint/P`, `taken_out_before`, so its log then starts at P), so the rows now may
/// start past those walked. The walk goes on where:
/// - the rows now overlap those walked, each row both hold the same, and, where they start past the walk's first, a
///   checkpoint at their first stands for the rows taken out since (`checkpoints`, read only then);
/// - or the rows now start just past the last walked, at a checkpoint there (one commit took out every row walked).
///
/// Then it is `Some((kept, from))`: what the walk left of `walked[..kept]` stands, and `now[from..]` are rows it never
/// saw. Anything else is `None`, and the walk starts again from the rows now, as at its first look: rows that start
/// further on (a trim that took one row too many), a row whose content changed, rows before the walk's first, no
/// checkpoint where one was due, a walk with a position missing, and a first look. A checkpoint below the rows' first
/// is no cover: on main the checkpoint and its trim are one transaction, so a log trimmed as it should be starts at its
/// checkpoint, and one that starts past it lost a row.
pub fn walk_goes_on<W, N>(
    (walked, now): (&[W], &[N]),
    (at_walked, at_now): (impl Fn(&W) -> Option<u64>, impl Fn(&N) -> Option<u64>),
    same: impl Fn(&W, &N) -> bool,
    checkpoints: impl FnOnce() -> Vec<u64>,
) -> Option<(usize, usize)> {
    let first = at_now(now.first()?)?;
    let (walked_first, walked_last) = (at_walked(walked.first()?)?, at_walked(walked.last()?)?);
    // A walk that skipped a position is no walk of the log from its first: what it left is no state the log had.
    let span = usize::try_from(walked_last.checked_sub(walked_first)?).ok()?;
    if span.checked_add(1)? != walked.len() {
        return None;
    }
    if first == walked_last.checked_add(1)? {
        return checkpoints().contains(&first).then_some((walked.len(), 0));
    }
    if first > walked_last || first < walked_first {
        return None;
    }
    if first > walked_first && !checkpoints().contains(&first) {
        return None;
    }
    let from = walked.partition_point(|row| at_walked(row).is_some_and(|at| at < first));
    let both = walked.get(from..)?;
    if !both.iter().zip(now).all(|(walked, now)| same(walked, now)) {
        return None;
    }
    let overlap = both.len().min(now.len());
    Some((from.checked_add(overlap)?, overlap))
}

/// A node's log of one actor as it serves it: each row's key, and the commit the row holds.
pub type ServedLog = Vec<(Vec<u8>, CommitRecord)>;

/// How a node's read of a log failed, as the storage has it, each with what it said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogUnread {
    /// A lock a handler's panic poisoned (`ReadFailure::Poisoned`): a handler's panic is a bug, whoever sees it.
    Poisoned(String),
    /// Any other failure, the storage's own (`ReadFailure::Storage`), and a read that met what the node's process never
    /// wrote to its copy (`ReadFailure::Damaged`): kept, as any failed read is, until a read of that copy succeeds.
    Failed(String),
}

impl LogUnread {
    /// What it said.
    #[must_use]
    pub fn said(&self) -> &str {
        match self {
            Self::Poisoned(said) | Self::Failed(said) => said,
        }
    }
}

/// What an invariant found broken, and which one found it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Broken {
    pub invariant: &'static str,
    pub what: String,
}

/// The quiet phase's pass with nothing asking (quiet.rs `nothing_asking`), on the run's wall clock, which no skew sets
/// off: when it ended, and the latest due time an arming may have and still be held to having ended by then, a fire or a
/// give-up naming it, or a cancel or a new arming of its timer (S-WORK-03).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NothingAsked {
    pub ended_ms: u64,
    pub due_by_ms: u64,
}

/// One promise the suite holds a run to.
pub trait Invariant {
    /// How a failure names it.
    fn name(&self) -> &'static str;
    /// The SPEC promises it holds.
    fn covers(&self) -> &'static [SpecId];
    /// Whether what this transition brought, each thing once (`Seen`), keeps it, beside what an observer sees now: what
    /// an invariant that hears each commit and each answer once, as it comes, judges (decision 208). Called after every
    /// transition, just before `check`.
    fn saw(&self, _new: &Seen<'_>, _now: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    /// Whether what an observer sees now keeps it.
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken>;
    /// Each actor whose log the bucket held before any node booted, as an upgraded cluster's does (scenarios/upgrade):
    /// told once, before the run's first transition.
    fn left_before(&self, _actors: &BTreeSet<String>) {}
    /// Whether what an observer saw once the run was over, after its quiet phase, keeps it: what had to wait for a look
    /// that could see it has had its last chance. It is handed a snapshot of plain data, with no handle to the run, so
    /// it can take no step of it.
    fn at_the_end(&self, _seen: &Snapshot) -> Result<(), Broken> {
        Ok(())
    }
    /// How much it has judged, as one clause of the run's report on stderr (`Judge::report`), if it counts that: a pass
    /// of an invariant that judged nothing looks like one that judged much, and this tells them apart. Beside `judged`,
    /// what it says more.
    fn counted(&self) -> Option<String> {
        None
    }
    /// How many events of each kind it judges it has judged so far, for its line of the run's report at the end look,
    /// broken or not (`Judge::report`); a run that fails before its end look reports nothing. A kind with none says
    /// "judged nothing", and one all of whose kinds judged nothing says it judged nothing, and that it backs none of its
    /// covers on that run. Empty for one that doesn't count so yet.
    fn judged(&self) -> Vec<(&'static str, u64)> {
        vec![]
    }
}

/// What one transition brought an observer, each thing once (decision 208, as temperd's audit hears each store
/// operation once, as it is applied): each commit a node's report said committed in it, and where the client's records,
/// which only ever grow, begin to be new since the last look.
pub struct Seen<'a> {
    /// Each commit of the transition, in the order their reports came.
    pub commits: &'a [Committed],
    /// Each node's log of an actor that this transition changed or may have: one whose database's commit number moved
    /// since the last look, or that its node newly has a place for (`NodeView::commit_now`: whatever moved it, a run of
    /// the kernel's own as much as a caller's); one a run's transaction was about to commit to (`Event::Committing`,
    /// after whose step its node's database holds the commit, as a look after every step saw it), rolled back
    /// (`Event::RolledBack`), committed (`Event::Committed`), or restored (`Event::Restored`); one whose restore began
    /// and is not heard to be over (`Event::RestoreBegan`), as a restore installs its rows at a step no event names;
    /// and every log of a node a fault changed the disk of where it lay (`World::disk_damaged`), which no event names.
    ///
    /// The other disk work on an actor's database changes none of its rows: a checkpoint and a compaction move what the
    /// database holds between its files, and a capture's parts read it for an upload. A read torn there either fails (a
    /// page read answers an I/O error, which ends that work) or comes back empty (a whole read of the write-ahead log's
    /// file, which feeds only what the capture uploads, never the rows); a crash in any of them takes the node down, and
    /// its logs come back only through a restore, which `Event::RestoreBegan` names.
    pub changed: &'a BTreeSet<(u64, String)>,
    /// How many of the asks the one client finished (`Sees::heard`), of the tries at the nodes' fronts (`Sees::tried`)
    /// and of the ends the shells took (`Sees::taken`) the last look had: those past them are new.
    pub heard_before: usize,
    pub tried_before: usize,
    pub taken_before: usize,
}

impl Seen<'_> {
    /// Each node's log of an actor that an event of this transition changed or may have (`changed`), by the node and
    /// the actor, once each. An invariant that judges logs reads these from their nodes, as a look after every step
    /// read every log, and judges what is new in them (`Unread::look_at`).
    #[must_use]
    pub fn shown(&self) -> BTreeSet<(u64, String)> {
        self.changed.clone()
    }
}

/// One commit, as its node's report said it committed (`temper_sim::Event::Committed`), with the life of its node it
/// came in (`NodeView::boots`), so what an observer keeps of a node's log is that life's.
#[derive(Clone, Debug)]
pub struct Committed {
    pub node: u64,
    pub life: u64,
    pub actor: String,
    /// The keys of the rows it wrote, as its `Committing` read them.
    pub made: Vec<Vec<u8>>,
}

/// The kind of grants_reach_in_time's `judged` that counts repeats' receipts, each judged as its first commit is, under
/// the bundle that commit ran under (inv_grants.rs).
pub const REPEATS_JUDGED: &str = "repeats judged as their first commit, under its bundle";

/// One invariant's line of the run's report: how many events of each kind it judged, and what else it counts, or, if
/// it judged none, that it judged nothing; `None` from one that counts neither way.
#[must_use]
pub fn said_of(invariant: &dyn Invariant) -> Option<String> {
    let kinds = invariant.judged();
    let counted = invariant.counted();
    if kinds.is_empty() {
        return counted;
    }
    let name = invariant.name();
    let said = if kinds.iter().all(|(_, count)| *count == 0) {
        let none: Vec<String> = kinds.iter().map(|(kind, _)| format!("0 {kind}")).collect();
        let covers = invariant.covers();
        let backs = if covers.is_empty() {
            String::new()
        } else {
            format!(", so on this run it backs none of {}", covers.join(", "))
        };
        format!("{name} judged nothing ({}){backs}", none.join(", "))
    } else {
        let each: Vec<String> = kinds
            .iter()
            .map(|(kind, count)| match count {
                0 => format!("{kind}: judged nothing"),
                _ => format!("{count} {kind}"),
            })
            .collect();
        format!("{name} judged {}", each.join(", "))
    };
    Some(match counted {
        Some(more) => format!("{said}; {more}"),
        None => said,
    })
}

/// Each actor this node holds now, by its runtime name: each its status reports it serves (S-CLUSTER-07) at the epoch the
/// bucket's owner record names, so the one node the runtime says owns it.
#[must_use]
pub fn holding_on(world: &World<'_>, view: &NodeView<'_>) -> Vec<String> {
    let holds = view
        .serving()
        .into_iter()
        .filter(|(actor, epoch)| world.owner_epoch(actor) == Some(*epoch));
    holds.map(|(actor, _)| actor).collect()
}

/// A commit of a control actor its client heard answered: the actor, the transition it was heard at, and its position.
pub type ControlCommit = (String, usize, u64);

/// A handler's run that began on a node, as its `Event::Started` came, or a request its node's request handler answered itself
/// (`World::intercepted_requests`), which begins and ends at once: which life of which node, when on that node's monotonic
/// clock and at which transition, of which actor and request, after how many of the client's moments
/// (`Heard::sent_at`), whether its node held the actor's app's control actor then, the actor's epoch the run was under
/// (none for an intercepted request), and when on that clock and at which transition it finished, once it has (`Event::Finished`). A run
/// reads its node's clock somewhere between its start and its end, so what it decided under is read over that span.
#[derive(Clone, Debug)]
pub struct RunStarted {
    pub node: u64,
    pub life: u64,
    pub mono_ms: u64,
    pub transition: usize,
    pub actor: String,
    pub body: Vec<u8>,
    pub after: usize,
    pub epoch: Option<u64>,
    pub ended: Option<(u64, usize)>,
    pub held_its_control: bool,
}

/// The reads an invariant may make of a run: of the run as it is now (`Observed`), or as it was once its quiet phase
/// was over (`Snapshot`), the same reads either way.
pub trait Sees {
    /// The nodes there are.
    fn nodes(&self) -> Vec<u64>;
    /// Each actor this node has a place for, by the name the node gives it.
    fn held(&self, node: u64) -> Vec<String>;
    /// Each actor this node holds, by its runtime name.
    fn holding(&self, node: u64) -> Vec<String>;
    /// This node's log of this actor as it serves it: `None` if it holds no such log, `Err` if the read fails.
    fn served_log(&self, node: u64, actor: &str) -> Result<Option<ServedLog>, String>;
    /// This node's log of this actor as it serves it, undecoded: the one read `served_log` makes, and how it failed if it
    /// failed, so an invariant that keeps what it decoded of a log before reads it as one that decodes it all again does,
    /// and `decoded` makes of its rows what `served_log` makes of them.
    fn served_rows(&self, node: u64, actor: &str) -> Result<Option<RowsRead>, String>;
    /// This node's rows of this actor's log as it serves them, undecoded: `None` if the node holds no such log, and how
    /// the read failed if it failed (`Observed::log_rows`).
    fn log_rows(&self, node: u64, actor: &str) -> Result<Option<RowsRead>, LogUnread>;
    /// The keys of the checkpoint rows this node's database of this actor holds beside its log (under
    /// [`CHECKPOINT_ROWS`]), read as `log_rows` reads the log: `None` if the node holds no such database now, and how the
    /// read failed if it failed. Added for t-v2-actor-db-cap: a judge of where a record actor's log starts needs them.
    fn checkpoints(&self, node: u64, actor: &str) -> Result<Option<Vec<Vec<u8>>>, LogUnread>;
    /// The keys of the checkpoint waits this node's database of this actor holds (under [`TRIM_WAIT_ROWS`]), read as
    /// `checkpoints` reads its checkpoint rows. A record actor's log may start below its checkpoint while that
    /// checkpoint's wait keeps the commits between (inv_no_gap.rs).
    fn trim_waits(&self, node: u64, actor: &str) -> Result<Option<Vec<Vec<u8>>>, LogUnread>;
    /// This node's last copy of this actor is gone for good: its next claim cannot reuse it (`World::let_go_for_good`),
    /// so no read of that copy there is to come.
    fn let_go_for_good(&self, node: u64, actor: &str) -> bool;
    /// The commits these rows of this node's log of this actor hold, as [`commits_of`] decodes them: a look that keeps
    /// what the run's looks decoded before (`Observed::decoding`) decodes again only the rows that are not as they were.
    fn commits_of(&self, node: u64, actor: &str, rows: &[temper_kernel::Row]) -> CommitsOf {
        commits_of(None, node, actor, rows)
    }
    /// Each actor a client has asked of, by its runtime name.
    fn actors(&self) -> &[String];
    /// Each ask the one client has finished.
    fn heard(&self) -> &[Heard];
    /// Each handler's run that began on a node, in the order they began ([`RunStarted`]).
    fn runs(&self) -> &[RunStarted];
    /// Each answer of a control actor's grants a node's following heard, in the order heard (`World::grants_heard`).
    fn grants_heard(&self) -> &[GrantsHeard];
    /// Each commit of a control actor its client heard answered, by that actor, at the transition it was heard, and its
    /// position, in order.
    fn control_commits(&self) -> &[ControlCommit];
    /// Every request the one client has sent: those that ended, in the order their ends were heard, then those going on.
    fn sent(&self) -> Vec<&Heard>;
    /// The asks the one client is making now, with nothing heard of them yet, in the order sent: what `sent` holds past
    /// `heard`.
    fn asking(&self) -> &[Heard];
    /// Each try at a node's front so far, in the order begun: the HTTP request its caller sent and the answer it was shown.
    fn tried(&self) -> &[FrontTry];
    /// Each ask whose end its shell has taken, by the ask's id, with the shells' moment it was taken at
    /// (`Heard::made_at`), in that order.
    fn taken(&self) -> &[(u64, u64)];
    /// The app a bundle of this hash is, as the storm loaded it.
    fn app_of(&self, bundle: &str) -> Option<&App>;
    /// The app this actor is one of, as the storm loaded it at its app's place.
    fn app_served(&self, actor: &str) -> Option<&App>;
    /// The bucket holds some change file of this actor's (`Observed::bucket_files`).
    fn stored(&self, actor: &str) -> bool;
    /// The time on a clock with no skew.
    fn wall_ms(&self) -> u64;
    /// How many transitions the run has taken, this one included.
    fn transition(&self) -> usize;
    /// What the operator's object store holds, by each object's target, as someone with access to the store reads it.
    fn store_objects(&self) -> BTreeMap<String, Vec<u8>>;
    /// The cluster's name each node's key table is under and the root key each was configured with, if the run told its
    /// nodes of a vault: the operator's configuration, which a restore of the store reads it by.
    fn vault_configured(&self) -> Option<(String, temper_kernel::seal::KeyBytes)>;
}

/// Every invariant the suite holds a run to, beside the simulator's own assertion library, which judges a run's
/// commits, restores and replies as they happen. Each invariant's file adds its one line here.
#[must_use]
pub fn every() -> Vec<Box<dyn Invariant>> {
    vec![
        // First, so a handler's panic is named as the cause of what it breaks next, a poisoned lock's read among them.
        Box::new(super::inv_no_panic::NoHandlerPanicked::default()),
        Box::new(super::inv_no_gap::NoGap::default()),
        Box::new(super::inv_commit::CommitTimeMovesOnlyForward::default()),
        Box::new(super::inv_commit::RecordsBeginWithTheirFirstMove::default()),
        Box::new(super::inv_commit::ARepeatGetsItsFirstReceipt::default()),
        Box::new(super::inv_reads::AReadHoldsItsLogAtItsPosition::default()),
        Box::new(super::inv_holder::OneHolderAtAPosition::default()),
        Box::new(super::inv_timers_messages::EachArmingEndsOnce::default()),
        Box::new(super::inv_due_armings::DueArmingsEndWithNothingAsking::default()),
        Box::new(super::inv_timers_messages::MessagesInTheirSendersOrder::default()),
        Box::new(super::inv_authz::AuthzHolds::default()),
        Box::new(super::inv_grants::GrantsReachInTime::default()),
        Box::new(super::inv_grants_told::GrantsHeldAsTold::default()),
        Box::new(super::inv_tenant::NoTenantCrossed::default()),
        Box::new(super::inv_policy::PolicyHolds::default()),
        Box::new(super::inv_durable::LaterAnswersSeeAReceipt::default()),
        Box::new(super::inv_deploy::ADeployAsksOnce::default()),
        Box::new(super::inv_pointer::ADeployFlipsFromItsParent::default()),
        Box::new(super::inv_modules::EgressCallsJournaledOnce::default()),
        Box::new(super::inv_modules::EachCallEndsOnce::default()),
        Box::new(super::inv_modules::SendsOnceAJournaledStart::default()),
        Box::new(super::inv_vault::MadeKeysInTheTable::default()),
        Box::new(super::inv_vault::ValuesSealedAtTheirVersion::default()),
        Box::new(super::inv_nonces::ANonceSealsUnderAKeyOnce::default()),
        Box::new(super::inv_status_timers::StatusTimersFollowTheirStatus::default()),
        Box::new(super::inv_status_timers::FiresOnlyLiveArmings::default()),
        Box::new(super::inv_keys::KeyGoesWhereBound::default()),
        Box::new(super::inv_keys::KeyStaysInside::default()),
        Box::new(super::inv_outside::EffectsRunAfterTheCommit::default()),
        Box::new(super::inv_outside::EffectsThatMayRepeatSaySo::default()),
        Box::new(super::inv_acts_in::ActsInItsTenant::default()),
        Box::new(super::inv_who::MovesRecordTheirCaller::default()),
        Box::new(super::inv_answered_in_life::AnsweredInItsLife::default()),
        Box::new(super::inv_heard_replies::ADoneAnswerIsOfAHeardReply::default()),
        // Last: it runs every request and fire again, so a defect another invariant here judges breaks that one first.
        Box::new(super::inv_log_position::CheckedAtItsPosition::default()),
    ]
}

/// The tenants storm's judges: every invariant, and at its end that no ordinary move of the run's clock went past a
/// node's clock wait (storm.rs's `TENANTS_AND_SIGN_IN`; C-09, scenarios/clock's `a_clock_wait_ends_when_it_is_due`, which runs this storm). The quiet
/// phase restarts its nodes, whose programs sleep in their starts and whose listeners hold requests, so its run meets
/// each kind of clock wait.
pub fn tenants_judges() -> Vec<Box<dyn Invariant>> {
    let mut judges = every();
    judges.push(Box::new(OnTime));
    judges
}

/// No ordinary move of the run's clock went past a node's clock wait, judged once, at the run's end.
struct OnTime;

impl Invariant for OnTime {
    fn name(&self) -> &'static str {
        "a_clock_wait_ends_when_it_is_due"
    }
    fn covers(&self) -> &'static [SpecId] {
        &["C-09"]
    }
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        match seen.clock_waits() {
            (_, Some(passed)) => Err(Broken {
                invariant: self.name(),
                what: passed.to_owned(),
            }),
            (0, None) => Err(Broken {
                invariant: self.name(),
                what: "nothing tested: no ordinary move of the clock met a node's clock wait".to_owned(),
            }),
            _ => Ok(()),
        }
    }
}

/// One ask the one client made: what it asked, which node its first try went to, and how its last try ended (`None`:
/// nothing was heard of it).
#[derive(Clone, Debug)]
pub struct Heard {
    pub actor: String,
    pub body: Vec<u8>,
    pub is: Asks,
    pub to: To,
    pub ended: Option<Event>,
    /// Which ask of the run's it is, by the order its shell made it in: several are in flight at once, from the
    /// requests at the nodes' fronts, so one sent before another may end after it.
    pub id: u64,
    /// The moment it was sent, among the client's sends and ends, each its own moment, in the order they happened: an
    /// ask sent after another ended has a later `sent_at` than that one's `ended_at`, which a count of transitions
    /// alone can't say (a send between two transitions and an end in the first carry one number).
    pub sent_at: usize,
    /// The moment its end was heard, or its time ran out with none heard; `None` while it goes on.
    pub ended_at: Option<usize>,
    /// The moment its shell made it, among the shells' own moments, each the making of an ask or the taking of an
    /// ask's end by its shell (`Sees::taken`), in the order they happened; and its node's monotonic clock then, as the
    /// front last read it, which the shell stamps what it keeps of the answer with (none while the node is down).
    pub made_at: u64,
    pub made_mono: Option<u64>,
    /// What its shell made it for, as the route that made it says (`temper_api::Asking::asked_for`): the ingress verifying
    /// its request's caller, who a person its request names by subject is, or the route's own work. The same ask of a
    /// person's standing serves the first two, so its bytes can't say which.
    pub asked_for: temper_api::AskedFor,
    /// The caller at a node's front it was asked for, by that caller's number (`Front::begin_tries`), or none.
    pub front_request: Option<u64>,
    /// The try of that caller's request it was asked for, each try an HTTP request at a node's front, by the front's
    /// count of them, or none.
    pub front_try: Option<u64>,
}

/// One try at a node's front, each an HTTP request, as its caller sees it: the request it sent, as it sent it, its
/// credential and every header among it, and the answer it was shown, if one came. Its asks are those whose
/// `Heard::front_try` is its `try_of`.
#[derive(Clone, Debug)]
pub struct FrontTry {
    /// The caller it is a try of (`Heard::front_request`), and which try of the run's it is (`Heard::front_try`).
    pub caller: u64,
    pub try_of: u64,
    /// The node whose front it went to.
    pub node: u64,
    pub request: temper_api::ApiRequest,
    /// The answer its caller was shown: `None` while it goes on, or once its node's life ended under it with none.
    pub answer: Option<temper_api::ApiAnswer>,
    /// When it began, and when it ended, on the run's clock.
    pub began_ms: u64,
    pub ended_ms: Option<u64>,
    /// Which of its node's processes it went to, as the front last read the node's boots: none while the node is down.
    pub life: Option<u64>,
    /// Which of its node's processes was up when it ended, by the run's own count: none while it goes on, or if the
    /// node was down then.
    pub ended_in: Option<u64>,
}

/// Each ask the one client has finished, in the order their ends were heard, each as it was when it finished: rows are
/// only ever added, never changed or taken out, so what a look read of one before reads the same at every later look.
#[derive(Clone, Debug, Default)]
pub struct HeardLog(Vec<Heard>);

impl HeardLog {
    /// One more finished ask.
    pub fn push(&mut self, heard: Heard) {
        self.0.push(heard);
    }

    /// How many asks have finished.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether none has.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Every finished ask, in order.
    #[must_use]
    pub fn as_slice(&self) -> &[Heard] {
        &self.0
    }
}

impl core::ops::Deref for HeardLog {
    type Target = [Heard];
    fn deref(&self) -> &[Heard] {
        &self.0
    }
}

impl Heard {
    /// Whether this ask was sent after that one's end was heard, so after all it did.
    #[must_use]
    pub fn sent_after_the_end_of(&self, other: &Self) -> bool {
        other.ended_at.is_some_and(|ended| self.sent_at > ended)
    }

    /// The request it was, to ask again under its own key.
    #[must_use]
    pub fn request(&self) -> Request {
        Request {
            actor: self.actor.clone(),
            body: self.body.clone(),
        }
    }

    /// An answer came back to it, whatever the answer said: not "may have run", and not nothing.
    #[must_use]
    pub const fn answered(&self) -> bool {
        answered(self.ended.as_ref())
    }

    /// The caller's move it asked, in a form whose decision is the move's own (`plain_move`), or `None`.
    #[must_use]
    pub fn the_move(&self) -> Option<MoveRequest> {
        plain_move(&self.body)
    }
}

/// The caller's move a body asks, where its form adds nothing to that move's decision: the move as it came, one a
/// node's shell asked of its record's set (S-COMMIT-04: a move through the front goes so), or either under a
/// `Conditional` that names no If-Match and pins no bundle, as the shell sends a move its caller set no condition on. A
/// move under a condition, or with its claims granted, is `None`, as is what is no move: an invariant that judges a
/// move by its plain form judges these by no plain form, so it says so, never takes them as plain.
#[must_use]
pub fn plain_move(body: &[u8]) -> Option<MoveRequest> {
    if let Ok(asked) = MoveRequest::from_bytes(body) {
        return Some(asked);
    }
    if let Ok(asked) = Conditional::from_bytes(body) {
        return (asked.if_match.is_none() && asked.pinned.is_none()).then_some(asked.request);
    }
    AskedOfASet::from_bytes(body)
        .ok()
        .and_then(|asked| plain_move(&asked.asked))
}

/// The client's finished asks as an invariant has read them so far, each kept whole. What the client heard is only ever
/// added to, each ask as it finished (`HeardLog`, the one thing an observer's look is given them by), so the asks past
/// those read before are the new ones, and what an invariant judged of the asks it read stands.
#[derive(Debug, Default)]
pub struct HeardSoFar {
    read: Vec<Heard>,
}

impl HeardSoFar {
    /// How many of these asks, from the first, are the asks read before, the rest being new; these are the asks read
    /// from now on.
    pub fn read(&mut self, heard: &[Heard]) -> usize {
        let before = self.read.len();
        self.read
            .extend(heard.get(before..).unwrap_or_default().iter().cloned());
        before
    }

    /// The asks read so far, in order.
    #[must_use]
    pub fn asks(&self) -> &[Heard] {
        &self.read
    }
}

/// An answer came back to an ask that ended so: its actor replied, whatever the reply said.
#[must_use]
pub const fn answered(ended: Option<&Event>) -> bool {
    matches!(ended, Some(Event::Answered { .. }))
}

/// Each app a storm loaded, by the hash of the bundle it is served under.
pub type Loaded = [(String, App)];

/// Each app's control actor, by its runtime name, with the hash of the bundle its app was loaded under there.
pub type ServedAt = [(String, String)];

/// What an outside observer of the run can see at one moment.
pub struct Observed<'a> {
    world: &'a World<'a>,
    heard: &'a HeardLog,
    asking: &'a [Heard],
    runs: &'a [RunStarted],
    control_commits: &'a [ControlCommit],
    actors: &'a [String],
    apps: &'a Loaded,
    served: &'a ServedAt,
    tried: &'a [FrontTry],
    taken: &'a [(u64, u64)],
    decoded: Option<&'a DecodedLogs>,
    /// Each actor's app's control actor, as the storm's judge keeps it for the run (`naming`); `None` reads it from the
    /// actor's name at each look.
    controls: Option<&'a Controls>,
    /// What the outside world's services have read so far, as the storm's judge keeps it (`hearing`), so a look reads
    /// only what is new since the last one; `None` reads it from the world.
    outside: Option<&'a [temper_sim::outside::Heard]>,
    /// What this look has read once, for the rest of its life ([`Look`]).
    look: Look<'a>,
}

/// What one look read of the run, answered again from what it read: an `Observed` holds a shared borrow of the run's
/// world, so no step can be taken while it lives, and the nodes, each node's actors and holdings, what the outside
/// world heard, the app each actor is one of, and each node's log of each actor are the same at every ask before the
/// next step. A node's log is read as an observer of its disk reads it (decision 217, `NodeView::rows_or_failure`),
/// which changes nothing of the run, so a read made once and answered again changes no later read.
#[derive(Default)]
struct Look<'a> {
    /// The nodes up, as the world views them (`World::nodes`), made once a look for `Observed::views` and `view`.
    views: OnceCell<Vec<temper_sim::NodeView<'a>>>,
    nodes: OnceCell<Vec<u64>>,
    held: RefCell<BTreeMap<u64, Vec<String>>>,
    holding: RefCell<BTreeMap<u64, Vec<String>>>,
    serving: RefCell<BTreeMap<u64, Vec<(String, u64)>>>,
    outside: OnceCell<Vec<temper_sim::outside::Heard>>,
    /// The app each actor asked about is one of (`app_served`), by its runtime name.
    served_apps: RefCell<BTreeMap<String, Option<&'a App>>>,
    /// Each node's read of each actor's log (`Observed::log_read`), by the node and the actor.
    logs: RefCell<BTreeMap<u64, BTreeMap<String, LogRead>>>,
}

/// A node's rows of an actor's log as one read of them gave them, which every ask of that read in a look shares. Each
/// row is a key and a value, as `temper_kernel::Row` is, spelled out as `LogRows` says why.
pub type RowsRead = Rc<Vec<(Vec<u8>, Vec<u8>)>>;

/// A node's read of an actor's log: its rows under `LOG_PREFIX`, `None` if no node up is that node, or how it failed.
type LogRead = Result<Option<RowsRead>, ReadFailure>;

/// What `make` makes, made at the first ask under `key` in a look and the same at every later one (`Look`).
fn once<V: Clone>(kept: &RefCell<BTreeMap<u64, V>>, key: u64, make: impl FnOnce() -> V) -> V {
    if let Some(made) = kept.try_borrow().ok().and_then(|kept| kept.get(&key).cloned()) {
        return made;
    }
    let made = make();
    if let Ok(mut kept) = kept.try_borrow_mut() {
        kept.insert(key, made.clone());
    }
    made
}

impl<'a> Observed<'a> {
    #[must_use]
    pub fn of(
        world: &'a World<'a>,
        (heard, asking, (runs, control_commits)): (&'a HeardLog, &'a [Heard], (&'a [RunStarted], &'a [ControlCommit])),
        actors: &'a [String],
        (apps, served): (&'a Loaded, &'a ServedAt),
    ) -> Self {
        Self {
            world,
            heard,
            asking,
            runs,
            control_commits,
            actors,
            apps,
            served,
            tried: &[],
            taken: &[],
            decoded: None,
            controls: None,
            outside: None,
            look: Look::default(),
        }
    }

    /// The same, seeing these tries at the nodes' fronts, and when each shell took each ask's end.
    #[must_use]
    pub fn trying(self, tried: &'a [FrontTry], taken: &'a [(u64, u64)]) -> Self {
        Self { tried, taken, ..self }
    }

    /// The same, decoding a log's rows through what the run's looks decoded of each log before (`Sees::commits_of`).
    #[must_use]
    pub fn decoding(self, decoded: &'a DecodedLogs) -> Self {
        Self {
            decoded: Some(decoded),
            ..self
        }
    }

    /// The same, finding each actor's app's control actor in what the storm's judge keeps of them for the run.
    #[must_use]
    pub fn naming(self, controls: &'a Controls) -> Self {
        Self {
            controls: Some(controls),
            ..self
        }
    }

    /// The same, with what the outside world's services have read so far as the storm's judge has kept it, every
    /// request they read, in order (`World::outside_heard_since`).
    #[must_use]
    pub fn hearing(self, outside: &'a [temper_sim::outside::Heard]) -> Self {
        Self {
            outside: Some(outside),
            ..self
        }
    }

    /// The run's clock.
    #[must_use]
    pub fn now_ms(&self) -> u64 {
        self.world.elapsed_ms()
    }

    /// The time now on a clock with no skew, which each node's own clock is within the stated skew of.
    #[must_use]
    pub fn wall_ms(&self) -> u64 {
        self.world.wall_ms()
    }

    /// The nodes there are.
    #[must_use]
    pub fn nodes(&self) -> Vec<u64> {
        self.look
            .nodes
            .get_or_init(|| self.views().iter().map(temper_sim::NodeView::id).collect())
            .clone()
    }

    /// The world's view of each node up now (`World::nodes`), made once a look ([`Look`]).
    fn views(&self) -> &[temper_sim::NodeView<'a>] {
        self.look.views.get_or_init(|| self.world.nodes())
    }

    /// The world's view of this node, while it is up.
    fn view(&self, node: u64) -> Option<&temper_sim::NodeView<'a>> {
        self.views().iter().find(|view| view.id() == node)
    }

    /// Each actor a client has asked of, by its runtime name: its tenant's and app's scope, then the name its app's record set
    /// gives it (`t<tenant>-a<app>-<Set>-<id>`), as `temper_kernel::scope::mint_running` reads it.
    #[must_use]
    pub const fn actors(&self) -> &[String] {
        self.actors
    }

    /// Each actor this node has a place for now, by its runtime name: a message's receiver among them, which no client
    /// may have asked of.
    #[must_use]
    pub fn held(&self, node: u64) -> Vec<String> {
        once(&self.look.held, node, || {
            self.view(node).map_or_else(Vec::new, temper_sim::NodeView::actors)
        })
    }

    /// Each ask the one client has finished, and how its last try ended.
    #[must_use]
    pub fn heard(&self) -> &[Heard] {
        self.heard.as_slice()
    }

    /// Every request the one client has sent: those that ended, in the order their ends were heard, then those going on,
    /// with nothing heard of them yet: what an observer of the client sees, answered or not.
    #[must_use]
    pub fn sent(&self) -> Vec<&Heard> {
        self.heard.iter().chain(self.asking).collect()
    }

    /// The app a bundle of this hash is, as the storm loaded it.
    #[must_use]
    pub fn app_of(&self, bundle: &str) -> Option<&App> {
        app_of(self.apps, bundle)
    }

    /// The app this actor is one of, as the storm loaded it at that app's place: what a caller knows of what it asks,
    /// where no commit names a bundle (a refused first move's actor has none).
    #[must_use]
    pub fn app_served(&self, actor: &str) -> Option<&App> {
        let kept = self.look.served_apps.try_borrow().ok();
        if let Some(app) = kept.as_ref().and_then(|kept| kept.get(actor).copied()) {
            return app;
        }
        drop(kept);
        let app = match self.controls {
            Some(controls) => controls
                .of(actor)
                .and_then(|control| served_under(self.apps, self.served, &control)),
            None => app_served(self.apps, self.served, actor),
        };
        if let Ok(mut kept) = self.look.served_apps.try_borrow_mut() {
            kept.insert(actor.to_owned(), app);
        }
        app
    }

    /// Each actor this node holds now, by its runtime name: each its status reports it serves (S-CLUSTER-07) at the epoch
    /// the bucket's owner record names, so the one node the runtime says owns it: `serving`'s actors, in its order, as
    /// `holding_on` reads them.
    #[must_use]
    pub fn holding(&self, node: u64) -> Vec<String> {
        once(&self.look.holding, node, || {
            self.serving(node).into_iter().map(|(actor, _)| actor).collect()
        })
    }

    /// Each actor this node serves at the epoch the bucket's owner record names (`holding`), with that epoch, made once a
    /// look: each actor `NodeView::serving` names, which are those its status reports (`NodeView::actor_reports`) say it
    /// serves, in their order, read without the timers and the starts a report adds, which a holding does not read.
    #[must_use]
    pub fn serving(&self, node: u64) -> Vec<(String, u64)> {
        once(&self.look.serving, node, || {
            let Some(view) = self.view(node) else {
                return vec![];
            };
            let owns = |actor: &str, epoch: u64| self.world.owner_epoch(actor) == Some(epoch);
            let serves = view.serving().into_iter();
            serves.filter(|(actor, epoch)| owns(actor, *epoch)).collect()
        })
    }

    /// This node's life now, by how many processes it has had (`NodeView::boots`), or `None` while it is down.
    #[must_use]
    pub fn life(&self, node: u64) -> Option<u64> {
        self.view(node).map(temper_sim::NodeView::boots)
    }

    /// The change files the bucket holds for this actor.
    #[must_use]
    pub fn bucket_files(&self, actor: &str) -> Vec<StoredFile> {
        self.world.stored_files(actor)
    }

    /// This node's log of this actor as it serves it, each row by the key it is under and the commit it holds: `None`
    /// if the node holds no such log now.
    pub fn served_log(&self, node: u64, actor: &str) -> Result<Option<ServedLog>, String> {
        let Some(rows) = self.served_rows(node, actor)? else {
            return Ok(None);
        };
        decoded(node, actor, &rows).map(Some)
    }

    /// This node's rows of this actor's log as it serves them, undecoded: `Err` if the node's read of them fails, and
    /// `None` if the node holds no such log now.
    pub fn served_rows(&self, node: u64, actor: &str) -> Result<Option<RowsRead>, String> {
        // As `NodeView::rows` says a failed read: what the storage's failure says, whichever way it failed.
        self.log_read(node, actor).map_err(|failed| match failed {
            ReadFailure::Poisoned(failure) | ReadFailure::Storage(failure) | ReadFailure::Damaged(failure) => {
                failure.to_string()
            }
        })
    }

    /// This node's read of this actor's log, its rows under `LOG_PREFIX` or how the read failed, made once a look and
    /// answered again from what it read ([`Look`]): `Ok(None)` if no node up is this node.
    fn log_read(&self, node: u64, actor: &str) -> LogRead {
        let kept = self.look.logs.try_borrow().ok();
        if let Some(read) = kept
            .as_ref()
            .and_then(|logs| logs.get(&node).and_then(|of_node| of_node.get(actor)))
        {
            return read.clone();
        }
        drop(kept);
        let read = match self.view(node) {
            Some(view) => view.rows_or_failure(actor, LOG_PREFIX).map(|rows| rows.map(Rc::new)),
            None => Ok(None),
        };
        if let Ok(mut logs) = self.look.logs.try_borrow_mut() {
            logs.entry(node).or_default().insert(actor.to_owned(), read.clone());
        }
        read
    }

    /// This node's rows of this actor's log as it serves them, undecoded, for an invariant to judge: `None` if the node
    /// holds no such log now (an actor that has left the node holds none, and none reads while a handler has it open),
    /// and `Err` if the read fails, whatever failed, saying which way: a lock a handler's panic poisoned, or the
    /// storage's own failure. No cause is weighed here: an invariant keeps a log whose read failed for its later looks
    /// and the run's end (scenarios/suite/unread.rs).
    pub fn log_rows(&self, node: u64, actor: &str) -> Result<Option<RowsRead>, LogUnread> {
        self.log_read(node, actor)
            .map_err(|failed| log_unread(node, actor, failed))
    }

    /// This node's rows of this actor's log as the node would read them on its next claim of the actor
    /// (`NodeView::reopened_rows_or_failure`): its files opened by production's reuse, and the actor restored from the
    /// bucket by production's install where they read as damage, as its next claim restores it. `None` if the node shows
    /// no such log (a copy it let go shows one only on a disk a fault changed, and only where its next claim would reuse
    /// it), and `Err` as [`Self::log_rows`] says a failed read. For the run's end, where a_log_has_no_gap reads each log
    /// so (inv_no_gap.rs).
    pub fn reopened_log_rows(&self, node: u64, actor: &str) -> Result<Option<RowsRead>, LogUnread> {
        let read = match self.view(node) {
            Some(view) => view
                .reopened_rows_or_failure(actor, LOG_PREFIX)
                .map(|rows| rows.map(Rc::new)),
            None => Ok(None),
        };
        read.map_err(|failed| log_unread(node, actor, failed))
    }

    /// The keys of this node's checkpoint rows of this actor (`Sees::checkpoints`), read from its disk's files as its log
    /// is (`NodeView::rows_or_failure`), and a failed read said as `log_rows` says one. Added for t-v2-actor-db-cap.
    pub fn checkpoints(&self, node: u64, actor: &str) -> Result<Option<Vec<Vec<u8>>>, LogUnread> {
        self.keys_under((node, actor), CHECKPOINT_ROWS, "checkpoints")
    }

    /// The keys of this node's checkpoint waits of this actor (`Sees::trim_waits`), read as its checkpoint rows are.
    pub fn trim_waits(&self, node: u64, actor: &str) -> Result<Option<Vec<Vec<u8>>>, LogUnread> {
        self.keys_under((node, actor), TRIM_WAIT_ROWS, "checkpoint waits")
    }

    /// The keys of this node's rows of this actor under `prefix`, read from its disk's files as its log is
    /// (`NodeView::rows_or_failure`), and a failed read said as `log_rows` says one, naming them as `what`.
    fn keys_under(&self, (node, actor): (u64, &str), prefix: &[u8], what: &str) -> CheckpointKeys {
        let read = match self.view(node) {
            Some(view) => view.rows_or_failure(actor, prefix),
            None => Ok(None),
        };
        let keys = |rows: Vec<temper_kernel::Row>| rows.into_iter().map(|(key, _)| key).collect();
        read.map(|rows| rows.map(keys)).map_err(|failed| match failed {
            ReadFailure::Poisoned(failure) => LogUnread::Poisoned(format!(
                "{actor} on node {node}: its {what} do not read, its lock poisoned by a panic: {failure}"
            )),
            ReadFailure::Storage(failure) => {
                LogUnread::Failed(format!("{actor} on node {node}: its {what} do not read: {failure}"))
            }
            ReadFailure::Damaged(failure) => LogUnread::Failed(format!(
                "{actor} on node {node}: its {what} read back what that node never wrote: {failure}"
            )),
        })
    }

    /// This node's log of this actor as it serves it, each row by the key it is under and the commit it holds, as
    /// [`Self::served_log`] gives them, read as main read it before the suite's invariants deferred their failed reads:
    /// `None` if the node holds no such log now, and `None` too if the read failed for a cause the run's record says is
    /// the storm's own fault on this node at this step (the disk refused it, `DiskRefused`, while a drawn
    /// `DiskReadsFail` has this node's reads fail, or the node's copy read back what it never wrote, `Damaged`). Any other
    /// failure, a lock a handler's panic poisoned above all, and a row that does not decode, is `Err`. Kept as it was for
    /// what reads through it, schedules.rs, whose owner judges its own failed reads; the invariants that defer, inv_grants
    /// among them, read through [`Self::log_rows`] (scenarios/suite/unread.rs). Once that owner defers too, this goes,
    /// and `World::reads_failing` with it.
    pub fn log(&self, node: u64, actor: &str) -> Result<Option<ServedLog>, String> {
        let Some(rows) = self.rows_as_before(node, actor)? else {
            return Ok(None);
        };
        let mut log = vec![];
        for (key, row) in rows.iter() {
            let commit = CommitRecord::from_row(row)
                .map_err(|why| format!("{actor} on node {node}: a row of its log does not read: {why:?}"))?;
            log.push((key.clone(), commit));
        }
        Ok(Some(log))
    }

    /// The read [`Self::log`] makes, as main made it: see there.
    fn rows_as_before(&self, node: u64, actor: &str) -> Result<Option<RowsRead>, String> {
        let unread = |failure: &StoreFailure| format!("{actor} on node {node}: its log does not read: {failure}");
        match self.log_read(node, actor) {
            Ok(rows) => Ok(rows),
            Err(ReadFailure::Poisoned(failure)) => Err(unread(&failure)),
            Err(ReadFailure::Storage(failure))
                if failure.kind == StoreFailureKind::DiskRefused && self.world.reads_failing(node) =>
            {
                Ok(None)
            }
            // The node's copy read back what its process never wrote, on a disk a fault changed where it lay, by the
            // simulator's record of it (`World::disk_damaged`, as main read it): it shows nothing.
            Err(ReadFailure::Damaged(_)) if self.world.disk_damaged(node) => Ok(None),
            Err(ReadFailure::Storage(failure) | ReadFailure::Damaged(failure)) => Err(unread(&failure)),
        }
    }

    /// Each panic of a production handler or start hook so far, in order, as a node's operator sees it in its log: the
    /// runtime catches one at its poll and fails that run alone.
    #[must_use]
    pub fn handler_panics(&self) -> &[HandlerPanic] {
        self.world.handler_panics()
    }

    /// Every whole request the outside world's services read, in the order they read them: what each service's own log
    /// would show of what reached it, below the I/O boundary (`World::outside_heard`). None in a run with no outside world.
    #[must_use]
    pub fn outside_heard(&self) -> &[temper_sim::outside::Heard] {
        match self.outside {
            Some(kept) => kept,
            None => self.look.outside.get_or_init(|| self.world.outside_heard()),
        }
    }

    /// This actor's rows as the bucket's files rebuild them at this step, by temperd's own reader (`World::rebuilt_rows`):
    /// what the bucket holds now, which no node serves, `None` while its files rebuild to no database. A read may move
    /// SQLite's random generator, as the audit's own reads do, so an invariant reads it only at a step that needs it
    /// (inv_outside.rs: one where the outside world has just heard a new request of an effect).
    pub fn bucket_rows(&self, actor: &str) -> temper_sim::Rows {
        self.world.rebuilt_rows(actor)
    }

    /// The key a log keeps the commit at this position under.
    #[must_use]
    pub fn log_key(position: u64) -> Vec<u8> {
        log_key(position)
    }
}

impl Sees for Observed<'_> {
    fn nodes(&self) -> Vec<u64> {
        Observed::nodes(self)
    }
    fn held(&self, node: u64) -> Vec<String> {
        Observed::held(self, node)
    }
    fn holding(&self, node: u64) -> Vec<String> {
        Observed::holding(self, node)
    }
    fn served_log(&self, node: u64, actor: &str) -> Result<Option<ServedLog>, String> {
        Observed::served_log(self, node, actor)
    }
    fn served_rows(&self, node: u64, actor: &str) -> Result<Option<RowsRead>, String> {
        Observed::served_rows(self, node, actor)
    }
    fn log_rows(&self, node: u64, actor: &str) -> Result<Option<RowsRead>, LogUnread> {
        Observed::log_rows(self, node, actor)
    }
    fn checkpoints(&self, node: u64, actor: &str) -> Result<Option<Vec<Vec<u8>>>, LogUnread> {
        Observed::checkpoints(self, node, actor)
    }
    fn trim_waits(&self, node: u64, actor: &str) -> Result<Option<Vec<Vec<u8>>>, LogUnread> {
        Observed::trim_waits(self, node, actor)
    }
    fn let_go_for_good(&self, node: u64, actor: &str) -> bool {
        self.world.let_go_for_good(node, actor)
    }
    fn actors(&self) -> &[String] {
        Observed::actors(self)
    }
    fn heard(&self) -> &[Heard] {
        Observed::heard(self)
    }
    fn runs(&self) -> &[RunStarted] {
        self.runs
    }
    fn control_commits(&self) -> &[ControlCommit] {
        self.control_commits
    }
    fn grants_heard(&self) -> &[GrantsHeard] {
        self.world.grants_heard()
    }
    fn sent(&self) -> Vec<&Heard> {
        Observed::sent(self)
    }
    fn asking(&self) -> &[Heard] {
        self.asking
    }
    fn tried(&self) -> &[FrontTry] {
        self.tried
    }
    fn taken(&self) -> &[(u64, u64)] {
        self.taken
    }
    fn app_of(&self, bundle: &str) -> Option<&App> {
        Observed::app_of(self, bundle)
    }
    fn app_served(&self, actor: &str) -> Option<&App> {
        Observed::app_served(self, actor)
    }
    fn stored(&self, actor: &str) -> bool {
        !self.bucket_files(actor).is_empty()
    }
    fn wall_ms(&self) -> u64 {
        Observed::wall_ms(self)
    }
    fn transition(&self) -> usize {
        self.world.transition()
    }
    fn store_objects(&self) -> BTreeMap<String, Vec<u8>> {
        self.world.store_objects()
    }
    fn vault_configured(&self) -> Option<(String, temper_kernel::seal::KeyBytes)> {
        self.world
            .vault_configured()
            .map(|(cluster, root)| (cluster.to_owned(), root))
    }
    fn commits_of(&self, node: u64, actor: &str, rows: &[temper_kernel::Row]) -> CommitsOf {
        commits_of(self.decoded, node, actor, rows)
    }
}

/// What an observer saw of one node, as plain data.
#[derive(Clone, Debug)]
struct NodeSeen {
    id: u64,
    held: Vec<String>,
    holding: Vec<String>,
    /// Each log the snapshot read of this node, by the name it was asked under, and how the read came out.
    logs: BTreeMap<String, Result<Option<ServedLog>, String>>,
    /// The same logs undecoded, as that one read of each gave them (`Sees::served_rows`).
    served: BTreeMap<String, ServedRows>,
    /// The rows of the log of each actor this node has a place for, undecoded, as `Observed::log_rows` read them.
    rows: BTreeMap<String, LogRows>,
    /// The logs of each actor it can name as the node would read them on its next claim, as `Observed::reopened_log_rows`
    /// read them: a copy it let go among them.
    reopened: BTreeMap<String, LogRows>,
    /// The keys of each such actor's checkpoint rows, as `Observed::checkpoints` read them (t-v2-actor-db-cap).
    checkpoints: BTreeMap<String, CheckpointKeys>,
    /// The keys of each such actor's checkpoint waits, as `Observed::trim_waits` read them.
    trim_waits: BTreeMap<String, CheckpointKeys>,
}

/// How a read of this node's log of this actor failed, as an invariant keeps it (`Sees::log_rows`).
fn log_unread(node: u64, actor: &str, failed: ReadFailure) -> LogUnread {
    match failed {
        ReadFailure::Poisoned(failure) => LogUnread::Poisoned(format!(
            "{actor} on node {node}: its log does not read, its lock poisoned by a panic: {failure}"
        )),
        ReadFailure::Storage(failure) => {
            LogUnread::Failed(format!("{actor} on node {node}: its log does not read: {failure}"))
        }
        ReadFailure::Damaged(failure) => LogUnread::Failed(format!(
            "{actor} on node {node}: its log read back what that node never wrote: {failure}"
        )),
    }
}

/// How a read of one actor's checkpoint keys came out (`Observed::checkpoints`), named for clippy's type_complexity.
/// Added for t-v2-actor-db-cap.
pub type CheckpointKeys = Result<Option<Vec<Vec<u8>>>, LogUnread>;

/// How a read of one actor's log came out: its rows, none when the node holds no log of it, or why it did not read.
/// Each row is a key and a value, as `temper_kernel::Row` is, spelled out: checks/dst-guards reads a type the end look
/// holds by its last name, and inv_policy.rs has a `Row` of its own.
type LogRows = Result<Option<RowsRead>, LogUnread>;

/// How the read `served_log` makes of one actor's log came out, undecoded: its rows, none when the node holds no log of
/// it, or why it did not read. Spelled out as `LogRows` is.
type ServedRows = Result<Option<RowsRead>, String>;

/// One node's log of one actor, decoded from the rows its node serves, as `Sees::served_log` gives it: each row by its
/// key and the commit it holds, or, for the first row that does not decode, what `served_log` says of it.
pub fn decoded(node: u64, actor: &str, rows: &[temper_kernel::Row]) -> Result<ServedLog, String> {
    let mut log = vec![];
    for (key, row) in rows {
        log.push((key.clone(), decoded_row(node, actor, row)?));
    }
    Ok(log)
}

/// What the looks of one run decoded of each node's log of each actor, as they last decoded it: its rows, spelled out as
/// `LogRows` spells them, and the commit each holds. A row's commit is what `CommitRecord::from_row` makes of its bytes
/// alone, so a row the same as the one at its place when the log was kept holds the same commit, and [`commits_of`]
/// decodes again only the rows past those. A log with a row that does not decode is not kept. The storm's judge keeps
/// one for its looks while the run goes on (storm.rs); the look at the end decodes every row, as before.
#[derive(Debug, Default)]
pub struct DecodedLogs(RefCell<BTreeMap<u64, BTreeMap<String, KeptLog>>>);

/// One log as the looks last decoded it: its rows, and the commits they hold, in order.
type KeptLog = (Vec<(Vec<u8>, Vec<u8>)>, Rc<Vec<CommitRecord>>);

/// The commits a log's rows hold, in order, up to the first row that does not decode, and that row's place and why.
pub type CommitsOf = (Rc<Vec<CommitRecord>>, Option<(usize, MachineError)>);

/// The commits these rows of this node's log of this actor hold, each as `CommitRecord::from_row` reads it, in order, up
/// to the first row that does not decode, with that row's place among them and why. Every row is decoded or, with what
/// the looks kept (`kept`), its commit taken from the log as kept when it is the same row, at the same place, as each
/// row before it there: so a row added since, or changed, or a log that lost rows from its start, is decoded now.
pub fn commits_of(kept: Option<&DecodedLogs>, node: u64, actor: &str, rows: &[temper_kernel::Row]) -> CommitsOf {
    let mut logs = kept.and_then(|kept| kept.0.try_borrow_mut().ok());
    let before = logs.as_ref().and_then(|logs| logs.get(&node)?.get(actor));
    if let Some((was, commits)) = before
        && was.as_slice() == rows
    {
        return (Rc::clone(commits), None);
    }
    let (same, mut commits) = before.map_or((0, vec![]), |(was, commits)| {
        let same = was.iter().zip(rows).take_while(|(then, now)| then == now).count();
        (same, commits.get(..same).unwrap_or_default().to_vec())
    });
    for (at, (_, row)) in rows.iter().enumerate().skip(same) {
        match CommitRecord::from_row(row) {
            Ok(commit) => commits.push(commit),
            Err(why) => return (Rc::new(commits), Some((at, why))),
        }
    }
    let commits = Rc::new(commits);
    if let Some(logs) = logs.as_mut() {
        logs.entry(node)
            .or_default()
            .insert(actor.to_owned(), (rows.to_vec(), Rc::clone(&commits)));
    }
    (commits, None)
}

/// The commit one row of this node's log of this actor holds, or what `served_log` says of a row that does not decode.
pub fn decoded_row(node: u64, actor: &str, row: &[u8]) -> Result<CommitRecord, String> {
    CommitRecord::from_row(row)
        .map_err(|why| format!("{actor} on node {node}: a row of its log does not read: {why:?}"))
}

/// One actor's rows as the bucket's files rebuild them (`Sim::rebuilt_rows`, temperd's own reader), spelled out as
/// `LogRows` is: none while they rebuild to no database yet, and why they don't read if they don't.
pub type BucketRows = Result<Option<Vec<(Vec<u8>, Vec<u8>)>>, String>;

/// What an observer saw of a run once its quiet phase was over, as plain data: every read an invariant may make, made
/// once, with no handle to the simulator or its world (checks/dst-guards holds it so), so a look at it takes no step.
/// It reads each node's log of every actor it can name: each the node has a place for or holds, each a client asked
/// of, and each app's control actor. It also reads, undecoded and with how a failed read failed, the rows of each log
/// of every actor a node has a place for (`Sees::log_rows`, which answers `None` for any other actor, as a node shows
/// no log of an actor it has no place for), and keeps the actors a client asked of.
#[derive(Clone, Debug)]
pub struct Snapshot {
    each_node: Vec<NodeSeen>,
    actors: Vec<String>,
    heard: HeardLog,
    asking: Vec<Heard>,
    runs: Vec<RunStarted>,
    control_commits: Vec<ControlCommit>,
    grants_heard: Vec<GrantsHeard>,
    tried: Vec<FrontTry>,
    taken: Vec<(u64, u64)>,
    apps: Vec<(String, App)>,
    served: Vec<(String, String)>,
    /// Each actor it can name whose change files the bucket holds some of.
    stored: BTreeSet<String>,
    /// Each actor a client asked of, and each app's control actor, with its rows as the bucket's files rebuilt them when
    /// this was taken, for the audit's look after the quiet phase (audit.rs) and grants_reach_in_time's at the end.
    rebuilt: BTreeMap<String, BucketRows>,
    /// What the operator's object store held, by each object's target, and the vault's configuration, if any.
    objects: BTreeMap<String, Vec<u8>>,
    vault: Option<(String, temper_kernel::seal::KeyBytes)>,
    wall_ms: u64,
    /// The quiet phase's pass with nothing asking, once it has run (quiet.rs `nothing_asking`).
    nothing_asked: Option<NothingAsked>,
    /// Each node, up or not, and each actor it can name whose last copy there is gone for good (`Sees::let_go_for_good`).
    let_go_for_good: BTreeSet<(u64, String)>,
    /// How many clock waits, of any kind but a timer, the run's ordinary moves of its clock met not yet due, and the first
    /// such wait one of them went past, in words (`World::waits_met`, `World::passed_waits`).
    clock_waits: (u64, Option<String>),
    /// The run's seed, the transition it was taken at, and the run's trace so far, for a failure it shows.
    pub seed: u64,
    pub transition: usize,
    pub trace: String,
}

impl Snapshot {
    /// The same, holding these actors' rows as the bucket's files rebuild them, read once with it.
    #[must_use]
    pub fn holding_the_bucket(mut self, rebuilt: BTreeMap<String, BucketRows>) -> Self {
        self.rebuilt = rebuilt;
        self
    }

    /// This actor's rows as the bucket's files rebuilt them when this was taken: an error for an actor it read nothing
    /// of, so what it did not read can't pass as empty.
    pub fn rebuilt(&self, actor: &str) -> BucketRows {
        self.rebuilt
            .get(actor)
            .cloned()
            .unwrap_or_else(|| Err(format!("{actor}: the snapshot read nothing of it from the bucket")))
    }

    /// What this observer sees now, read once, with the run's seed, the transition it is at and its trace so far.
    #[must_use]
    pub fn of(seen: &Observed<'_>, (seed, transition, trace): (u64, usize, String)) -> Self {
        let named = |node: u64| {
            let mut names: BTreeSet<String> = seen.held(node).into_iter().collect();
            names.extend(seen.holding(node));
            names.extend(seen.actors().iter().cloned());
            names.extend(seen.served.iter().map(|(control, _)| control.clone()));
            names
        };
        let each_node = seen
            .nodes()
            .into_iter()
            .map(|id| {
                let (held, holding) = (seen.held(id), seen.holding(id));
                let rows = seen
                    .held(id)
                    .into_iter()
                    .map(|name| {
                        let rows = seen.log_rows(id, &name);
                        (name, rows)
                    })
                    .collect();
                let reopened = named(id)
                    .into_iter()
                    .map(|name| {
                        let rows = seen.reopened_log_rows(id, &name);
                        (name, rows)
                    })
                    .collect();
                let checkpoints = seen
                    .held(id)
                    .into_iter()
                    .map(|name| {
                        let keys = seen.checkpoints(id, &name);
                        (name, keys)
                    })
                    .collect();
                let trim_waits = seen
                    .held(id)
                    .into_iter()
                    .map(|name| {
                        let keys = seen.trim_waits(id, &name);
                        (name, keys)
                    })
                    .collect();
                // Each log read once, as `served_log` reads it, and decoded as it decodes it.
                let served: BTreeMap<String, ServedRows> = named(id)
                    .into_iter()
                    .map(|name| {
                        let rows = Sees::served_rows(seen, id, &name);
                        (name, rows)
                    })
                    .collect();
                let logs = served
                    .iter()
                    .map(|(name, rows)| {
                        let log = rows
                            .clone()
                            .and_then(|rows| rows.map(|rows| decoded(id, name, &rows)).transpose());
                        (name.clone(), log)
                    })
                    .collect();
                NodeSeen {
                    id,
                    held,
                    holding,
                    logs,
                    served,
                    rows,
                    reopened,
                    checkpoints,
                    trim_waits,
                }
            })
            .collect();
        // Each actor it can name, read once, whatever nodes there are: a client's, each app's control actor, and each one a
        // node has a place for or holds.
        let mut names: BTreeSet<String> = seen.actors().iter().cloned().collect();
        names.extend(seen.served.iter().map(|(control, _)| control.clone()));
        for node in seen.nodes() {
            names.extend(seen.held(node));
            names.extend(seen.holding(node));
        }
        let let_go_for_good = seen
            .world
            .node_ids()
            .iter()
            .flat_map(|node| names.iter().map(move |name| (*node, name.clone())))
            .filter(|(node, name)| seen.world.let_go_for_good(*node, name))
            .collect();
        let stored = names.into_iter().filter(|name| Sees::stored(seen, name)).collect();
        Self {
            each_node,
            stored,
            rebuilt: BTreeMap::new(),
            actors: seen.actors().to_vec(),
            heard: seen.heard.clone(),
            asking: seen.asking.to_vec(),
            runs: seen.runs.to_vec(),
            control_commits: seen.control_commits.to_vec(),
            grants_heard: seen.world.grants_heard().to_vec(),
            tried: seen.tried.to_vec(),
            taken: seen.taken.to_vec(),
            apps: seen.apps.to_vec(),
            served: seen.served.to_vec(),
            objects: Sees::store_objects(seen),
            vault: Sees::vault_configured(seen),
            wall_ms: seen.wall_ms(),
            nothing_asked: None,
            let_go_for_good,
            clock_waits: (
                seen.world.waits_met(),
                seen.world.passed_waits().first().map(|passed| {
                    format!(
                        "an ordinary move of the clock went {} ms at transition {}, past node {}'s {:?} wait, due in {} ms",
                        passed.by_ms, passed.transition, passed.node, passed.kind, passed.left_ms
                    )
                }),
            ),
            seed,
            transition,
            trace,
        }
    }

    /// The same, saying how the quiet phase's pass with nothing asking went, if it ran.
    #[must_use]
    pub const fn after_nothing_asked(mut self, nothing_asked: Option<NothingAsked>) -> Self {
        self.nothing_asked = nothing_asked;
        self
    }

    /// How many clock waits, of any kind but a timer, the run's ordinary moves of its clock met not yet due, and the first
    /// such wait one of them went past, if any, in words.
    #[must_use]
    pub fn clock_waits(&self) -> (u64, Option<&str>) {
        (self.clock_waits.0, self.clock_waits.1.as_deref())
    }

    /// How the quiet phase's pass with nothing asking went, if it ran.
    #[must_use]
    pub const fn nothing_asked(&self) -> Option<NothingAsked> {
        self.nothing_asked
    }

    fn node(&self, node: u64) -> Option<&NodeSeen> {
        self.each_node.iter().find(|seen| seen.id == node)
    }

    /// This node's rows of this actor's log as the node would read them on its next claim, as `Sees::log_rows` gives
    /// them (`Observed::reopened_log_rows`): `None` for an actor it shows no log of.
    pub fn reopened_log_rows(&self, node: u64, actor: &str) -> Result<Option<RowsRead>, LogUnread> {
        self.node(node)
            .and_then(|seen| seen.reopened.get(actor).cloned())
            .unwrap_or(Ok(None))
    }
}

impl Sees for Snapshot {
    fn nodes(&self) -> Vec<u64> {
        self.each_node.iter().map(|seen| seen.id).collect()
    }
    fn held(&self, node: u64) -> Vec<String> {
        self.node(node).map_or_else(Vec::new, |seen| seen.held.clone())
    }
    fn holding(&self, node: u64) -> Vec<String> {
        self.node(node).map_or_else(Vec::new, |seen| seen.holding.clone())
    }
    fn served_log(&self, node: u64, actor: &str) -> Result<Option<ServedLog>, String> {
        let Some(seen) = self.node(node) else {
            return Ok(None);
        };
        seen.logs.get(actor).cloned().unwrap_or_else(|| {
            Err(format!(
                "{actor} on node {node}: the snapshot at the run's end read no log of it"
            ))
        })
    }
    fn served_rows(&self, node: u64, actor: &str) -> Result<Option<RowsRead>, String> {
        let Some(seen) = self.node(node) else {
            return Ok(None);
        };
        seen.served.get(actor).cloned().unwrap_or_else(|| {
            Err(format!(
                "{actor} on node {node}: the snapshot at the run's end read no log of it"
            ))
        })
    }
    fn log_rows(&self, node: u64, actor: &str) -> Result<Option<RowsRead>, LogUnread> {
        self.node(node)
            .and_then(|seen| seen.rows.get(actor).cloned())
            .unwrap_or(Ok(None))
    }
    fn checkpoints(&self, node: u64, actor: &str) -> Result<Option<Vec<Vec<u8>>>, LogUnread> {
        self.node(node)
            .and_then(|seen| seen.checkpoints.get(actor).cloned())
            .unwrap_or(Ok(None))
    }
    fn trim_waits(&self, node: u64, actor: &str) -> Result<Option<Vec<Vec<u8>>>, LogUnread> {
        self.node(node)
            .and_then(|seen| seen.trim_waits.get(actor).cloned())
            .unwrap_or(Ok(None))
    }
    fn let_go_for_good(&self, node: u64, actor: &str) -> bool {
        self.let_go_for_good.contains(&(node, actor.to_owned()))
    }
    fn actors(&self) -> &[String] {
        &self.actors
    }
    fn heard(&self) -> &[Heard] {
        &self.heard
    }
    fn runs(&self) -> &[RunStarted] {
        &self.runs
    }
    fn control_commits(&self) -> &[ControlCommit] {
        &self.control_commits
    }
    fn grants_heard(&self) -> &[GrantsHeard] {
        &self.grants_heard
    }
    fn sent(&self) -> Vec<&Heard> {
        self.heard.iter().chain(&self.asking).collect()
    }
    fn asking(&self) -> &[Heard] {
        &self.asking
    }
    fn tried(&self) -> &[FrontTry] {
        &self.tried
    }
    fn taken(&self) -> &[(u64, u64)] {
        &self.taken
    }
    fn app_of(&self, bundle: &str) -> Option<&App> {
        app_of(&self.apps, bundle)
    }
    fn app_served(&self, actor: &str) -> Option<&App> {
        app_served(&self.apps, &self.served, actor)
    }
    fn stored(&self, actor: &str) -> bool {
        self.stored.contains(actor)
    }
    fn wall_ms(&self) -> u64 {
        self.wall_ms
    }
    fn transition(&self) -> usize {
        self.transition
    }
    fn store_objects(&self) -> BTreeMap<String, Vec<u8>> {
        self.objects.clone()
    }
    fn vault_configured(&self) -> Option<(String, temper_kernel::seal::KeyBytes)> {
        self.vault.clone()
    }
}

/// The app a bundle of this hash is, among those the storm loaded.
fn app_of<'a>(apps: &'a Loaded, bundle: &str) -> Option<&'a App> {
    apps.iter().find(|(hash, _)| hash == bundle).map(|(_, app)| app)
}

/// The app this actor is one of, by the bundle the storm loaded at its app's place.
fn app_served<'a>(apps: &'a Loaded, served: &ServedAt, actor: &str) -> Option<&'a App> {
    served_under(apps, served, &control_of(actor)?)
}

/// The app served under this control actor, by the bundle the storm loaded at that app's place.
fn served_under<'a>(apps: &'a Loaded, served: &ServedAt, control: &str) -> Option<&'a App> {
    let (_, bundle) = served.iter().find(|(named, _)| named == control)?;
    app_of(apps, bundle)
}

/// The runtime name of this actor's app's control actor, if the actor is of an app.
pub(super) fn control_of(actor: &str) -> Option<String> {
    let Ok(RunningScope::Actor(actor)) = mint_running(actor) else {
        return None;
    };
    Some(format!("{}{CONTROL_ACTOR}", actor.app().app_key_prefix()))
}

/// Each actor's app's control actor, by the actor's runtime name, as `control_of` reads it from the name alone, kept
/// for the whole of one run: the storm's judge keeps one for its looks, as it keeps `DecodedLogs`. What a name reads as
/// never changes. The bundle served at a control actor's place may, so `app_served` finds that at each look.
#[derive(Debug, Default)]
pub struct Controls(RefCell<BTreeMap<String, Option<Rc<str>>>>);

impl Controls {
    /// This actor's app's control actor, as `control_of` reads it, read once a run.
    fn of(&self, actor: &str) -> Option<Rc<str>> {
        if let Some(control) = self.0.try_borrow().ok().and_then(|kept| kept.get(actor).cloned()) {
            return control;
        }
        let control: Option<Rc<str>> = control_of(actor).map(Rc::from);
        if let Ok(mut kept) = self.0.try_borrow_mut() {
            kept.insert(actor.to_owned(), control.clone());
        }
        control
    }
}
