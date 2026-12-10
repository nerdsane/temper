//! `checks/49-one-log-schema` (S-LOG-04): the one step, the kernel machine and its key table, on an app the
//! one loader admits, with no mock. What this program stands in for is what a shell does: the rows behind a
//! transaction, the store's objects, and for one test a KMS plugin.
//!
//! - After actual moves, a request's, a refused fire's and a kernel move's, each of an actor's rows is a commit in
//!   the one schema, at its own position, in its one form, or is what folding the log says it is. So a journal
//!   written beside the commit, in any format and by any path these moves take, is found here.
//! - A row of another schema version, or of none, is refused, every version up to this one and just past it among
//!   them, so a reader that also takes the next version, or a bump that still reads the last as its own, is found. A
//!   move's commit holds the record it moved and its cause's standing. The window is a build's own version and the
//!   two before it: a row of version 6 reads through its own reader with its cause as one that may not change apps, a
//!   row of version 5 the same with no record moved, and the arming it holds fires as it did; this version's row under
//!   6 or 5 is refused, and a fire whose stored request a build before the standing wrote is a cause that may not.
//! - A move that changes the key table, the vault or the blob bytes is one commit that names the key or the hash:
//!   it reads back, holds no key and no wrapped key, leaves no row beside it, sends nothing and leaves later moves
//!   as they were. A record of that type holding anything else reads as no change, and no app may declare it.
//! - A change to the vault names the tenant, the app, the scope and the name, its app from the data key that app's
//!   handle made and from no other key, so two apps sealing one name journal different changes, and a record naming
//!   less, the bare name among them, reads as no change.
//! - The table: one object per key under the cluster's prefix, one text per id, whatever an id holds. An object
//!   holds the key only wrapped, opens only under its root key and for its own id, and destroying a key lists its
//!   id and then deletes its object, so a crash between them is finished by running the steps again.
//! - Sealing keeps to RFC 8439's own vectors.
//!
//! The script builds this file against v2's crates and runs it. Exit 1 is a broken rule.

#[path = "../one-authorizer/with_authorizer.rs"]
mod with_authorizer;

use with_authorizer::with_authorizer;
use std::collections::BTreeMap;
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};

use temper_check::loader_checks::{Ceilings, Problem, check_app};
use temper_ir::encoding::Canonical;
use temper_ir::errors::InputError;
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::Policy;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, OUTSIDE_CHANGE_RECORD, Record};
use temper_ir::limits::{Bytes, Milliseconds};
use temper_ir::schema::InputSchema;
use temper_ir::scope::{AppScope, TenantScope};
use temper_ir::values::{Blob, Int, Name, OpaqueId, Text, Time, Type, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::{
    CommitCause, CommitKey, CommitRecord, KernelCause, KernelMove, MoveMachine, MoveReply, MoveRequest, RefusedFor,
    Serving, WRITES_CHECKPOINTS, checkpoint_again, checkpoint_of, checkpoint_position, dedup_bucket_entries,
    dedup_bucket_row, dedup_buckets_after, dedup_buckets_of, fire_key,
};
use temper_kernel::dedup::{DedupEntry, bucket_of};
use temper_kernel::keys::{KeyId, KeyTable, KeyTableError, KeyWrapper, ObjectStep, RootKey, TenantKey, VaultKey};
use temper_kernel::scope::{RunningScope, ScopeHandle, mint_running};
use temper_kernel::log::{LOG_PREFIX, LOG_SCHEMA_BEFORE, LOG_SCHEMA_TWO_BEFORE, LOG_SCHEMA_VERSION, log_key};
use temper_kernel::outside::{Journaled, OutsideChange};
use temper_kernel::platform::PlatformMachine;
use temper_kernel::read_models;
use temper_kernel::seal::{KeyBytes, KeyMaterial, Nonce, open, seal};
use temper_kernel::{ActorMachine, DueTimer, MachineError, Row, Txn};
use temper_step::{Planned, TransitionTable};

const NOW: u64 = 5_000;
const ROOT: KeyBytes = [0x11; 32];
const ANOTHER_ROOT: KeyBytes = [0x22; 32];
const PLAIN: KeyBytes = [0x5a; 32];
const NONCE: Nonce = Nonce([0x07; 12]);
const CLUSTER: &str = "cluster-one";
/// What must never show in a row: this long a run of a key's or an object's bytes is no accident.
const RUN: usize = 8;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a fixture's name is a name")
}

fn opaque(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_string())
}

fn someone() -> Principal {
    Principal::verified(CallerKind::Person, opaque("someone"), None)
}

// ---- what a shell does ----

/// One actor's rows behind the transaction, and what left with them.
#[derive(Default)]
struct Rows {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    left: usize,
}

impl Txn for Rows {
    fn now(&self) -> u64 {
        NOW
    }

    fn epoch(&self) -> u64 {
        1
    }

    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(self.rows.get(key).cloned())
    }

    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.rows.insert(key.to_vec(), value.to_vec());
        Ok(())
    }

    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.rows.remove(key);
        Ok(())
    }

    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let under = self.rows.iter().filter(|(key, _)| key.starts_with(prefix) && key.as_slice() >= start);
        Ok(under.take(most).map(|(key, value)| (key.clone(), value.clone())).collect())
    }

    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        self.left += 1;
        Ok(())
    }

    fn set_timer(&mut self, _name: &str, _deadline_ms: u64, _payload: &[u8], _retries: u32) -> Result<(), MachineError> {
        self.left += 1;
        Ok(())
    }

    fn cancel_timer(&mut self, _name: &str) -> Result<(), MachineError> {
        self.left += 1;
        Ok(())
    }
}

/// The store that holds the table's objects.
#[derive(Clone, Default, PartialEq, Debug)]
struct Objects(BTreeMap<String, Vec<u8>>);

impl Objects {
    fn run(&mut self, step: &ObjectStep) {
        match step {
            ObjectStep::Write { object, bytes } => {
                self.0.insert(object.clone(), bytes.clone());
            }
            ObjectStep::Delete { object } => {
                self.0.remove(object);
            }
        }
    }
}

// ---- an app ----

fn status_type() -> Type {
    Type::Sum([(name("Open"), None), (name("Shipped"), None)].into())
}

fn order_record(called: &str) -> Record {
    Record {
        name: name(called),
        fields: vec![Field {
            name: name("status"),
            ty: status_type(),
            index: false,
            server_derived: false,
            personal_to: None,
            initial: Some(Value::Sum {
                variant: name("Open"),
                payload: None,
            }),
            elements_owned_by: None,
            third_party: None,
            short_lived: None,
            sentence: None,
        }],
        status: name("status"),
        superstates: Vec::new(),
        alternate_ids: Vec::new(),
        parent: None,
        status_sentences: Default::default(),
    }
}

fn order_action(called: &str, sources: Sources, effects: Vec<Effect>) -> Action {
    Action {
        name: name(called),
        record: name("Order"),
        sources,
        input: InputSchema { keys: Vec::new() },
        guard: Vec::new(),
        effects,
        follow_ons: Vec::new(),
        published: false,
        sentence: None,
    }
}

fn app_of(record: Record, actions: Vec<Action>) -> App {
    App {
        records: vec![record],
        actions,
        rules: Vec::new(),
        timers: Vec::new(),
        imports: Vec::new(),
        integrations: Vec::new(),
        module_contracts: Vec::new(),
        converters: Vec::new(),
        policy: Policy::default(),
        limits: Vec::new(),
    }
}

fn orders() -> App {
    let shipped = Effect::Set {
        on: Target::This,
        field: name("status"),
        value: Expr::Literal(Value::Sum {
            variant: name("Shipped"),
            payload: None,
        }),
    };
    app_of(
        order_record("Order"),
        vec![
            order_action("Open", Sources::Absent, Vec::new()),
            order_action("Ship", Sources::Statuses(vec![name("Open")]), vec![shipped]),
        ],
    )
}

const CEILINGS: Ceilings = Ceilings {
    destination_deadline: Milliseconds(1),
};

/// Each move a fixture makes is a write of its own, so it comes under a key of its own (S-COMMIT-03).
static NEXT_KEY: AtomicU64 = AtomicU64::new(0);

fn request(action: &str, record: &str) -> MoveRequest {
    MoveRequest {
        set: name("Order"),
        action: name(action),
        record: opaque(record),
        input: Vec::new(),
        principal: someone(),
        key: format!("a fixture's key {}", NEXT_KEY.fetch_add(1, Ordering::Relaxed)),
        trace_context: Vec::new(),
        platform_positions: Vec::new(),
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    }
}

fn serving() -> Serving {
    Serving {
        bundle: "a fixture's bundle".to_string(),
        control_position: 0,
    }
}

/// Runs a request through the seam, as a host does.
fn asked(machine: &mut MoveMachine, one: &MoveRequest, rows: &mut Rows) -> Result<MoveReply, MachineError> {
    MoveReply::from_bytes(&machine.handle(&one.to_bytes()?, rows)?)
}

/// Fires a timer through the seam, as a host does. A commit arms it first, due by now and writing nothing, since a
/// delivery with no arming fires nothing, and the fire comes under that arming's key.
fn fired(machine: &mut MoveMachine, one: &MoveRequest, rows: &mut Rows) -> Result<(), MachineError> {
    fired_from(machine, one, rows, CommitRecord::to_row)
}

/// The same, with the arming's row as `row` writes it.
fn fired_from(
    machine: &mut MoveMachine,
    one: &MoveRequest,
    rows: &mut Rows,
    row: impl FnOnce(&CommitRecord) -> Result<Vec<u8>, MachineError>,
) -> Result<(), MachineError> {
    let armed_at = u64::try_from(rows.rows.keys().filter(|key| key.starts_with(LOG_PREFIX)).count()).expect("few rows");
    rows.put(&log_key(armed_at), &row(&arming_of(one, armed_at, None))?)?;
    the_fire_of(machine, one, armed_at, rows)
}

const FIRE: &str = "fire";

/// The commit at this position that arms `fire` for this move, on this record or, as log schema 5's did, on none.
fn arming_of(one: &MoveRequest, armed_at: u64, moved: Option<(Name, OpaqueId)>) -> CommitRecord {
    let timer = name(FIRE);
    let due = Time(Int::from_i128(i128::from(NOW)));
    CommitRecord {
        position: armed_at,
        action: one.action.clone(),
        cause: CommitCause::Move(Cause::Request),
        principal: someone(),
        commit_time: due.clone(),
        written: Vec::new(),
        key: CommitKey::Caller("a fixture's arming".to_string()),
        params_digest: Vec::new(),
        bundle: serving().bundle,
        control_position: serving().control_position,
        platform_positions: Vec::new(),
        follow_ons: vec![Planned::ArmTimer {
            timer: timer.clone(),
            at: Value::Time(due.clone()),
            input: BTreeMap::new(),
        }],
        follow_on_keys: vec![CommitKey::Kernel(b"a fixture's fire".to_vec())],
        next_due: Some(due),
        trace_context: Vec::new(),
        refused: None,
        fired: None,
        caused_by: None,
        message_outcome: None,
        claims: Vec::new(),
        asked_effects: Vec::new(),
        effect_journal: Vec::new(),
        previous_hash: Vec::new(),
        asked_modules: Vec::new(),
        module_journal: Vec::new(),
        egress_journal: Vec::new(),
        moved,
        standing: CauseStanding::MayChangeApps,
    }
}

/// The delivery of the arming of `fire` made at this position.
fn the_fire_of(machine: &mut MoveMachine, one: &MoveRequest, armed_at: u64, rows: &mut Rows) -> Result<(), MachineError> {
    let timer = name(FIRE);
    let fire = MoveRequest {
        key: fire_key(armed_at, &timer),
        ..one.clone()
    };
    let delivered = DueTimer {
        name: FIRE.to_string(),
        deadline_ms: 0,
        attempt: 0,
        payload: fire.to_bytes()?,
    };
    machine.on_timer(&delivered, rows)
}

// ---- the log's one schema ----

/// The stored form of a cause's standing, which ends a row of this version: its word, as text.
fn standing_bytes(standing: CauseStanding) -> Vec<u8> {
    let word = match standing {
        CauseStanding::MayChangeApps => "may_change_apps",
        CauseStanding::MayNot => "may_not",
    };
    let mut bytes = Vec::new();
    let _ = Text::new(word).encode(&mut bytes, temper_ir::limits::DepthLeft::of(temper_ir::limits::RECURSION));
    bytes
}

/// A row of log schema 6 as the release before wrote this commit: this version's row, which ends with its cause's
/// standing, without it, under version 6.
fn row_of_schema_6(commit: &CommitRecord) -> Result<Vec<u8>, MachineError> {
    let row = commit.to_row()?;
    let ours = version_bytes(LOG_SCHEMA_VERSION);
    let standing = standing_bytes(commit.standing);
    let rest = row.strip_prefix(ours.as_slice()).and_then(|rest| rest.strip_suffix(standing.as_slice()));
    match rest {
        Some(rest) => Ok([version_bytes(LOG_SCHEMA_BEFORE), rest.to_vec()].concat()),
        None => Err(MachineError("a commit's row does not end with its standing".to_string())),
    }
}

/// A row of log schema 5 as the release two before wrote this commit: version 6's row, which ends with the record
/// moved, without that record, under version 5. Only a commit with no record moved has one.
fn row_of_schema_5(commit: &CommitRecord) -> Result<Vec<u8>, MachineError> {
    let row = row_of_schema_6(commit)?;
    let before = version_bytes(LOG_SCHEMA_BEFORE);
    let rest = row.strip_prefix(before.as_slice()).and_then(|rest| rest.strip_suffix(&[0]));
    match rest.filter(|_| commit.moved.is_none()) {
        Some(rest) => Ok([version_bytes(LOG_SCHEMA_TWO_BEFORE), rest.to_vec()].concat()),
        None => Err(MachineError("a commit with a record moved has no row of schema 5".to_string())),
    }
}

/// The rule of the window (S-EVOLVE-04, focus a Forum post): a build reads its own version and the two
/// before it, each through that version's own reader, and no other. A move's commit holds the record it moved and
/// its cause's standing. A commit of version 6 reads with its record moved and its cause as one that may not change
/// apps; one of version 5 with no record moved and the same; and a row of this version under either older number is
/// refused, so each older reader reads nothing past its own form. The arming a version 5 commit left fires under the
/// seam row named by its timer alone (S-WORK-01), and a fire whose stored request a build before the standing wrote
/// commits as a cause that may not change apps (S-POLICY-09).
fn an_old_commit_reads_and_its_arming_fires(broken: &mut Vec<String>) -> Result<(), MachineError> {
    let mut machine = with_authorizer(TransitionTable::new(orders()), serving());
    let mut rows = Rows::default();
    let opened = asked(&mut machine, &request("Open", "old"), &mut rows)?;
    if opened != (MoveReply::Applied { position: 0 }) {
        broken.push(format!("Open answered {opened:?}"));
    }
    let Some(first) = rows.rows.get(&log_key(0)).cloned() else {
        broken.push("Open left no commit".to_string());
        return Ok(());
    };
    let commit = CommitRecord::from_row(&first)?;
    if commit.moved != Some((name("Order"), opaque("old"))) {
        broken.push(format!("a move's commit holds {:?} as the record it moved", commit.moved));
    }
    if commit.standing != CauseStanding::MayChangeApps {
        broken.push(format!("a move's commit holds {:?} as its cause's standing, not its request's", commit.standing));
    }
    let rest = first.strip_prefix(version_bytes(LOG_SCHEMA_VERSION).as_slice()).unwrap_or_default();
    for older in [LOG_SCHEMA_BEFORE, LOG_SCHEMA_TWO_BEFORE] {
        if CommitRecord::from_row(&[version_bytes(older), rest.to_vec()].concat()).is_ok() {
            let older = String::from_utf8_lossy(older);
            broken.push(format!("a commit row of this version was read under schema version {older}"));
        }
    }
    let may_not = CommitRecord {
        standing: CauseStanding::MayNot,
        ..commit.clone()
    };
    match row_of_schema_6(&commit).and_then(|row| CommitRecord::from_row(&row)) {
        Ok(read) if read == may_not => {}
        read => broken.push(format!("a commit row of schema version 6 read as {read:?}")),
    }
    let unmoved = CommitRecord {
        moved: None,
        ..may_not
    };
    match row_of_schema_5(&unmoved).and_then(|row| CommitRecord::from_row(&row)) {
        Ok(read) if read == unmoved => {}
        read => broken.push(format!("a commit row of schema version 5 read as {read:?}")),
    }
    fired_from(&mut machine, &request("Ship", "old"), &mut rows, row_of_schema_5)?;
    match rows.rows.get(&log_key(2)).map(|row| CommitRecord::from_row(row)) {
        Some(Ok(fire))
            if fire.cause == CommitCause::Move(Cause::TimerFire)
                && fire.refused.is_none()
                && fire.fired == Some(name("fire"))
                && fire.caused_by == Some(1)
                && fire.moved == Some((name("Order"), opaque("old"))) => {}
        fire => broken.push(format!("the arming a commit of schema version 5 left fired as {fire:?}")),
    }
    an_old_fire_is_a_cause_that_may_not(broken)?;
    an_old_arming_ends_when_its_name_is_armed_again(broken)
}

/// A fire whose stored request a build before the standing wrote, which ends at its set, commits as a cause that may
/// not change apps, and one this build wrote keeps its request's standing.
fn an_old_fire_is_a_cause_that_may_not(broken: &mut Vec<String>) -> Result<(), MachineError> {
    for (old, kept) in [(true, CauseStanding::MayNot), (false, CauseStanding::MayChangeApps)] {
        let mut machine = under_the_door(TransitionTable::new(orders()), serving());
        let mut rows = Rows::default();
        let ship = request("Ship", "old");
        asked(&mut machine, &request("Open", "old"), &mut rows)?;
        rows.put(&log_key(1), &arming_of(&ship, 1, None).to_row()?)?;
        let fire = MoveRequest {
            key: fire_key(1, &name(FIRE)),
            ..ship.clone()
        };
        let mut payload = fire.to_bytes()?;
        if old {
            let mut standing = Vec::new();
            let _ = Value::Text(Text::new("may_change_apps")).encode(
                &mut standing,
                temper_ir::limits::DepthLeft::of(temper_ir::limits::RECURSION),
            );
            match payload.strip_suffix(standing.as_slice()) {
                Some(before) => payload = before.to_vec(),
                None => broken.push("a fire's stored request does not end with its standing".to_string()),
            }
        }
        let delivered = DueTimer {
            name: FIRE.to_string(),
            deadline_ms: 0,
            attempt: 0,
            payload,
        };
        machine.on_timer(&delivered, &mut rows)?;
        match rows.rows.get(&log_key(2)).map(|row| CommitRecord::from_row(row)) {
            Some(Ok(fire)) if fire.cause == CommitCause::Move(Cause::TimerFire) && fire.standing == kept => {}
            fire => {
                let form = if old { "a build before the standing's" } else { "this build's" };
                broken.push(format!("a fire whose stored request is {form} committed as {fire:?}, not as {kept:?}"));
            }
        }
    }
    Ok(())
}

/// An arming a commit of schema version 5 left is one per name, so a record's later arming of its timer replaces it, as
/// a later arming of the name did under version 5, and its delivery fires nothing (S-WORK-01).
fn an_old_arming_ends_when_its_name_is_armed_again(broken: &mut Vec<String>) -> Result<(), MachineError> {
    let mut machine = with_authorizer(TransitionTable::new(orders()), serving());
    let mut rows = Rows::default();
    let ship = request("Ship", "old");
    asked(&mut machine, &request("Open", "old"), &mut rows)?;
    rows.put(&log_key(1), &row_of_schema_5(&arming_of(&ship, 1, None))?)?;
    let again = CommitRecord {
        key: CommitKey::Caller("a fixture's second arming".to_string()),
        follow_on_keys: vec![CommitKey::Kernel(b"a fixture's second fire".to_vec())],
        ..arming_of(&ship, 2, Some((name("Order"), opaque("old"))))
    };
    rows.put(&log_key(2), &again.to_row()?)?;
    the_fire_of(&mut machine, &ship, 1, &mut rows)?;
    if let Some(row) = rows.rows.get(&log_key(3)) {
        let fire = CommitRecord::from_row(row);
        broken.push(format!("an arming of schema version 5 that a record's arming of its name replaced fired as {fire:?}"));
    }
    Ok(())
}

fn version_bytes(version: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let _ = version.to_vec().encode(&mut bytes, temper_ir::limits::DepthLeft::of(temper_ir::limits::RECURSION));
    bytes
}

/// Whether these commits' dedup buckets, folded in two checkpoints, the first at the commit before `split` and the
/// second at the last, the second merging into the rows the first wrote as a live checkpoint does, hold every entry one
/// fold of them gives, each with its chain head and in its bucket's row.
fn two_checkpoints_hold(app: &App, commits: &[CommitRecord], split: usize) -> Result<bool, MachineError> {
    let (before, after) = commits.split_at(split);
    let mut rows: BTreeMap<u64, Vec<u8>> = dedup_buckets_of(app, before)?.into_iter().collect();
    let checkpoint = checkpoint_of(app, before)?;
    let second = dedup_buckets_after(app, Some(&checkpoint), after, |bucket| Ok(rows.get(&bucket).cloned()))?;
    rows.extend(second);
    for (bucket, row) in dedup_buckets_of(app, commits)? {
        let Some(held) = rows.get(&bucket) else {
            return Ok(false);
        };
        let held = dedup_bucket_entries(held)?;
        if !dedup_bucket_entries(&row)?.iter().all(|entry| held.contains(entry)) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Every row is a commit in the one schema or what folding the log says it is, and the commits are the log, from its
/// first position on. A log starts at 0, or at its checkpoint once the commits before were taken out behind it
/// (S-LOG-10). The checkpoint is a row of its own, at the log's first position: of a log that starts at 0 it is what
/// folding its first commit gives; of one taken out behind it, which this can't fold again, it reads as a checkpoint
/// at that position and no other row. A release that writes no checkpoint (`WRITES_CHECKPOINTS`) stores none at a log
/// that starts at 0, so a row there is a second journal.
fn every_row_is_the_log_or_folds_from_it(rows: &Rows, broken: &mut Vec<String>) -> Vec<CommitRecord> {
    let app = orders();
    let mut commits = Vec::new();
    let mut folded = BTreeMap::new();
    let mut starts = None;
    for (key, row) in rows.rows.iter().filter(|(key, _)| key.starts_with(LOG_PREFIX)) {
        let shown = String::from_utf8_lossy(key).into_owned();
        if !row.starts_with(&version_bytes(LOG_SCHEMA_VERSION)) {
            broken.push(format!("the commit row {shown} does not start with the schema's version"));
        }
        let commit = match CommitRecord::from_row(row) {
            Ok(commit) => commit,
            Err(why) => {
                broken.push(format!("the row {shown} is not in the log's schema: {why:?}"));
                continue;
            }
        };
        if commit.to_row().as_ref() != Ok(row) {
            broken.push(format!("the row {shown} has more than one form"));
        }
        let first = *starts.get_or_insert(commit.position);
        let at = first.saturating_add(u64::try_from(commits.len()).expect("few commits"));
        if log_key(commit.position) != *key || commit.position != at {
            broken.push(format!("the row {shown} holds the commit at position {}", commit.position));
        }
        folded.extend(read_models::rows_of(commit.position, None));
        commits.push(commit);
    }
    if let Some(first) = starts.filter(|first| *first != 0 || WRITES_CHECKPOINTS) {
        let key = read_models::checkpoint_key(first);
        let checkpoint = match (first, rows.rows.get(&key)) {
            (0, _) => checkpoint_of(&app, &commits[..1]).ok(),
            (_, Some(row)) => (checkpoint_position(&app, row).ok() == Some(first)).then(|| row.clone()),
            (_, None) => None,
        };
        match checkpoint {
            Some(row) => {
                folded.insert(key, row);
            }
            None => broken.push(format!("the log starts at {first} with no checkpoint there that folding it gives")),
        }
    }
    // The dedup buckets (a Forum post): of a log that starts at 0, those its checkpoint there writes, as folding its
    // first commit gives them; of one taken out behind its checkpoint, which this can't fold again, each row that reads
    // as a bucket's and holds only entries whose keys fall in that bucket.
    match starts {
        Some(0) if WRITES_CHECKPOINTS => match dedup_buckets_of(&app, &commits[..1]) {
            Ok(written) => {
                for (bucket, row) in written {
                    folded.insert(read_models::dedup_bucket_key(bucket), row);
                }
            }
            Err(why) => broken.push(format!("folding the log's first commit gives no dedup buckets: {why:?}")),
        },
        // A release that writes no checkpoint writes no bucket either, so a log from 0 there keeps none.
        Some(0) | None => {}
        Some(_) => {
            let buckets = rows.rows.iter().filter(|(key, _)| key.starts_with(read_models::DEDUP_BUCKET_PREFIX));
            for (key, row) in buckets {
                let in_its_bucket = |key_of: &CommitKey| {
                    bucket_of(key_of).is_ok_and(|bucket| read_models::dedup_bucket_key(bucket) == *key)
                };
                // A bucket is written only when an entry falls in it, so an empty one is no bucket's row.
                let holds = |entries: &[(DedupEntry, Vec<u8>)]| {
                    !entries.is_empty() && entries.iter().all(|(entry, _)| in_its_bucket(&entry.key))
                };
                if dedup_bucket_entries(row).is_ok_and(|entries| holds(&entries)) {
                    folded.insert(key.clone(), row.clone());
                }
            }
        }
    }
    // The log's checkpoint, read and written again, is the row it was: each part reads back whole, the chain heads of
    // its dedup entries among them, so what the release that writes checkpoints stores reads here (S-LOG-10).
    if starts == Some(0) {
        let again = checkpoint_of(&app, &commits).and_then(|row| Ok(checkpoint_again(&app, &row)? == row));
        if !matches!(again, Ok(true)) {
            broken.push(format!("the log's checkpoint, read and written again, is not the row it was: {again:?}"));
        }
        // Its dedup buckets the same way, now that the checkpoint keeps none inline: each holds an entry, and each entry
        // with its chain head reads back whole and writes the row it was.
        let buckets = dedup_buckets_of(&app, &commits);
        let read_again = |row: &[u8]| -> Result<bool, MachineError> {
            let entries = dedup_bucket_entries(row)?;
            Ok(!entries.is_empty() && dedup_bucket_row(&entries)? == row)
        };
        let again = buckets.and_then(|buckets| {
            buckets.iter().try_fold(true, |all, (_, row)| Ok(all && read_again(row.as_slice())?))
        });
        if !matches!(again, Ok(true)) {
            broken.push(format!("the log's dedup buckets, read and written again, are not the rows they were: {again:?}"));
        }
        // And folded in two checkpoints, split at each commit, they hold every entry one fold gives, each with its chain
        // head: every checkpoint after an actor's first merges its entries into the rows the one before wrote.
        for split in 1..commits.len() {
            let held = two_checkpoints_hold(&app, &commits, split);
            if !matches!(held, Ok(true)) {
                broken.push(format!(
                    "the log's dedup buckets, folded in two checkpoints split at commit {split}, do not hold what one \
                     fold gives: {held:?}"
                ));
            }
        }
    }
    let beyond: BTreeMap<_, _> = rows.rows.iter().filter(|(key, _)| !key.starts_with(LOG_PREFIX)).collect();
    for (key, row) in &beyond {
        if folded.get(*key) != Some(*row) {
            let shown = String::from_utf8_lossy(key);
            broken.push(format!(
                "the row {shown} is no commit, and folding the log does not give it: a second journal beside the log"
            ));
        }
    }
    if folded.len() != beyond.len() {
        broken.push("folding the log gives rows the actor's store does not hold".to_string());
    }
    commits
}

fn moves_leave_only_the_log(broken: &mut Vec<String>) -> Result<Rows, MachineError> {
    let app = orders();
    if let Err(why) = check_app(&app, &CEILINGS) {
        broken.push(format!("the loader refused the fixture app: {why:?}"));
    }
    let mut machine = with_authorizer(TransitionTable::new(app), serving());
    let mut rows = Rows::default();
    let wanted = |position| MoveReply::Applied { position };
    for (one, reply) in [
        (request("Open", "first"), wanted(0)),
        (request("Ship", "first"), wanted(1)),
        (request("Open", "second"), wanted(2)),
    ] {
        let said = asked(&mut machine, &one, &mut rows)?;
        if said != reply {
            broken.push(format!("{} answered {said:?}", one.action.as_str()));
        }
    }
    every_row_is_the_log_or_folds_from_it(&rows, broken);
    // A refused request writes nothing, and a refused fire journals its outcome, in the log.
    let before = rows.rows.clone();
    let again = request("Ship", "first");
    let said = asked(&mut machine, &again, &mut rows)?;
    if !matches!(said, MoveReply::Refused { reason: RefusedFor::WrongStatus }) {
        broken.push(format!("a repeat of Ship answered {said:?}"));
    }
    if rows.rows != before {
        broken.push("a refused request wrote something".to_string());
    }
    fired(&mut machine, &again, &mut rows)?;
    let commits = every_row_is_the_log_or_folds_from_it(&rows, broken);
    match commits.last() {
        Some(last) if last.refused == Some(RefusedFor::WrongStatus) && last.cause == CommitCause::Move(Cause::TimerFire) => {}
        last => broken.push(format!("a refused fire journaled {last:?}")),
    }
    // A commit the kernel makes on its own goes by the same append, and leaves as little beside it.
    let cause = KernelCause::Move { position: 0 };
    machine.handle(&KernelMove { cause }.to_bytes(), &mut rows)?;
    let commits = every_row_is_the_log_or_folds_from_it(&rows, broken);
    match commits.last() {
        Some(last) if last.cause == CommitCause::Kernel(cause) => {}
        last => broken.push(format!("a kernel move journaled {last:?}")),
    }
    if rows.left != 0 {
        broken.push(format!("these moves left {} things through the seam", rows.left));
    }
    Ok(rows)
}

/// Every version up to this one and the two past it. A second format arrives as a reader that also takes the next
/// version, or as a bump that keeps reading an earlier one.
fn nearby_versions(broken: &mut Vec<String>) -> Vec<Vec<u8>> {
    let ours = std::str::from_utf8(LOG_SCHEMA_VERSION).ok().and_then(|text| text.parse::<u64>().ok());
    let Some(ours) = ours else {
        broken.push(format!("the schema's version {LOG_SCHEMA_VERSION:?} is no number, so its neighbours can't be tried"));
        return Vec::new();
    };
    let others = (0..=ours + 2).filter(|version| *version != ours);
    others.map(|version| version.to_string().into_bytes()).collect()
}

fn the_schema_is_versioned(rows: &Rows, broken: &mut Vec<String>) {
    let Some(row) = rows.rows.get(&log_key(0)) else {
        broken.push("no commit at the log's first position".to_string());
        return;
    };
    let ours = version_bytes(LOG_SCHEMA_VERSION);
    let Some(rest) = row.strip_prefix(ours.as_slice()) else {
        return;
    };
    // One that starts with this version's bytes too, so a reader that compares a prefix reads it.
    let later = [LOG_SCHEMA_VERSION, b"0"].concat();
    let mut others = vec![b"another".to_vec(), later, Vec::new()];
    others.extend(nearby_versions(broken));
    for other in others {
        let row = [version_bytes(&other), rest.to_vec()].concat();
        if CommitRecord::from_row(&row).is_ok() {
            broken.push(format!("a commit row of schema version {other:?} was read as this one"));
        }
    }
    if CommitRecord::from_row(rest).is_ok() {
        broken.push("a commit row with no schema version was read".to_string());
    }
    if CommitRecord::from_row(row).is_err() {
        broken.push("a commit row of this schema version was refused".to_string());
    }
}

// ---- journaled moves on the stores outside ----

/// A handle from the one authorizer, on the name the runtime would hold an actor under.
fn app_handle(tenant: u128, app: u128) -> ScopeHandle<AppScope> {
    match mint_running(&format!("t{tenant:032x}-a{app:032x}-actor")) {
        Ok(RunningScope::Actor(actor)) => actor.app(),
        _ => panic!("a fixture's actor is an actor"),
    }
}

fn tenant_handle(tenant: u128) -> ScopeHandle<TenantScope> {
    app_handle(tenant, 1).tenant()
}

fn every_id() -> Vec<KeyId> {
    let (tenant, app) = (tenant_handle(7), app_handle(7, u128::MAX));
    let mut ids = vec![
        KeyId::of_tenant(&tenant, TenantKey::Data),
        KeyId::of_tenant(&tenant, TenantKey::Identity),
        KeyId::of_tenant(&tenant_handle(8), TenantKey::Data),
        KeyId::of_app(&app),
        KeyId::of_app(&app_handle(7, 1)),
        KeyId::of_app(&app_handle(8, u128::MAX)),
    ];
    // What an id holds is a caller's, so these are what would climb out of a prefix or make two ids one text.
    for held in ["ada", "../../other-cluster/keys", "a/b", "a", "\u{e9}t\u{e9}"] {
        ids.push(KeyId::of_user(&tenant, opaque(held)));
        ids.push(KeyId::per_record(&app, name("Order"), opaque(held)));
        ids.push(KeyId::short_lived(&app, name("Order"), opaque(held), name("code")));
    }
    ids
}

fn key_id() -> KeyId {
    KeyId::of_user(&tenant_handle(7), opaque("ada"))
}

/// A key scoped to this app, with its scope from the data key the app's handle made.
fn vault_of(app: &ScopeHandle<AppScope>, called: &str) -> VaultKey {
    VaultKey::of_app(&KeyId::of_app(app), name(called)).expect("an app's data key has an app to give")
}

/// A key scoped to one user of this app, the same way.
fn vault_of_user(app: &ScopeHandle<AppScope>, user: &str, called: &str) -> VaultKey {
    VaultKey::of_user(&KeyId::of_app(app), opaque(user), name(called)).expect("an app's data key has an app to give")
}

fn vault_key() -> VaultKey {
    vault_of(&app_handle(7, 1), "stripe")
}

/// Keys that differ only in what names them: the tenant, the app, the scope, the user and the name.
fn every_vault_key() -> Vec<VaultKey> {
    let app = app_handle(7, 1);
    let mut keys = vec![
        vault_of(&app, "stripe"),
        vault_of(&app, "github"),
        vault_of(&app_handle(7, u128::MAX), "stripe"),
        vault_of(&app_handle(8, 1), "stripe"),
        vault_of_user(&app_handle(7, u128::MAX), "ada", "stripe"),
        vault_of_user(&app, "ada", "github"),
    ];
    // What an id holds is a caller's, so these are what would climb out of a prefix or make two keys one text.
    for held in ["ada", "grace", "../../other-cluster/keys", "a/b", "a", "\u{e9}t\u{e9}"] {
        keys.push(vault_of_user(&app, held, "stripe"));
    }
    keys
}

fn every_change() -> Vec<OutsideChange> {
    let blob = Blob {
        hash: vec![0xab; 32],
        size: Bytes(1_024),
    };
    vec![
        OutsideChange::KeyMade { key: key_id() },
        OutsideChange::KeyDestroyed { key: key_id() },
        OutsideChange::VaultSealed { key: vault_key() },
        OutsideChange::VaultRemoved { key: vault_key() },
        OutsideChange::BlobStored { blob: blob.clone() },
        OutsideChange::BlobRemoved { blob },
    ]
}

fn root_table(root: [u8; 32]) -> KeyTable<RootKey> {
    let wrapper = RootKey::from_configuration(KeyMaterial::from_bytes(root));
    KeyTable::new(CLUSTER, wrapper).expect("a fixture's cluster is one segment")
}

/// The commit that names these changes, read back from its row as a store's writer would after a crash, and
/// which must say what the move that journaled them said.
fn journaled(rows: &mut Rows, changes: &[OutsideChange], broken: &mut Vec<String>) -> Result<CommitRecord, MachineError> {
    let mut machine = MoveMachine::new(TransitionTable::new(orders()), serving());
    let told = machine.journal_outside(&request("KernelChange", "the-store"), Cause::Request, changes, rows)?;
    let last = rows.rows.iter().rev().find(|(key, _)| key.starts_with(LOG_PREFIX));
    let row = last.ok_or_else(|| MachineError("no commit for that move".to_string()))?.1;
    let commit = CommitRecord::from_row(row)?;
    if commit.outside_changes()? != told {
        broken.push(format!("journaling {changes:?} said {told:?}, and its commit says otherwise"));
    }
    Ok(commit)
}

fn only_change(commit: &CommitRecord) -> Result<Journaled, MachineError> {
    let changes = commit.outside_changes()?;
    changes
        .into_iter()
        .next()
        .ok_or_else(|| MachineError("a commit named no change".to_string()))
}

/// Each change's record, written out here, so one that holds anything more or names anything else is found:
/// a commit names the key or the hash and never carries the value or the bytes.
fn each_change_holds_only_what_names_it(rows: &mut Rows, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let word = |word: &str| (name("change"), Value::Text(word.to_string().into()));
    let blob = Blob {
        hash: vec![0xab; 32],
        size: Bytes(1_024),
    };
    let held = (name("blob"), Value::Blob(blob));
    let (key, hash) = (key_id().text(), "ab".repeat(32));
    // Written out, since this is what a vault key's own text is held to: its app's prefix, its scope and its name.
    let vault = format!("{}/app/stripe", app_handle(7, 1).app_key_prefix());
    let wanted: [(&str, BTreeMap<Name, Value>); 6] = [
        (key.as_str(), [word("key_made")].into()),
        (key.as_str(), [word("key_destroyed")].into()),
        (vault.as_str(), [word("vault_sealed")].into()),
        (vault.as_str(), [word("vault_removed")].into()),
        (hash.as_str(), [word("blob_stored"), held.clone()].into()),
        (hash.as_str(), [word("blob_removed"), held].into()),
    ];
    let commit = journaled(rows, &every_change(), broken)?;
    if commit.written.len() != wanted.len() {
        broken.push(format!(
            "{} changes wrote {} records, so a commit holds what names no change: {:?}",
            wanted.len(),
            commit.written.len(),
            commit.written
        ));
    }
    let all = commit.written.iter().zip(wanted);
    for (written, (id, fields)) in all {
        if written.record != *OUTSIDE_CHANGE_RECORD || written.id.as_str() != id || written.fields != fields {
            broken.push(format!("a change's record holds {written:?}"));
        }
    }
    Ok(())
}

/// A tenant's apps journal their vault's changes in one platform log, so each must say whose key it is: the tenant,
/// the app, the scope and the name. Each reads back as itself, and a record naming less reads as no change.
fn a_vault_change_names_its_key(rows: &mut Rows, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let mut texts = BTreeMap::new();
    for key in every_vault_key() {
        let text = key.text();
        if text.split('/').any(|part| part == "..") {
            broken.push(format!("{key:?} climbs out of its prefix: {text}"));
        }
        if let Some(other) = texts.insert(text, key.clone()) {
            broken.push(format!("{key:?} and {other:?} have one text"));
        }
        for change in [
            OutsideChange::VaultSealed { key: key.clone() },
            OutsideChange::VaultRemoved { key: key.clone() },
        ] {
            let commit = journaled(rows, std::slice::from_ref(&change), broken)?;
            if *only_change(&commit)?.change() != change {
                broken.push(format!("{change:?} does not read back from the log"));
            }
        }
    }

    // Only an app's data key has an app to give: a tenant's, a user's or a record's gives no scope.
    let (tenant, app) = (tenant_handle(7), app_handle(7, 1));
    for other in [
        KeyId::of_tenant(&tenant, TenantKey::Data),
        KeyId::of_tenant(&tenant, TenantKey::Identity),
        KeyId::of_user(&tenant, opaque("ada")),
        KeyId::per_record(&app, name("Order"), opaque("ada")),
        KeyId::short_lived(&app, name("Order"), opaque("ada"), name("code")),
    ] {
        let scoped = VaultKey::of_app(&other, name("stripe"));
        if scoped.is_some() || VaultKey::of_user(&other, opaque("ada"), name("stripe")).is_some() {
            broken.push(format!("{other:?} gave a vault key its scope"));
        }
    }

    // What a key's text holds, written out: its app's own prefix, its scope and its name.
    let (first, second) = (app_handle(7, 1), app_handle(7, u128::MAX));
    let prefix = first.app_key_prefix();
    for (key, wanted) in [
        (vault_of(&first, "stripe"), format!("{prefix}/app/stripe")),
        (vault_of_user(&first, "ada", "stripe"), format!("{prefix}/user/616461/stripe")),
        (vault_of(&second, "stripe"), format!("{}/app/stripe", second.app_key_prefix())),
    ] {
        if key.text() != wanted {
            broken.push(format!("{key:?} has the text {}, not {wanted}", key.text()));
        }
    }

    // Two apps sealing one name journal different changes, and so does one app with its user's key of that name.
    let sealed = |key: VaultKey| OutsideChange::VaultSealed { key };
    let changes = [
        sealed(vault_of(&first, "stripe")),
        sealed(vault_of(&second, "stripe")),
        sealed(vault_of_user(&first, "ada", "stripe")),
    ];
    let mut records = Vec::new();
    for change in &changes {
        let commit = journaled(rows, std::slice::from_ref(change), broken)?;
        records.push(commit.written);
    }
    for (index, one) in records.iter().enumerate() {
        if records[index + 1..].contains(one) {
            broken.push(format!("{:?} journals what another key's change does: {one:?}", changes[index]));
        }
    }

    // A record that names less, or anything but what a key's text is, is no change.
    let tenant = tenant_handle(7).tenant_key_prefix();
    let mut commit = journaled(rows, &[OutsideChange::VaultSealed { key: vault_key() }], broken)?;
    for bad in [
        String::new(),
        "stripe".to_string(),
        "/app/stripe".to_string(),
        prefix.clone(),
        format!("{prefix}/"),
        format!("{prefix}/stripe"),
        format!("{prefix}/app"),
        format!("{prefix}/app/"),
        format!("{prefix}/app/not a name"),
        format!("{prefix}/app/stripe/more"),
        format!("{prefix}/other/stripe"),
        format!("{prefix}/app/6162/stripe"),
        format!("{prefix}/user/stripe"),
        format!("{prefix}/user/6A/stripe"),
        format!("{prefix}/user/616/stripe"),
        format!("{prefix}/user/ff/stripe"),
        format!("{prefix}/other/6162/stripe"),
        format!("{tenant}/app/stripe"),
        format!("{}/app/stripe", prefix.to_uppercase()),
        format!("{}/app/stripe", prefix.replace('0', "O")),
        "t7-a1-/app/stripe".to_string(),
    ] {
        let Some(written) = commit.written.first_mut() else {
            broken.push("a journaled change wrote no record".to_string());
            return Ok(());
        };
        written.id = opaque(&bad);
        if commit.outside_changes().is_ok() {
            broken.push(format!("{bad:?} read as a vault key"));
        }
    }
    Ok(())
}

/// The position the log's next commit takes: past its last commit, which is where a log that was taken out behind a
/// checkpoint still ends. Any other row is `every_row_is_the_log_or_folds_from_it`'s to judge.
fn next_position(rows: &Rows) -> u64 {
    let last = rows.rows.iter().rev().find(|(key, _)| key.starts_with(LOG_PREFIX));
    last.and_then(|(_, row)| CommitRecord::from_row(row).ok()).map_or(0, |commit| commit.position.saturating_add(1))
}

fn holds_a_run_of(row: &[u8], secret: &[u8]) -> bool {
    secret.windows(RUN).any(|run| row.windows(RUN).any(|at| at == run))
}

fn a_change_is_one_commit_that_names_it(mut rows: Rows, broken: &mut Vec<String>) -> Result<(), MachineError> {
    // Each of them alone, and all of them in one commit.
    let mut asks: Vec<Vec<OutsideChange>> = every_change().into_iter().map(|change| vec![change]).collect();
    asks.push(every_change());
    for changes in asks {
        let (next_before, left_before) = (next_position(&rows), rows.left);
        let commit = journaled(&mut rows, &changes, broken)?;
        if next_position(&rows) != next_before + 1 || rows.left != left_before {
            broken.push(format!("journaling {changes:?} did more than append one commit"));
        }
        // What `outside_changes` reads filters by record type, so a record of another type shows only here.
        if commit.written.len() != changes.len() {
            broken.push(format!(
                "journaling {changes:?} wrote {} records, so its commit holds what names no change",
                commit.written.len()
            ));
        }
        let read: Vec<OutsideChange> = commit.outside_changes()?.iter().map(|one| one.change().clone()).collect();
        if read != changes {
            broken.push(format!("a commit naming {changes:?} reads back as {read:?}"));
        }
        if commit.outside_changes()?.iter().any(|one| one.position() != commit.position) {
            broken.push("a journaled change names another position than its commit's".to_string());
        }
    }
    every_row_is_the_log_or_folds_from_it(&rows, broken);

    // No key, plain or wrapped, in the log.
    let made = journaled(&mut rows, &[OutsideChange::KeyMade { key: key_id() }], broken)?;
    let table = root_table(ROOT);
    let plain = KeyMaterial::from_bytes(PLAIN);
    let ObjectStep::Write { bytes, .. } = table
        .make(&only_change(&made)?, &plain, &NONCE)
        .map_err(|why| MachineError(format!("{why:?}")))?
    else {
        broken.push("making a key is not a write".to_string());
        return Ok(());
    };
    for (key, row) in &rows.rows {
        if holds_a_run_of(row, &PLAIN) || holds_a_run_of(row, &bytes) || holds_a_run_of(key, &PLAIN) {
            broken.push(format!("the row {} holds a key's bytes", String::from_utf8_lossy(key)));
        }
    }

    // A later move decides as it would have, and lands after them.
    let mut machine = with_authorizer(TransitionTable::new(orders()), serving());
    let next = next_position(&rows);
    let said = asked(&mut machine, &request("Open", "third"), &mut rows)?;
    if said != (MoveReply::Applied { position: next }) {
        broken.push(format!("a move after a journaled change answered {said:?}"));
    }
    let said = asked(&mut machine, &request("Ship", "first"), &mut rows)?;
    if !matches!(said, MoveReply::Refused { .. }) {
        broken.push(format!("a journaled change moved a record: Ship answered {said:?}"));
    }

    // A record of that type that holds anything more, or is not what its id says, is no change.
    let mut commit = journaled(&mut rows, &[OutsideChange::KeyMade { key: key_id() }], broken)?;
    let Some(written) = commit.written.first_mut() else {
        broken.push("a journaled change wrote no record".to_string());
        return Ok(());
    };
    written.fields.insert(name("value"), Value::Text("the key itself".to_string().into()));
    if commit.outside_changes().is_ok() {
        broken.push("a change carrying a value read as a change".to_string());
    }
    let mut commit = journaled(&mut rows, &[every_change().remove(4)], broken)?;
    if let Some(written) = commit.written.first_mut() {
        written.id = opaque("cd");
    }
    if commit.outside_changes().is_ok() {
        broken.push("a blob's change under another hash read as a change".to_string());
    }
    Ok(())
}

fn no_app_declares_that_record(broken: &mut Vec<String>) {
    let app = app_of(order_record(OUTSIDE_CHANGE_RECORD), Vec::new());
    match check_app(&app, &CEILINGS) {
        Err(refused) if matches!(refused.problem, Problem::RecordTakesKernelName(_)) => {}
        outcome => broken.push(format!("an app declaring {OUTSIDE_CHANGE_RECORD} was answered {outcome:?}")),
    }
}

// ---- the key table ----

fn each_id_has_one_object_and_one_text(rows: &mut Rows, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let table = root_table(ROOT);
    let keys_under = format!("{CLUSTER}/keys/");
    let mut objects = BTreeMap::new();
    for id in every_id() {
        let text = id.text();
        let object = table.object_of(&id);
        let tail = object.strip_prefix(&keys_under).unwrap_or_default();
        if tail != text || tail.split('/').any(|part| part == "..") {
            broken.push(format!("{id:?}'s object is {object}, not under {keys_under}"));
        }
        if let Some(other) = objects.insert(object, id.clone()) {
            broken.push(format!("{id:?} and {other:?} share an object"));
        }
        // It reads back from the log, and from the destroyed-key list, as itself.
        let commit = journaled(rows, &[OutsideChange::KeyDestroyed { key: id.clone() }], broken)?;
        if *only_change(&commit)?.change() != (OutsideChange::KeyDestroyed { key: id.clone() }) {
            broken.push(format!("{id:?} does not read back from the log"));
        }
        let listed = table.destroy_listed(&format!("{}{text}", table.destroyed_prefix()));
        if listed
            != Ok(ObjectStep::Delete {
                object: table.object_of(&id),
            })
        {
            broken.push(format!("{id:?} on the destroyed-key list is {listed:?}"));
        }
    }
    let tenant = tenant_handle(7).tenant_key_prefix();
    let app = app_handle(7, 1).app_key_prefix();
    for bad in [
        String::new(),
        "data".to_string(),
        format!("{tenant}"),
        format!("{tenant}/"),
        format!("{tenant}/other"),
        format!("{tenant}/data/more"),
        format!("{tenant}/app"),
        format!("{tenant}/record/Order/6162"),
        format!("{app}/data"),
        format!("{app}/user/6162"),
        format!("{app}/app/"),
        format!("{}/data", tenant.replace('0', "O")),
        format!("{}/data", tenant.to_uppercase()),
        "t7-/data".to_string(),
        format!("{tenant}/user/6A"),
        format!("{tenant}/user/616"),
        format!("{tenant}/user/ff"),
        format!("{app}/record/not a name/6162"),
    ] {
        let entry = format!("{}{bad}", table.destroyed_prefix());
        if table.destroy_listed(&entry).is_ok() {
            broken.push(format!("{bad:?} read as a key's id"));
        }
    }
    for cluster in ["", "a/b", "..", "a b"] {
        let wrapper = RootKey::from_configuration(KeyMaterial::from_bytes(ROOT));
        if KeyTable::new(cluster, wrapper).is_ok() {
            broken.push(format!("{cluster:?} made a cluster's prefix"));
        }
    }
    Ok(())
}

/// Whether two keys are one key, by what each seals, since a key gives out nothing else.
fn same_key(one: &KeyMaterial, other: &KeyMaterial) -> bool {
    let probe = |key: &KeyMaterial| seal(key, &NONCE, b"", b"which key is this");
    probe(one) == probe(other)
}

fn opened_or_nothing<W: KeyWrapper>(table: &KeyTable<W>, id: &KeyId, object: &[u8]) -> Option<KeyMaterial> {
    match table.open(id, object) {
        Ok(key) => Some(key),
        Err(KeyTableError::DoesNotOpen) => None,
        Err(_) => None,
    }
}

fn a_key_is_wrapped_and_opens_only_as_itself(rows: &mut Rows, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let table = root_table(ROOT);
    let id = key_id();
    let plain = KeyMaterial::from_bytes(PLAIN);
    let made = journaled(rows, &[OutsideChange::KeyMade { key: id.clone() }], broken)?;
    let step = table
        .make(&only_change(&made)?, &plain, &NONCE)
        .map_err(|why| MachineError(format!("{why:?}")))?;
    let mut store = Objects::default();
    store.run(&step);
    if store.0.len() != 1 {
        broken.push(format!("making one key wrote {} objects", store.0.len()));
    }
    let Some(object) = store.0.get(&table.object_of(&id)).cloned() else {
        broken.push("a key is not in the object its id names".to_string());
        return Ok(());
    };
    if holds_a_run_of(&object, &PLAIN) {
        broken.push("a key's object holds the key unwrapped".to_string());
    }
    match opened_or_nothing(&table, &id, &object) {
        Some(opened) if same_key(&opened, &plain) => {}
        Some(_) => broken.push("a key's object opens as another key".to_string()),
        None => broken.push("a key's object does not open".to_string()),
    }
    if opened_or_nothing(&root_table(ANOTHER_ROOT), &id, &object).is_some() {
        broken.push("a key's object opens under another root key".to_string());
    }
    let other = KeyId::of_user(&tenant_handle(7), opaque("grace"));
    if opened_or_nothing(&table, &other, &object).is_some() {
        broken.push("a key's object opens as another id's".to_string());
    }
    let mut changed = object.clone();
    if let Some(last) = changed.last_mut() {
        *last ^= 1;
    }
    if opened_or_nothing(&table, &id, &changed).is_some() {
        broken.push("a changed object opens".to_string());
    }
    for cut in [0, 4, object.len() - 1] {
        if opened_or_nothing(&table, &id, &object[..cut]).is_some() {
            broken.push(format!("an object cut to {cut} bytes opens"));
        }
    }
    let wrong = journaled(rows, &[OutsideChange::KeyDestroyed { key: id.clone() }], broken)?;
    if table.make(&only_change(&wrong)?, &plain, &NONCE) != Err(KeyTableError::NotWhatWasJournaled) {
        broken.push("a commit that destroys a key made one".to_string());
    }
    if table.destroy(&only_change(&made)?).err() != Some(KeyTableError::NotWhatWasJournaled) {
        broken.push("a commit that makes a key destroyed one".to_string());
    }
    Ok(())
}

fn destroying_lists_the_id_and_deletes_the_object(rows: &mut Rows, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let table = root_table(ROOT);
    let id = key_id();
    let plain = KeyMaterial::from_bytes(PLAIN);
    let misread = |why: KeyTableError| MachineError(format!("{why:?}"));
    let made = journaled(rows, &[OutsideChange::KeyMade { key: id.clone() }], broken)?;
    let mut store = Objects::default();
    store.run(&table.make(&only_change(&made)?, &plain, &NONCE).map_err(misread)?);
    let destroyed = journaled(rows, &[OutsideChange::KeyDestroyed { key: id.clone() }], broken)?;
    let steps = table.destroy(&only_change(&destroyed)?).map_err(misread)?;
    let [first, second] = steps.as_slice() else {
        broken.push(format!("destroying a key takes {steps:?}, and not its two steps"));
        return Ok(());
    };
    let listed_at = match first {
        ObjectStep::Write { object, bytes } if bytes.is_empty() => object.clone(),
        other => {
            broken.push(format!("destroying a key starts with {other:?}, not its id going on the list"));
            return Ok(());
        }
    };
    if *second
        != (ObjectStep::Delete {
            object: table.object_of(&id),
        })
    {
        broken.push(format!("destroying a key ends with {second:?}, not its object going"));
    }
    if table.destroy_listed(&listed_at).as_ref() != Ok(second) {
        broken.push(format!("{listed_at} on the destroyed-key list does not destroy the key"));
    }
    if !listed_at.starts_with(&table.destroyed_prefix()) {
        broken.push(format!("{listed_at} is outside the destroyed-key list"));
    }
    // A crash between the two leaves the key listed, and the steps run again finish it.
    let mut crashed = store.clone();
    crashed.run(first);
    if !crashed.0.contains_key(&listed_at) {
        broken.push("a key's id is not on the list after its first step".to_string());
    }
    for step in &steps {
        crashed.run(step);
    }
    let mut whole = store;
    for step in &steps {
        whole.run(step);
    }
    if crashed != whole {
        broken.push("destroying a key again after a crash ends elsewhere".to_string());
    }
    if whole.0.contains_key(&table.object_of(&id)) {
        broken.push("a destroyed key's object is still there".to_string());
    }
    if whole.0.keys().map(String::as_str).ne([listed_at.as_str()]) {
        broken.push(format!("a destroyed key leaves {:?}", whole.0.keys()));
    }
    let misnamed = format!("{CLUSTER}/keys/{}", id.text());
    if table.destroy_listed(&misnamed).is_ok() {
        broken.push(format!("{misnamed} read as an entry of the destroyed-key list"));
    }
    if !matches!(
        table.destroy_listed(&format!("{}nothing", table.destroyed_prefix())),
        Err(InputError::Malformed { .. })
    ) {
        broken.push("an entry naming no key read as one".to_string());
    }
    Ok(())
}

/// A KMS plugin, which the table can't tell from the root key. This one wraps by something it can't undo, which
/// is enough to see that what it gives is what goes in the object, and that its failure reaches the caller.
struct Plugin;

impl KeyWrapper for Plugin {
    fn wrap_key(&self, _id: &KeyId, plain: &KeyMaterial, nonce: &Nonce) -> Result<Vec<u8>, KeyTableError> {
        Ok(seal(plain, nonce, b"plugin", b""))
    }

    fn unwrap_key(&self, _id: &KeyId, _object: &[u8]) -> Result<KeyMaterial, KeyTableError> {
        Err(KeyTableError::WrapperFailed)
    }
}

fn a_plugin_wraps_as_the_root_key_does(rows: &mut Rows, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let table = KeyTable::new(CLUSTER, Plugin).map_err(|why| MachineError(format!("{why:?}")))?;
    let plain = KeyMaterial::from_bytes(PLAIN);
    let made = journaled(rows, &[OutsideChange::KeyMade { key: key_id() }], broken)?;
    let step = table.make(&only_change(&made)?, &plain, &NONCE);
    let wanted = ObjectStep::Write {
        object: table.object_of(&key_id()),
        bytes: seal(&plain, &NONCE, b"plugin", b""),
    };
    if step != Ok(wanted) {
        broken.push(format!("a plugin's wrapping did not become the object: {step:?}"));
    }
    if !matches!(table.open(&key_id(), b""), Err(KeyTableError::WrapperFailed)) {
        broken.push("a plugin's failure did not reach its caller".to_string());
    }
    Ok(())
}

// ---- sealing ----

/// RFC 8439, section 2.8.2.
const RFC_KEY: [u8; 32] = [
    0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x8b, 0x8c, 0x8d, 0x8e, 0x8f, 0x90, 0x91, 0x92, 0x93,
    0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0x9b, 0x9c, 0x9d, 0x9e, 0x9f,
];
const RFC_NONCE: [u8; 12] = [0x07, 0x00, 0x00, 0x00, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47];
const RFC_BOUND: [u8; 12] = [0x50, 0x51, 0x52, 0x53, 0xc0, 0xc1, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7];
const RFC_PLAIN: &[u8] = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
const RFC_SEALED: [u8; 130] = [
    0xd3, 0x1a, 0x8d, 0x34, 0x64, 0x8e, 0x60, 0xdb, 0x7b, 0x86, 0xaf, 0xbc, 0x53, 0xef, 0x7e, 0xc2, 0xa4, 0xad, 0xed, 0x51,
    0x29, 0x6e, 0x08, 0xfe, 0xa9, 0xe2, 0xb5, 0xa7, 0x36, 0xee, 0x62, 0xd6, 0x3d, 0xbe, 0xa4, 0x5e, 0x8c, 0xa9, 0x67, 0x12,
    0x82, 0xfa, 0xfb, 0x69, 0xda, 0x92, 0x72, 0x8b, 0x1a, 0x71, 0xde, 0x0a, 0x9e, 0x06, 0x0b, 0x29, 0x05, 0xd6, 0xa5, 0xb6,
    0x7e, 0xcd, 0x3b, 0x36, 0x92, 0xdd, 0xbd, 0x7f, 0x2d, 0x77, 0x8b, 0x8c, 0x98, 0x03, 0xae, 0xe3, 0x28, 0x09, 0x1b, 0x58,
    0xfa, 0xb3, 0x24, 0xe4, 0xfa, 0xd6, 0x75, 0x94, 0x55, 0x85, 0x80, 0x8b, 0x48, 0x31, 0xd7, 0xbc, 0x3f, 0xf4, 0xde, 0xf0,
    0x8e, 0x4b, 0x7a, 0x9d, 0xe5, 0x76, 0xd2, 0x65, 0x86, 0xce, 0xc6, 0x4b, 0x61, 0x16, 0x1a, 0xe1, 0x0b, 0x59, 0x4f, 0x09,
    0xe2, 0x6a, 0x7e, 0x90, 0x2e, 0xcb, 0xd0, 0x60, 0x06, 0x91,
];

fn sealing_keeps_to_the_rfc(broken: &mut Vec<String>) {
    let key = KeyMaterial::from_bytes(RFC_KEY);
    let nonce = Nonce(RFC_NONCE);
    if seal(&key, &nonce, &RFC_BOUND, RFC_PLAIN) != RFC_SEALED {
        broken.push("sealing does not give RFC 8439's vector".to_string());
    }
    if open(&key, &nonce, &RFC_BOUND, &RFC_SEALED).as_deref() != Some(RFC_PLAIN) {
        broken.push("opening does not give RFC 8439's plaintext".to_string());
    }
    if open(&key, &nonce, b"something else", &RFC_SEALED).is_some() {
        broken.push("a sealing opens with another bound value".to_string());
    }
    if open(&key, &nonce, &RFC_BOUND, &RFC_SEALED[..8]).is_some() {
        broken.push("a sealing shorter than a tag opens".to_string());
    }
    // Every length around a block, so an edge of the stream or of the padding shows.
    for length in [0, 1, 15, 16, 17, 63, 64, 65, 127, 128, 129] {
        let plain = vec![0x42; length];
        let sealed = seal(&key, &nonce, &plain, &plain);
        if open(&key, &nonce, &plain, &sealed).as_deref() != Some(plain.as_slice()) {
            broken.push(format!("{length} bytes do not come back from sealing"));
        }
    }
}

/// A platform log arms no timer, so nothing a simulator runs fires one. One that came anyway writes no row.
fn a_platform_log_writes_nothing_for_a_timer(broken: &mut Vec<String>) -> Result<(), MachineError> {
    let mut rows = Rows {
        rows: BTreeMap::new(),
        left: 0,
    };
    let timer = DueTimer {
        name: "stray".to_string(),
        deadline_ms: NOW,
        attempt: 0,
        payload: Vec::new(),
    };
    PlatformMachine::default().on_timer(&timer, &mut rows)?;
    if !rows.rows.is_empty() || rows.left != 0 {
        broken.push("a platform log wrote or sent something for a timer it never armed".to_string());
    }
    Ok(())
}

/// Two moves whose keys fall in one dedup bucket, so the log folded in two checkpoints split between them merges the
/// second's entry into the row that holds the first's, as a live actor's checkpoints do (`two_checkpoints_hold`): the
/// other fixtures' logs are too short for two of their keys to share one of the buckets.
fn two_keys_in_one_bucket(broken: &mut Vec<String>) -> Result<(), MachineError> {
    let mut machine = under_the_door(TransitionTable::new(orders()), serving());
    let mut rows = Rows::default();
    let first = request("Open", "first");
    let bucket = bucket_of(&CommitKey::Caller(first.key.clone()))?;
    let mut second = request("Open", "second");
    for n in 0.. {
        second.key = format!("a fixture's key in bucket {bucket}, try {n}");
        if bucket_of(&CommitKey::Caller(second.key.clone()))? == bucket {
            break;
        }
    }
    for one in [&first, &second] {
        let said = asked(&mut machine, one, &mut rows)?;
        if !matches!(said, MoveReply::Applied { .. }) {
            broken.push(format!("a move under a key in bucket {bucket} answered {said:?}"));
        }
    }
    let commits = every_row_is_the_log_or_folds_from_it(&rows, broken);
    let buckets: Result<Vec<u64>, _> = commits.iter().map(|commit| bucket_of(&commit.key)).collect();
    if buckets? != [bucket, bucket] {
        broken.push(format!("the two moves' commits are not both in bucket {bucket}, so no merge was tried"));
    }
    Ok(())
}

fn run(broken: &mut Vec<String>) -> Result<(), MachineError> {
    sealing_keeps_to_the_rfc(broken);
    two_keys_in_one_bucket(broken)?;
    a_platform_log_writes_nothing_for_a_timer(broken)?;
    let mut rows = moves_leave_only_the_log(broken)?;
    the_schema_is_versioned(&rows, broken);
    an_old_commit_reads_and_its_arming_fires(broken)?;
    no_app_declares_that_record(broken);
    each_id_has_one_object_and_one_text(&mut rows, broken)?;
    a_key_is_wrapped_and_opens_only_as_itself(&mut rows, broken)?;
    destroying_lists_the_id_and_deletes_the_object(&mut rows, broken)?;
    a_plugin_wraps_as_the_root_key_does(&mut rows, broken)?;
    a_vault_change_names_its_key(&mut rows, broken)?;
    each_change_holds_only_what_names_it(&mut rows, broken)?;
    a_change_is_one_commit_that_names_it(rows, broken)
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    if let Err(why) = run(&mut broken) {
        broken.push(format!("the real machine could not go on: {why:?}"));
    }
    for line in &broken {
        println!("one-log-schema: {line}");
    }
    if broken.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
