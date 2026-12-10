//! `checks/49-skipped-checkpoint-reported` (S-LOG-10, S-CLUSTER-07): a record actor's commit that is due a checkpoint and
//! can't store one, from the kernel machine's own answers over its own store.
//!
//! The machine is the one a production node hosts for an app's actor: a `PlatformMachine`, which serves the app's bundle
//! through its `ServedMachine` and that through a `MoveMachine`, started as `Hosted::activate` starts it (`runs_in`,
//! `serves`, `answers_through` Cedar's authorizer, `start`, `recovered`). What it missed is taken from the `PlatformMachine`, beside a bare `MoveMachine` on the
//! same damaged moves, so a link between them that drops the miss is told apart from an append that never made one. A
//! `ServedMachine` is made only inside the kernel, so which of its two links dropped it is not told apart. `Hosted`
//! itself, which frames what it takes as a note, is out of reach here: only the runtime's
//! `activate` makes one, under a `Ctx` of the runtime's engine and slot, and the simulator that drives it has no way to
//! misfile a commit row, so its `told` is held by its type alone.
//!
//! The damage is a dedup entry whose commit row is not at its position's key: the row of the commit at 1 is filed just
//! after it, inside the log, so a fold still reads it and its dedup entry, and the lookup of its chain head finds no row.
//! The same moves run on that log and on an undamaged one.
//!
//! - At a release that writes checkpoints (`WRITES_CHECKPOINTS`), the first commit the undamaged log takes its log out
//!   at is due a checkpoint. On the damaged log that commit is still applied and written, nothing before it is taken out,
//!   it stores no checkpoint, and the machine gives its node `CheckpointSkipped` at that position with the dedup entry at
//!   1, and nothing before it.
//! - At a release that writes none, no commit stores one or takes anything out, on either log, and nothing is missed.
//!
//! The script builds this file as a program. Exit 1 is a broken promise.

use std::collections::BTreeMap;
use std::process::ExitCode;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::limits::POLICY_WORK;
use temper_ir::schema::InputSchema;
use temper_ir::values::{Name, OpaqueId, Type};
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::actor_name;
use temper_kernel::commit::{MoveMachine, MoveReply, MoveRequest, Serving, WRITES_CHECKPOINTS};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::platform::PlatformMachine;
use temper_kernel::policy::Authority;
use temper_kernel::read_models::{CHECKPOINT_PREFIX, checkpoint_key};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::served::{HeldBundle, NodeBundles};
use temper_kernel::status::Missed;
use temper_kernel::{ActorMachine, MachineError, Row, Txn};
use temper_policy::{CedarAuthorizers, machine_for};

/// The commit whose row is filed under another key, after the log's first checkpoint, which keeps the heads before it.
const MISFILED: u64 = 1;
/// The commit after which it is misfiled: one later, so the commit after it reads its head from its own row.
const DAMAGED_AFTER: u64 = 2;
/// How many moves each log takes, which is past the first checkpoint after its first.
const MOVES: u64 = 60;
/// The tenant and the app the item's actor is under.
const TENANT: &str = "00000000000000000000000000000001";
const APP: &str = "00000000000000000000000000000002";

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this check is a name")
}

fn status(variant: &str) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name("status"),
        value: Expr::Variant {
            name: name(variant),
            payload: None,
        },
    }
}

fn action(called: &str, sources: Sources, effect: Effect) -> Action {
    Action {
        name: name(called),
        record: name("Item"),
        sources,
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects: vec![effect],
        follow_ons: vec![],
        published: false,
        sentence: None,
    }
}

fn app() -> App {
    let sum = Type::Sum(["A", "B"].iter().map(|one| (name(one), None)).collect());
    let from = |one: &str| Sources::Statuses(vec![name(one)]);
    App {
        records: vec![Record {
            name: name("Item"),
            fields: vec![Field {
                name: name("status"),
                ty: sum,
                index: false,
                server_derived: false,
                personal_to: None,
                initial: None,
                elements_owned_by: None,
                third_party: None,
                short_lived: None,
                sentence: None,
            }],
            status: name("status"),
            status_sentences: BTreeMap::new().into(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![Statement {
                decision: Decision::Permit,
                who: Who::Caller(CallerKind::Person),
                what: What::Moves {
                    record: RecordRef(name("Item")),
                    actions: ["Open", "Flip", "Back"]
                        .iter()
                        .map(|one| ActionRef(name(one)))
                        .collect(),
                },
                condition: None,
            }],
        },
        actions: vec![
            action("Open", Sources::Absent, status("A")),
            action("Flip", from("A"), status("B")),
            action("Back", from("B"), status("A")),
        ],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

#[derive(Default)]
struct Store {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
}

impl Store {
    fn under(&self, prefix: &[u8]) -> usize {
        self.rows.keys().filter(|key| key.starts_with(prefix)).count()
    }
}

impl Txn for Store {
    fn now(&self) -> u64 {
        1_000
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
        let from = if start > prefix { start } else { prefix };
        let under = self
            .rows
            .range(from.to_vec()..)
            .take_while(|(key, _)| key.starts_with(prefix));
        Ok(under
            .take(most)
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect())
    }
    fn send(&mut self, _: &str, _: u64, _: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(&mut self, _: &str, _: u64, _: &[u8], _: u32) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

/// The move at this position of either log: the item opened, then flipped and back, each under its own key.
fn a_move(at: u64) -> Result<Vec<u8>, MachineError> {
    let called = match at {
        0 => "Open",
        _ if at % 2 == 1 => "Flip",
        _ => "Back",
    };
    let someone = OpaqueId::new("someone".to_owned());
    MoveRequest {
        set: name("Item"),
        action: name(called),
        record: OpaqueId::new("one".to_owned()),
        input: vec![],
        principal: Principal::verified(CallerKind::Person, someone.clone(), Some(someone)),
        key: format!("key-{at}"),
        trace_context: vec![],
        platform_positions: vec![],
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    }
    .to_bytes()
}

/// One log under one machine, and what each of its moves did.
struct Log<M> {
    machine: M,
    store: Store,
}

/// What one move did to its log.
struct Moved {
    reply: Result<MoveReply, MachineError>,
    /// The log's commit rows and checkpoint rows before and after it.
    commits: (usize, usize),
    checkpoints: (usize, usize),
    stored_its_checkpoint: bool,
    missed: Vec<Missed>,
}

impl Log<MoveMachine> {
    /// The move machine alone, which the hosted one serves the app's bundle through.
    fn bare() -> Self {
        Self {
            machine: machine_for(app(), Authority::of(vec![]), POLICY_WORK.value()),
            store: Store::default(),
        }
    }
}

impl Log<PlatformMachine> {
    /// The item's actor, started as a node starts it when it holds the app's bundle.
    fn hosted() -> Result<Self, String> {
        let actor = actor_name(&name("Item"), "one");
        let running = mint_running(&format!("t{TENANT}-a{APP}-{actor}")).map_err(|why| format!("{why:?}"))?;
        let RunningScope::Actor(scope) = &running else {
            return Err(format!("{actor} names no app's actor"));
        };
        let serving = Serving {
            bundle: "bundle-of-items".to_owned(),
            control_position: 1,
        };
        let mut given = NodeBundles::default();
        given.hold(&scope.app(), HeldBundle::of(app(), serving));
        let (mut machine, mut store) = (PlatformMachine::default(), Store::default());
        machine.runs_in(Ok(running.clone())).map_err(|why| why.0)?;
        machine.serves(&given, scope);
        // The authorizer a node answers its actors' calls through is Cedar's, compiled once per bundle (`CachedAuthorizers`).
        machine.answers_through(&CedarAuthorizers, &running);
        machine.start(&mut store).map_err(|why| why.0)?;
        machine
            .recovered(Some(&running), &mut store)
            .map_err(|why| why.word().to_owned())?;
        Ok(Self { machine, store })
    }
}

impl<M: ActorMachine> Log<M> {
    fn take(&mut self, at: u64) -> Result<Moved, String> {
        let fails = |why: MachineError| format!("{why:?}");
        let before = (self.store.under(LOG_PREFIX), self.store.under(CHECKPOINT_PREFIX));
        let reply = self
            .machine
            .handle(&a_move(at).map_err(fails)?, &mut self.store)
            .map_err(fails)?;
        Ok(Moved {
            reply: MoveReply::from_bytes(&reply),
            commits: (before.0, self.store.under(LOG_PREFIX)),
            checkpoints: (before.1, self.store.under(CHECKPOINT_PREFIX)),
            stored_its_checkpoint: self.store.rows.contains_key(&checkpoint_key(at)),
            missed: self.machine.take_missed(),
        })
    }

    /// Files the row of the commit at this position just after its key, still inside the log and before the next.
    fn misfile(&mut self, at: u64) -> Result<(), String> {
        let row = self
            .store
            .rows
            .remove(&log_key(at))
            .ok_or_else(|| format!("no commit row at {at} to misfile"))?;
        let mut elsewhere = log_key(at);
        elsewhere.push(0);
        self.store.rows.insert(elsewhere, row);
        Ok(())
    }
}

type Says = Result<(), String>;

fn applied_at(moved: &Moved, at: u64) -> bool {
    matches!(moved.reply, Ok(MoveReply::Applied { position }) if position == at)
}

fn run(broken: &mut Vec<String>) -> Says {
    let (mut clean, mut damaged, mut bare) = (Log::hosted()?, Log::hosted()?, Log::bare());
    let mut due = None;
    for at in 0..MOVES {
        let kept = clean.take(at)?;
        let moved = damaged.take(at)?;
        let alone = bare.take(at)?;
        for (log, moved) in [("hosted", &moved), ("bare", &alone)] {
            if at <= DAMAGED_AFTER && !applied_at(moved, at) {
                return Err(format!(
                    "the move at {at} on the {log} log came to {:?}, not applied",
                    moved.reply
                ));
            }
        }
        if at == DAMAGED_AFTER {
            damaged.misfile(MISFILED)?;
            bare.misfile(MISFILED)?;
        }
        if at <= DAMAGED_AFTER {
            continue;
        }
        if !applied_at(&moved, at) {
            broken.push(format!(
                "the move at {at} on the damaged log came to {:?}, not applied there",
                moved.reply
            ));
            return Ok(());
        }
        let took_out = kept.commits.1 < kept.commits.0;
        if !WRITES_CHECKPOINTS {
            if took_out || kept.checkpoints.1 != kept.checkpoints.0 || !moved.missed.is_empty() {
                broken.push(format!(
                    "at a release that writes no checkpoint, the move at {at} took out {:?} commits, stored {:?} \
                     checkpoints and missed {:?}",
                    kept.commits, kept.checkpoints, moved.missed
                ));
            }
            continue;
        }
        if !took_out {
            if !moved.missed.is_empty() {
                broken.push(format!(
                    "the move at {at}, due no checkpoint, missed {:?}",
                    moved.missed
                ));
            }
            continue;
        }
        due = Some(at);
        if moved.commits.1 != moved.commits.0 + 1 || moved.checkpoints.1 != moved.checkpoints.0 {
            broken.push(format!(
                "the move at {at} on the damaged log took its log from {:?} commits and {:?} checkpoints, as if it \
                 stored a checkpoint it has no head for",
                moved.commits, moved.checkpoints
            ));
        }
        if moved.stored_its_checkpoint {
            broken.push(format!(
                "the move at {at} on the damaged log stored a checkpoint with no head for {MISFILED}"
            ));
        }
        let skipped = Missed::CheckpointSkipped {
            position: at,
            head_at: MISFILED,
        };
        if moved.missed != [skipped] && alone.missed == [skipped] {
            broken.push(format!(
                "the move at {at} was due a checkpoint and its move machine told {skipped:?}, but the platform machine \
                 a node hosts it in told {:?}: a machine between them dropped it",
                moved.missed
            ));
        } else if moved.missed != [skipped] {
            broken.push(format!(
                "the move at {at} was due a checkpoint and stored none, and its machine told {:?}, not {skipped:?}",
                moved.missed
            ));
        }
        break;
    }
    if WRITES_CHECKPOINTS && due.is_none() {
        broken.push(format!(
            "no commit in {MOVES} moves came due a checkpoint, so nothing here was missed or told"
        ));
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    match run(&mut broken) {
        Err(why) => {
            println!("skipped-checkpoint: could not run: {why}");
            ExitCode::from(2)
        }
        Ok(()) if broken.is_empty() && WRITES_CHECKPOINTS => {
            println!(
                "skipped-checkpoint: the commit due a checkpoint with no head for {MISFILED} committed, kept the log and \
                 was told as skipped (release 2, which writes checkpoints)"
            );
            ExitCode::SUCCESS
        }
        Ok(()) if broken.is_empty() => {
            println!(
                "skipped-checkpoint: release 1 writes no checkpoint, so {MOVES} moves on the damaged log each committed, \
                 kept every commit and missed nothing; release 2's skipped checkpoint is held where WRITES_CHECKPOINTS \
                 is true (the stand-in, plant S-CLUSTER-07)"
            );
            ExitCode::SUCCESS
        }
        Ok(()) => {
            for one in broken {
                println!("skipped-checkpoint: {one}");
            }
            ExitCode::from(1)
        }
    }
}
