//! The release before the gate (t-v2-delete-starts-a-file), reading a database the release with it left: the commits
//! before its latest checkpoint still waiting for a file, and the checkpoint's wait rows (`trim-wait/`), which that
//! release does not know. It must read the actor as it reads a log it left itself, and its next checkpoint must take the
//! waiting commits out, its moves after it making the same rows as on its own log.
//!
//! Cargo builds no file in this folder (a test is a file directly in `tests/`). It is built at the release before, by
//! copying it into that tree's `crates/temper-sim/tests/`, so it is written to that release's kernel: its `Txn` has no
//! `in_files`. It builds at main before the gate (aae871271) and at the releases nodes run (93c13de47, da97cd1b4).
//!
//! `the_release_before_reads_what_the_gate_left` reads the rows this tree writes, so it reads only at a release that
//! reads this tree's checkpoint form (aae871271 does; 93c13de47 and da97cd1b4 read forms 1 and 2, and main writes 3).
//! `the_release_before_reads_a_gated_log_of_its_own_rows` makes what the gate leaves of the release's own rows, so it
//! reads at any of them. On the box, for each release `R`:
//!
//! ```text
//! # DURABLE_TRIM_ROWS is read when each test is built, so set it on the cargo command, as below.
//! # In this tree: a database with a checkpoint's commits waiting, one row a line.
//! DURABLE_TRIM_ROWS=/tmp/durable-trim-rows.txt \
//!     cargo test -p temper-sim --test durable_trim -- --ignored rows_for_the_release_before --nocapture
//! # The release, reading it.
//! git worktree add /tmp/release-R R
//! cp crates/temper-sim/tests/old_binary/reads_new_rows.rs /tmp/release-R/crates/temper-sim/tests/
//! cd /tmp/release-R && DURABLE_TRIM_ROWS=/tmp/durable-trim-rows.txt \
//!     cargo test -p temper-sim --test reads_new_rows -- --nocapture
//! ```
use std::collections::BTreeMap;
use std::fmt::Debug;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect as Change, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::limits::POLICY_WORK;
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Name, OpaqueId, Type, Value};
use temper_io::read_text;
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::actor_name;
use temper_kernel::commit::{MoveMachine, MoveReply, MoveRequest, Serving};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::outcome::{CallEnded, ReadOutcome, ReadRequest, read_outcome};
use temper_kernel::policy::Authority;
use temper_kernel::read_models::CHECKPOINT_PREFIX;
use temper_kernel::scope::mint_running;
use temper_kernel::{ActorMachine, MachineError, Row, Txn};
use temper_policy::CedarAuthorizer;
use temper_step::TransitionTable;

/// Every kind of caller, each let make every move.
const EVERY_CALLER: [CallerKind; 5] = [
    CallerKind::Person,
    CallerKind::AgentForPerson,
    CallerKind::App,
    CallerKind::Platform,
    CallerKind::Anonymous,
];

/// The one kernel machine serving this app through the one authorizer, with a policy that lets every caller make every move,
/// as checks/one-authorizer's fixture does, and lets a person read every field of every record, which a policy of moves alone
/// refuses (S-POLICY-06).
fn with_authorizer(app: &App, serving: Serving) -> MoveMachine {
    let mut app = app.clone();
    let mut statements = Vec::new();
    for action in &app.actions {
        for caller in EVERY_CALLER {
            statements.push(Statement {
                decision: Decision::Permit,
                who: Who::Caller(caller),
                what: What::Moves {
                    record: RecordRef(action.record.clone()),
                    actions: vec![ActionRef(action.name.clone())],
                },
                condition: None,
            });
        }
    }
    for record in &app.records {
        statements.push(Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Reads {
                record: RecordRef(record.name.clone()),
                fields: ReadFields::All,
            },
            condition: None,
        });
    }
    app.policy = Policy {
        groups: Vec::new(),
        roles: Vec::new(),
        statements,
    };
    let authorizer = CedarAuthorizer::new(&app, POLICY_WORK.value());
    MoveMachine::new(TransitionTable::new(app), serving).under_policy(Box::new(authorizer), Authority::default())
}

const TENANT: &str = "t00000000000000000000000000000001-a00000000000000000000000000000002";
/// What the release with the gate keeps a checkpoint's wait under.
const TRIM_WAIT_PREFIX: &[u8] = b"trim-wait/";
/// Writes this release makes on each copy: past one checkpoint, which comes due every 256 commits at most.
const WRITES: usize = 300;

fn debug(why: impl Debug) -> String {
    format!("{why:?}")
}

fn name(text: &str) -> Result<Name, String> {
    Name::parse(text).map_err(|why| format!("{text}: {why:?}"))
}

/// An actor's store in memory, as the release before's kernel sees one.
#[derive(Clone, Default)]
struct Seam {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    now_ms: u64,
}

impl Txn for Seam {
    fn now(&self) -> u64 {
        self.now_ms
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
        let from = start.max(prefix).to_vec();
        let under = self.rows.range(from..).take_while(|(key, _)| key.starts_with(prefix));
        Ok(under
            .take(most)
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect())
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(&mut self, _: &str, _: u64, _: &[u8], _: u32) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _name: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

impl Seam {
    /// The position of the latest checkpoint, if there is one.
    fn checkpoint(&self) -> Option<u64> {
        let key = self.rows.keys().find(|key| key.starts_with(CHECKPOINT_PREFIX))?;
        std::str::from_utf8(key.strip_prefix(CHECKPOINT_PREFIX)?)
            .ok()?
            .parse()
            .ok()
    }
    /// The commit rows before the latest checkpoint.
    fn before_checkpoint(&self) -> usize {
        let Some(at) = self.checkpoint() else {
            return 0;
        };
        let below = log_key(at);
        let log = self.rows.keys().filter(|key| key.starts_with(LOG_PREFIX));
        log.filter(|key| **key < below).count()
    }
    fn waits(&self) -> usize {
        self.rows.keys().filter(|key| key.starts_with(TRIM_WAIT_PREFIX)).count()
    }
    /// Every row but the waits, which this release never reads.
    fn but_waits(&self) -> BTreeMap<Vec<u8>, Vec<u8>> {
        let rows = self.rows.iter().filter(|(key, _)| !key.starts_with(TRIM_WAIT_PREFIX));
        rows.map(|(key, row)| (key.clone(), row.clone())).collect()
    }
}

fn unhex(text: &str) -> Result<Vec<u8>, String> {
    let digits = text.as_bytes();
    if !digits.len().is_multiple_of(2) {
        return Err(format!("an odd number of hex digits: {text}"));
    }
    digits
        .chunks(2)
        .map(|pair| {
            let pair = std::str::from_utf8(pair).map_err(debug)?;
            u8::from_str_radix(pair, 16).map_err(debug)
        })
        .collect()
}

/// The rows `rows_for_the_release_before` wrote.
fn rows() -> Result<BTreeMap<Vec<u8>, Vec<u8>>, String> {
    let path = option_env!("DURABLE_TRIM_ROWS").ok_or("DURABLE_TRIM_ROWS: not set when this test was built")?;
    let text = read_text(path).map_err(|why| format!("{path}: {why:?}"))?;
    let mut rows = BTreeMap::new();
    for line in text.lines() {
        let (key, value) = line
            .split_once(' ')
            .ok_or_else(|| format!("a line with no value: {line}"))?;
        rows.insert(unhex(key)?, unhex(value)?);
    }
    Ok(rows)
}

/// One record type, `Note`, opened and then written with a body of the caller's, as `durable_trim.rs` has it.
fn app() -> Result<App, String> {
    let open = name("Open")?;
    let to_open = Change::Set {
        on: Target::This,
        field: name("status")?,
        value: Expr::Variant {
            name: open.clone(),
            payload: None,
        },
    };
    let write = Change::Set {
        on: Target::This,
        field: name("body")?,
        value: Expr::Input(name("body")?),
    };
    let action = |called: &str, sources: Sources| -> Result<Action, String> {
        Ok(Action {
            name: name(called)?,
            record: name("Note")?,
            sources,
            input: InputSchema {
                keys: vec![InputKey {
                    name: name("body")?,
                    ty: Type::Text,
                    source: InputSource::Caller,
                }],
            },
            guard: Vec::new(),
            effects: vec![to_open.clone(), write.clone()],
            follow_ons: Vec::new(),
            published: false,
            sentence: None,
        })
    };
    let field = |called: &str, ty: Type| -> Result<Field, String> {
        Ok(Field {
            name: name(called)?,
            ty,
            index: false,
            server_derived: false,
            personal_to: None,
            initial: None,
            elements_owned_by: None,
            third_party: None,
            short_lived: None,
            sentence: None,
        })
    };
    Ok(App {
        records: vec![Record {
            name: name("Note")?,
            fields: vec![
                field("status", Type::Sum([(open, None)].into()))?,
                field("body", Type::Text)?,
            ],
            status: name("status")?,
            superstates: Vec::new(),
            alternate_ids: Vec::new(),
            parent: None,
            status_sentences: BTreeMap::new().into(),
        }],
        actions: vec![
            action("Open", Sources::Absent)?,
            action("Write", Sources::Statuses(vec![name("Open")?]))?,
        ],
        rules: Vec::new(),
        timers: Vec::new(),
        imports: Vec::new(),
        integrations: Vec::new(),
        module_contracts: Vec::new(),
        converters: Vec::new(),
        policy: Policy::default(),
        limits: Vec::new(),
    })
}

/// The note's machine of this release under its one authorizer, started on these rows as a node starts one.
fn machine(rows: &mut Seam) -> Result<MoveMachine, String> {
    let serving = Serving {
        bundle: String::from("a count's bundle"),
        control_position: 0,
    };
    let mut machine = with_authorizer(&app()?, serving);
    let bare = actor_name(&name("Note")?, "n1");
    let running = mint_running(&format!("{TENANT}-{bare}")).map_err(debug)?;
    machine.recovered(Some(&running), rows).map_err(debug)?;
    Ok(machine)
}

fn person() -> Principal {
    let person = OpaqueId::new(String::from("person"));
    Principal::verified(CallerKind::Person, person.clone(), Some(person))
}

/// Note n1's fields as this machine reads them: found, or why not.
fn read(machine: &mut MoveMachine, seam: &mut Seam) -> Result<BTreeMap<Name, Value>, String> {
    let asked = ReadRequest {
        record: name("Note")?,
        id: OpaqueId::new(String::from("n1")),
        principal: person(),
        under: 0,
    };
    let reply = machine.handle(&asked.to_bytes().map_err(debug)?, seam).map_err(debug)?;
    match read_outcome("n1", CallEnded::Replied(&reply)) {
        ReadOutcome::Found { fields, .. } => Ok(fields),
        other => Err(format!("note n1 was not found: {other:?}")),
    }
}

/// This release's body for its write number `at`.
fn body_of(at: usize) -> String {
    format!("old-{at:08}").chars().cycle().take(200).collect()
}

/// This release's write number `at` of note n1.
fn write(machine: &mut MoveMachine, seam: &mut Seam, at: usize) -> Result<(), String> {
    moved(machine, seam, "Write", &format!("release-before-{at}"), body_of(at))
}

/// This release's move `action` of note n1 under `key`, with this body.
fn moved(machine: &mut MoveMachine, seam: &mut Seam, action: &str, key: &str, body: String) -> Result<(), String> {
    let request = MoveRequest {
        set: name("Note")?,
        action: name(action)?,
        record: OpaqueId::new(String::from("n1")),
        input: vec![(String::from("body"), Value::Text(body.into()))],
        principal: person(),
        key: key.to_owned(),
        trace_context: Vec::new(),
        platform_positions: Vec::new(),
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayNot,
        asked: None,
    };
    let reply = machine
        .handle(&request.to_bytes().map_err(debug)?, seam)
        .map_err(debug)?;
    match MoveReply::from_bytes(&reply).map_err(debug)? {
        MoveReply::Applied { .. } => Ok(()),
        other => Err(format!("move {key} was not applied: {other:?}")),
    }
}

/// The database as the release with the gate left it, and the same database as this release would have left it: the
/// commits before the latest checkpoint and the waits taken out. This release reads both alike, and its writes on each
/// make the same rows.
#[test]
fn the_release_before_reads_what_the_gate_left() -> Result<(), String> {
    reads_alike(Seam {
        rows: rows()?,
        now_ms: 1_000_000_000,
    })
}

/// What the gate leaves, made of this release's own rows, so it reads whatever checkpoint form this release writes: the
/// note opened and written by this release until three of its checkpoints have taken commits out, then every commit
/// row it ever wrote put back below its latest checkpoint and a wait row for each checkpoint it stored, as the gate
/// leaves them while its bucket is down (one checkpoint row, since the gate takes an earlier one out at once). This
/// release reads it as its own log, and its next checkpoint takes the commits out.
#[test]
fn the_release_before_reads_a_gated_log_of_its_own_rows() -> Result<(), String> {
    let mut seam = Seam {
        rows: BTreeMap::new(),
        now_ms: 1_000_000_000,
    };
    let mut machine = machine(&mut seam)?;
    let (mut logged, mut checkpoints) = (BTreeMap::new(), Vec::new());
    for at in 0..2_000 {
        seam.now_ms += 5;
        let action = if at == 0 { "Open" } else { "Write" };
        moved(&mut machine, &mut seam, action, &format!("its-own-{at}"), body_of(at))?;
        let log = seam.rows.iter().filter(|(key, _)| key.starts_with(LOG_PREFIX));
        logged.extend(log.map(|(key, row)| (key.clone(), row.clone())));
        if let Some(checkpoint) = seam.checkpoint()
            && checkpoints.last() != Some(&checkpoint)
        {
            checkpoints.push(checkpoint);
        }
        if checkpoints.len() > 3 {
            break;
        }
    }
    let latest = *checkpoints.last().ok_or("this release stored no checkpoint")?;
    if checkpoints.len() < 4 {
        return Err(format!("2,000 writes came to only the checkpoints at {checkpoints:?}"));
    }
    let below = log_key(latest);
    seam.rows.extend(logged.into_iter().filter(|(key, _)| *key < below));
    for checkpoint in checkpoints {
        let digits = log_key(checkpoint).split_off(LOG_PREFIX.len());
        seam.rows
            .insert([TRIM_WAIT_PREFIX, &digits].concat(), checkpoint.to_be_bytes().to_vec());
    }
    reads_alike(seam)
}

/// This release reads the database `left` as it reads the same database as it would have left it, the commits before the
/// latest checkpoint and the waits taken out; its writes on each make the same rows, and its next checkpoint on `left`
/// takes out every commit before it.
fn reads_alike(mut left: Seam) -> Result<(), String> {
    let checkpoint = left.checkpoint().ok_or("the rows hold no checkpoint")?;
    let (waiting, waits) = (left.before_checkpoint(), left.waits());
    if waiting == 0 || waits == 0 {
        return Err(format!(
            "the rows should hold commits before the checkpoint at {checkpoint} and its wait: {waiting} and {waits}"
        ));
    }
    let mut own = left.clone();
    let below = log_key(checkpoint);
    own.rows
        .retain(|key, _| !key.starts_with(TRIM_WAIT_PREFIX) && !(key.starts_with(LOG_PREFIX) && *key < below));
    let mut on_left = (machine(&mut left)?, left);
    let mut on_own = (machine(&mut own)?, own);
    let (read_left, read_own) = (
        read(&mut on_left.0, &mut on_left.1)?,
        read(&mut on_own.0, &mut on_own.1)?,
    );
    if read_left != read_own {
        return Err(String::from(
            "the release before reads note n1 otherwise on the rows the gate left than on its own",
        ));
    }
    for at in 0..WRITES {
        for (machine, seam) in [&mut on_left, &mut on_own] {
            seam.now_ms += 5;
            write(machine, seam, at)?;
        }
    }
    let (left, own) = (&on_left.1, &on_own.1);
    if left.checkpoint() == Some(checkpoint) {
        return Err(format!(
            "{WRITES} writes came to no checkpoint after the one at {checkpoint}"
        ));
    }
    if left.before_checkpoint() != 0 {
        return Err(format!(
            "this release's checkpoint at {:?} left {} commits before it",
            left.checkpoint(),
            left.before_checkpoint()
        ));
    }
    if left.but_waits() != own.but_waits() {
        return Err(String::from(
            "this release's writes made other rows on what the gate left than on its own log",
        ));
    }
    let after = read(&mut on_left.0, &mut on_left.1)?;
    if after != read(&mut on_own.0, &mut on_own.1)? {
        return Err(String::from(
            "after its writes, this release reads note n1 otherwise on the two",
        ));
    }
    let last = Value::Text(body_of(WRITES - 1).into());
    if after.get(&name("body")?) != Some(&last) {
        return Err(format!(
            "after its writes, note n1 reads {after:?}, not its last write's body"
        ));
    }
    println!(
        "the release before read the {waiting} commits before the checkpoint at {checkpoint} and its {waits} waits as \
         its own log, its checkpoint at {:?} took them out, and {} waits stay, which it never reads",
        on_left.1.checkpoint(),
        on_left.1.waits()
    );
    Ok(())
}
