//! A write past an actor's size cap is an ordinary rollback (S-LOG-10's cap on one actor's database, task
//! t-v2-h6-delete-cap-scheduler). Storage counts an actor's pages after each write and rolls back a transaction that
//! grows past `ACTOR_DATABASE`, so the store keeps its last commit. What follows is what follows any rollback: the run
//! ends rolled back, its activation is built again once, and the next message or due timer runs in its ordinary turn.
//! Nothing waits, refuses, unloads or restores because a run met the cap.
//!
//! One node, under the small-cap profile (`Caps::Small`: a 4 MiB database, a 64 KiB ask), under the seed's own faults
//! throughout. The app is served from a bundle the node holds, as a deployed app is, so the kernel runs under the same
//! profile as storage (`served::serves` applies it only to a held app). The actor is grown by moves alone to near its
//! cap, to a known state: two piles of sixteen 60 KB copies each, and sheets of 60 KB, which leave less room than a new
//! pile or a bell's rung copies need and more than a sheet's small write needs. Then, round after round:
//!
//! - a write past the cap: a new pile, which can't fit however the log stands;
//! - once its caller is told, at once a read and a small write of a sheet, sent together, as a caller would ask next;
//! - writes of a sheet that fit, which make the log's history long, each its own commit.
//!
//! The rounds go on until each judgment below has had enough that no fault touched. Then bells are armed, each a small
//! record whose timer, once due, copies its note into sixty-four fields, so each fire fails at the cap, while a caller
//! reads every few seconds beside them.
//!
//! Each judgment counts only what no fault touched: from its beginning to its end no fault the seed drew did harm, the
//! node did not boot again, its disk was neither full nor failing, and the actor's holding stayed the same. A fault may
//! fail or delay anything, and none of that says anything of the cap. A run whose workload never reached a case says
//! "nothing tested", with what it reached.
//!
//! - (a) A write past the cap commits nothing: its caller is told by type that nothing of it committed (a failure, a
//!   refusal, or the handler's failure or no run at all, which a write under its key reads as unknown, S-COMMIT-02) and
//!   never a commit, the log stands at the same commit after its rollback as before, and the bucket never holds the
//!   database past its cap.
//! - (b) A run that fails at the cap is built again exactly once, with no unload, storage failure or restore between
//!   its rollback and the end of that build.
//! - (c) The read and the small write sent at once after a write was refused at the cap both succeed, on their first
//!   send, with no wait: each one's handler starts by the time the actor is built again and the ask ahead of it in line
//!   has ended (the read goes first, the write after it). The at-cap scheduler this replaces refused every message for
//!   two seconds and more after such a failure, and that is this scenario's red.
//! - (d) The bytes a rebuild's start reads through its transaction (`NodeView::read_by_start`) are within what the
//!   kernel's start reads (`MoveMachine::recovered`, S-CLUSTER-06): `tail-from` and the log from there, then the record
//!   the end of the log wrote last, back to its last write or else from the checkpoint, measured from the rows its
//!   database holds as that rebuild ends. Each is a size of rows the database holds, none a size of its history. And
//!   so at a short history and a long one: a rebuild comes after at least four times the commits of the first, within
//!   its own bound, and its log holds no commit from before the first, which S-LOG-10's checkpoint took out.
//! - (e) A fire that fails at the cap is retried on the runtime's ordinary backoff: its timer's next fire, in the same
//!   holding, comes no sooner than the backoff's first wait (unless it is the fire after the last retry, which gives
//!   up) and no later than its longest wait and the turns of what was due beside it. The timers audit runs inside the
//!   simulator on every transition and its break ends the run as a failure; this scenario gives it failed fires at the
//!   cap, retries and messages beside them to judge.
//!
//! It claims S-LOG-10 alone. S-COMMIT-02 (what a keyed write's caller is told) and S-WORK-03 (a failed fire's retry)
//! are judged on the way and are candidates, not claimed here. S-LOG-10's own route in the spec is `proven`; this is
//! its route in the simulator.
//!
//! check = "cap_rolls_back"
//! covers = ["S-LOG-10"]
//! route = "dst"

use std::collections::BTreeMap;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::limits::{ACTOR_DATABASE, Caps, TIMER_DELIVERY_RETRIES};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Text, Type, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::actor_name_of;
use temper_kernel::commit::MoveRequest;
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::outcome::{ReadOutcome, ReadRequest, WriteOutcome};
use temper_kernel::platform::PlatformMachine;
use temper_kernel::read_models::{CHECKPOINT_PREFIX, TAIL_FROM};
use temper_sim::admission_seeds::held;
use temper_sim::{Event, Failure, Options, Scenario, SendError, Sim, World};
use temperd_dst::replay::parse_file_key;

use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "cap_rolls_back",
    run: cap_rolls_back,
}];

/// The app is served from a bundle its node holds, as a node serves a deployed app, so the kernel runs under the node's
/// profile of limits (`served::serves`) as storage does.
type M = PlatformMachine;

/// Fields of a pile, each set from one input, so one move commits that many times its bytes.
const COPIES: usize = 16;
/// Bytes of one large input: under what one ask may carry in the small-cap profile (64 KiB).
const BIG: usize = 60_000;
/// Piles, then sheets of `BIG` bytes, that bring the actor to about 3.4 MB of its 4 MiB: its checkpoint and the log
/// after it then leave less room than a new pile or a bell's rung copies need, and far more than a sheet's small write
/// needs. The piles go first, while the checkpoint is small: a commit stays in the log until the next checkpoint, so a
/// large one on a large checkpoint would meet the cap itself.
const PILES: usize = 2;
const SHEETS: usize = 24;
/// Bells armed after the rounds, each with a note of `BELL_NOTE` bytes that its fire copies into `BELL_COPIES` fields,
/// so a bell is small until it rings and its fire's commit is past the room any state of the log leaves.
const BELLS: usize = 6;
const BELL_NOTE: usize = 16_000;
const BELL_COPIES: usize = 64;
/// Bytes of a write that makes the log's history long, and of the small write a caller sends after a refusal.
const HISTORY: usize = 16_000;
const SMALL: usize = 100;
/// How long after it is armed a bell is due.
const DUE_IN_MS: i128 = 60_000;
/// Rounds of history and a write past the cap, and the history writes in each.
const ROUNDS: usize = 12;
/// Writes past the cap, and asks after them, whose end no fault touched that the rounds go on for, up to four times
/// `ROUNDS`.
const JUDGED: usize = 8;
const HISTORY_EACH: usize = 12;
/// How much longer than the first rebuild's history the last one's must be, in commits, to stand for a long history.
const LONGER: u64 = 4;
/// How long the bells are watched once the last is due, past the backoff's eight retries (about six minutes), and how
/// often a caller reads meanwhile.
const BELLS_MS: u64 = 600_000;
/// Times the bells are armed again while faults have left no failed fire's next one to judge.
const WAVES: usize = 3;
const READ_EVERY_MS: u64 = 5_000;
/// The runtime's ordinary retry of a failed fire, as its timers keep it (`temperd_timers`'s `BACKOFF_BASE_MS` and
/// `BACKOFF_CAP_MS`, private to it): 2 s, doubling, to 2 min.
const FIRST_RETRY_MS: u64 = 2_000;
const LONGEST_RETRY_MS: u64 = 120_000;
/// How long one ask may take before its caller gives up on it, and how long one is sent again for until it applies.
const PATIENCE_MS: u64 = 120_000;
/// Longer than a seed's faults keep a node from committing anything at a stretch, so a fill or arming that never
/// commits says the actor or the workload is wrong, not that the faults were long.
const SETTLES_WITHIN_MS: u64 = 900_000;
const PAGE: u64 = 4_096;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this scenario's app is a name")
}

fn field(called: &str, ty: Type) -> Field {
    Field {
        name: name(called),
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

fn copies() -> Vec<String> {
    (0..COPIES).map(|at| format!("n{at}")).collect()
}

fn bell_copies() -> Vec<String> {
    (0..BELL_COPIES).map(|at| format!("c{at}")).collect()
}

fn record(set: &str, notes: &[String], parent: Option<&str>) -> Record {
    let statuses = ["Kept", "Rung"];
    let mut fields = vec![field(
        "status",
        Type::Sum(statuses.iter().map(|one| (name(one), None)).collect()),
    )];
    fields.extend(notes.iter().map(|note| field(note, Type::Text)));
    Record {
        name: name(set),
        fields,
        status: name("status"),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: parent.map(name),
    }
}

fn set_to(called: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(called),
        value,
    }
}

fn status(variant: &str) -> Effect {
    set_to(
        "status",
        Expr::Variant {
            name: name(variant),
            payload: None,
        },
    )
}

fn write(called: &str, set: &str, notes: &[String], follow_ons: Vec<FollowOn>) -> Action {
    let mut effects = vec![status("Kept")];
    effects.extend(notes.iter().map(|note| set_to(note, Expr::Input(name("note")))));
    Action {
        name: name(called),
        record: name(set),
        sources: Sources::Opening(vec![name("Kept"), name("Rung")]),
        input: InputSchema {
            keys: vec![InputKey {
                name: name("note"),
                ty: Type::Text,
                source: InputSource::Caller,
            }],
        },
        guard: vec![],
        effects,
        follow_ons,
        published: false,
        sentence: None,
    }
}

fn the_app() -> App {
    let note = vec!["note".to_owned()];
    let mut rung = vec![status("Rung")];
    let the_note = || Expr::Field {
        of: Box::new(Expr::This),
        record: name("Bell"),
        field: name("note"),
    };
    rung.extend(bell_copies().iter().map(|copy| set_to(copy, the_note())));
    let ring = Action {
        name: name("Ring"),
        record: name("Bell"),
        sources: Sources::Statuses(vec![name("Kept")]),
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects: rung,
        follow_ons: vec![],
        published: false,
        sentence: None,
    };
    let arm = FollowOn::ArmTimer {
        timer: name("toll"),
        input: Default::default(),
    };
    let moves = |set: &str, action: &str| Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::AgentForPerson),
        what: What::Moves {
            record: RecordRef(name(set)),
            actions: vec![ActionRef(name(action))],
        },
        condition: None,
    };
    App {
        records: vec![
            record("Shelf", &[], None),
            record("Pile", &copies(), Some("Shelf")),
            record("Sheet", &note, Some("Shelf")),
            record("Bell", &[note.clone(), bell_copies()].concat(), Some("Shelf")),
        ],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![
                moves("Pile", "Stack"),
                moves("Sheet", "Write"),
                moves("Bell", "Arm"),
                moves("Bell", "Ring"),
                Statement {
                    decision: Decision::Permit,
                    who: Who::Caller(CallerKind::AgentForPerson),
                    what: What::Reads {
                        record: RecordRef(name("Sheet")),
                        fields: ReadFields::All,
                    },
                    condition: None,
                },
            ],
        },
        actions: vec![
            write("Stack", "Pile", &copies(), vec![]),
            write("Write", "Sheet", &note, vec![]),
            write("Arm", "Bell", &note, vec![arm]),
            ring,
        ],
        rules: vec![],
        timers: vec![Timer {
            name: name("toll"),
            record: name("Bell"),
            when: TimerWhen::Wait {
                after: Expr::Literal(Value::Milliseconds(Int::from_i128(DUE_IN_MS))),
            },
            fires: name("Ring"),
        }],
        imports: vec![],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

fn the_agent() -> Principal {
    Principal::verified(
        CallerKind::AgentForPerson,
        OpaqueId::new("agent-1".to_owned()),
        Some(OpaqueId::new("person-1".to_owned())),
    )
}

fn on_the_shelf(own: &str) -> OpaqueId {
    OpaqueId::of_child(&OpaqueId::new("shelf".to_owned()), own)
}

fn a_move((set, action, own): (&str, &str, &str), key: &str, bytes: usize) -> Vec<u8> {
    MoveRequest {
        set: name(set),
        action: name(action),
        record: on_the_shelf(own),
        input: vec![("note".to_owned(), Value::Text(Text::new(&"n".repeat(bytes))))],
        principal: the_agent(),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    }
    .to_bytes()
    .expect("a move encodes")
}

fn a_read() -> Vec<u8> {
    ReadRequest {
        record: name("Sheet"),
        id: on_the_shelf("s"),
        principal: the_agent(),
        under: 0,
    }
    .to_bytes()
    .expect("a read encodes")
}

/// The pages of the cap.
fn cap_pages() -> u64 {
    ACTOR_DATABASE.under(Caps::Small).value().0 / PAGE
}

/// How an ask ended, as its caller was told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Told {
    /// A write committed, or a read found its record.
    Done,
    /// Nothing of it committed, and its caller was told so by type: a write refused or failed, a read failed.
    NotDone,
    /// Its handler failed, and the runtime told its caller the actor is as it was (`SendError::Handler`). A write under
    /// its key reads this as unknown, as an earlier try under that key may have committed (S-COMMIT-02).
    HandlerFailed,
    /// No handler ran, and the runtime told its caller so (`SendError::NeverRan`). A write under its key reads this as
    /// unknown too.
    NeverRan,
    /// The caller found no connection: the node it asked was gone, or went with the ask out
    /// (`Event::found_no_connection`). That is the network's or the node's doing, and says nothing of the cap.
    NoConnection,
    /// The kernel couldn't tell.
    Unknown,
    /// Anything else, as a read found absent.
    Other,
}

/// One ask's end, when it came and how much trouble the run had seen by then.
#[derive(Clone, Copy, Debug)]
struct Ended {
    told: Told,
    at: u64,
    trouble: u64,
}

/// What runs on the capped actor now.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Running {
    Message,
    Fire(String),
}

/// From a run's rollback at the cap to the end of the build after it.
#[derive(Clone, Debug)]
struct Rebuild {
    rolled_at: u64,
    /// What the run was: a message's, or a fire of this timer.
    fire: Option<String>,
    /// The trouble as that run began, and the holding at its rollback.
    trouble: u64,
    holding: (u64, u64),
    /// How many builds ended in it, and what left the actor in it: an unload, a storage failure or a restore.
    builds: usize,
    left: Vec<&'static str>,
    ended: Option<Read>,
}

/// What a rebuild read and what bounded it, as its build ended.
#[derive(Clone, Debug, Default)]
struct Read {
    at: u64,
    commits: u64,
    holding: (u64, u64),
    start: u64,
    /// Whether its database's rows could be read: not while a handler has it open.
    seen: bool,
    checkpoint: u64,
    tail_from: u64,
    log: u64,
    /// The log's rows from where `tail-from` says a read of its end starts.
    tail: u64,
    /// The first position its log still holds.
    log_from: Option<Vec<u8>>,
    trouble_after: Option<u64>,
}

impl Read {
    /// What its start may read, by the kernel's own start (`MoveMachine::recovered`, S-CLUSTER-06): `tail-from` and the
    /// log from there, then the record the end of the log wrote last, read back to that record's last write (the whole
    /// log at most) or else from the checkpoint and the log after it. Each is a size of rows its database holds now.
    fn bound(&self) -> u64 {
        (self.tail_from + self.tail) + self.log + (self.checkpoint + self.log)
    }
}

/// A fire of a bell's timer.
#[derive(Clone, Debug)]
struct Fire {
    at: u64,
    holding: (u64, u64),
    trouble: u64,
    /// How far the node's clock was skewed then: a change may move a fire sooner.
    skew: i64,
    /// Rough steps by then: a fire whose retry could not be written comes again sooner.
    rough: u64,
    failed: Option<bool>,
}

#[derive(Default)]
struct Watch {
    full: String,
    read: Vec<u8>,
    ended: BTreeMap<u64, Ended>,
    running: Option<Running>,
    /// The trouble when what runs now began.
    run_trouble: u64,
    /// What the run has seen that a fault may have done: harm a fault did, a boot, a disk full or failing. Each
    /// judgment counts only what began and ended with this the same.
    trouble: u64,
    holding: (u64, u64),
    /// Commits the actor's database stood at when last asked.
    stands_at: Option<u64>,
    /// (a) Rollbacks that found the database at more commits than before them.
    rollback_wrote: usize,
    rollbacks: usize,
    /// (b), (d) Each rebuild, the latest last.
    rebuilds: Vec<Rebuild>,
    open: Option<usize>,
    /// Rebuilds whose end came in this step, which the driver stamps with what it can see after it.
    stamp: Vec<usize>,
    /// (d) Rebuilds whose database could not be read as their build ended, which the driver reads once it can, while
    /// the database stands at the same commit.
    pending: Vec<usize>,
    /// (c) Asks whose handler's start the driver waits to hear of: each one's body, and when it started (its `at`).
    awaited: Vec<(Vec<u8>, Option<Ended>)>,
    started_now: Vec<usize>,
    /// Calls that ended since the driver last looked, which it stamps with the trouble it sees after that step.
    ended_now: Vec<u64>,
    /// (e) Each bell timer's fires, in order.
    fires: BTreeMap<String, Vec<Fire>>,
    /// How far the node's clock is skewed now.
    skew: i64,
    /// Steps the node was down, shutting down or stalled, or its disk full or failing.
    rough: u64,
}

impl Watch {
    fn new() -> Self {
        Self {
            full: actor_name_of(&the_app(), &name("Sheet"), &on_the_shelf("s")),
            read: a_read(),
            ..Self::default()
        }
    }

    fn holding_of(&self, world: &World<'_>) -> (u64, u64) {
        let boots = world.nodes().first().map_or(0, |node| node.boots());
        (boots, world.owner_epoch(&self.full).unwrap_or(0))
    }

    /// Whether the actor's database stands at more commits than when it was last asked.
    fn wrote(&mut self, world: &World<'_>) -> bool {
        let now = world.nodes().first().and_then(|node| node.commit_now(&self.full));
        let wrote = self.stands_at.zip(now).is_some_and(|(before, now)| now > before);
        self.stands_at = now;
        wrote
    }

    /// What the rows its database holds now come to, and what its latest start read.
    fn read_now(&self, world: &World<'_>) -> Read {
        let nodes = world.nodes();
        let Some(node) = nodes.first() else {
            return Read::default();
        };
        let rows = |prefix: &[u8]| node.rows(&self.full, prefix).ok().flatten();
        let bytes = |rows: &Option<Vec<(Vec<u8>, Vec<u8>)>>| {
            rows.iter()
                .flatten()
                .map(|(key, value)| (key.len() + value.len()) as u64)
                .sum()
        };
        let (checkpoint, tail_from, log) = (rows(CHECKPOINT_PREFIX), rows(TAIL_FROM), rows(LOG_PREFIX));
        let row = tail_from.iter().flatten().next().map(|(_, row)| row.as_slice());
        let from = log_key(row.and_then(|row| row.try_into().ok()).map_or(0, u64::from_be_bytes));
        let tail: Option<Vec<(Vec<u8>, Vec<u8>)>> = log
            .as_ref()
            .map(|log| log.iter().filter(|(key, _)| *key >= from).cloned().collect());
        Read {
            seen: checkpoint.is_some() && tail_from.is_some() && log.is_some(),
            at: world.elapsed_ms(),
            commits: node.commit_now(&self.full).unwrap_or(0),
            holding: self.holding_of(world),
            start: node.read_by_start(&self.full).map_or(0, |read| read.bytes),
            checkpoint: bytes(&checkpoint),
            tail_from: bytes(&tail_from),
            log: bytes(&log),
            tail: bytes(&tail),
            log_from: log.iter().flatten().next().map(|(key, _)| key.clone()),
            trouble_after: None,
        }
    }

    fn ask_ended(&mut self, call: u64, told: Told, world: &World<'_>) {
        let ended = Ended {
            told,
            at: world.elapsed_ms(),
            trouble: self.trouble,
        };
        self.ended.insert(call, ended);
        self.ended_now.push(call);
    }
}

impl Scenario for Watch {
    fn caps(&self) -> Caps {
        Caps::Small
    }

    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        let holding = self.holding_of(world);
        if holding != self.holding {
            self.holding = holding;
            self.stands_at = None;
        }
        match event {
            Event::Answered { call, actor, body, .. } | Event::NotAnswered { call, actor, body, .. }
                if *actor == self.full =>
            {
                let told = if event.found_no_connection() {
                    Told::NoConnection
                } else if *body == self.read {
                    match event.read_outcome() {
                        Some(ReadOutcome::Found { .. }) => Told::Done,
                        _ if matches!(
                            event,
                            Event::NotAnswered {
                                told: SendError::NeverRan(_),
                                ..
                            }
                        ) =>
                        {
                            Told::NeverRan
                        }
                        Some(ReadOutcome::Failed { .. }) => Told::NotDone,
                        _ => Told::Other,
                    }
                } else {
                    match event.write_outcome() {
                        Some(WriteOutcome::Committed { .. }) => Told::Done,
                        Some(WriteOutcome::Refused { .. } | WriteOutcome::Failed { .. }) => Told::NotDone,
                        Some(WriteOutcome::Unknown { .. }) => match event {
                            Event::NotAnswered {
                                told: SendError::Handler(_),
                                may_have_run: false,
                                ..
                            } => Told::HandlerFailed,
                            Event::NotAnswered {
                                told: SendError::NeverRan(_),
                                ..
                            } => Told::NeverRan,
                            _ => Told::Unknown,
                        },
                        None => Told::Other,
                    }
                };
                self.ask_ended(*call, told, world);
            }
            Event::Started { actor, body, .. } if *actor == self.full => {
                self.running = Some(Running::Message);
                self.run_trouble = self.trouble;
                self.open = None;
                let at = world.elapsed_ms();
                if let Some(index) = self
                    .awaited
                    .iter()
                    .position(|(one, start)| one == body && start.is_none())
                {
                    let start = Ended {
                        told: Told::Done,
                        at,
                        trouble: self.trouble,
                    };
                    self.awaited[index].1 = Some(start);
                    self.started_now.push(index);
                }
            }
            Event::TimerStarted { actor, timer, .. } if *actor == self.full => {
                self.running = Some(Running::Fire(timer.clone()));
                self.run_trouble = self.trouble;
                self.open = None;
                let fire = Fire {
                    at: world.elapsed_ms(),
                    holding,
                    trouble: self.trouble,
                    skew: self.skew,
                    rough: self.rough,
                    failed: None,
                };
                self.fires.entry(timer.clone()).or_default().push(fire);
            }
            Event::RolledBack { actor, .. } if *actor == self.full => {
                self.rollback_wrote += usize::from(self.wrote(world));
                let Some(running) = self.running.take() else {
                    return Ok(());
                };
                self.rollbacks += 1;
                let fire = match running {
                    Running::Fire(timer) => {
                        if let Some(last) = self.fires.get_mut(&timer).and_then(|fires| fires.last_mut()) {
                            last.failed = Some(true);
                        }
                        Some(timer)
                    }
                    Running::Message => None,
                };
                self.rebuilds.push(Rebuild {
                    rolled_at: world.elapsed_ms(),
                    fire,
                    trouble: self.run_trouble,
                    holding,
                    builds: 0,
                    left: vec![],
                    ended: None,
                });
                self.open = Some(self.rebuilds.len() - 1);
            }
            Event::Committed { actor, call, .. } if *actor == self.full => {
                self.wrote(world);
                // A message's commit can be heard after the next run began, so only one no client's send started, a
                // timer's or a library's, ends what runs.
                if call.is_none()
                    && let Some(Running::Fire(timer)) = self.running.take()
                    && let Some(last) = self.fires.get_mut(&timer).and_then(|fires| fires.last_mut())
                {
                    last.failed = Some(false);
                }
            }
            Event::StartEnded { actor, .. } if *actor == self.full => {
                if let Some(at) = self.open {
                    let read = self.read_now(world);
                    let rebuild = &mut self.rebuilds[at];
                    rebuild.builds += 1;
                    if rebuild.ended.is_none() {
                        if !read.seen {
                            self.pending.push(at);
                        }
                        rebuild.ended = Some(read);
                        self.stamp.push(at);
                    }
                }
            }
            Event::Unloaded { actor, .. } if *actor == self.full => self.left("an unload"),
            Event::StoreFailed { actor, .. } if *actor == self.full => self.left("a storage failure"),
            Event::RestoreBegan { actor, .. } | Event::Restored { actor, .. } if *actor == self.full => {
                self.left("a restore");
            }
            _ => {}
        }
        Ok(())
    }
}

impl Watch {
    /// Something left the actor between a rollback and the end of the build after it.
    /// Once that build has ended, the actor may leave as any idle actor does, and its rebuild is closed.
    fn left(&mut self, what: &'static str) {
        let Some(at) = self.open else { return };
        if self.rebuilds[at].ended.is_some() {
            self.open = None;
        } else {
            self.rebuilds[at].left.push(what);
        }
    }
}

/// How many pages the actor's newest file in the bucket says its database has, from that file's header (the size in
/// pages after it, at byte 12, `temperd_storage::ltx`). It copies the bucket, so only the end of a phase asks it.
fn stored_db_pages(sim: &Sim<M>, actor: &str) -> Option<u64> {
    let prefix = Sim::<M>::bucket_prefix(actor);
    let ours = sim
        .stored_objects()
        .into_iter()
        .filter(|(key, _)| key.starts_with(&prefix));
    let files = ours.filter_map(|(key, bytes)| parse_file_key(&key).map(|file| ((file.epoch, file.txid), bytes)));
    let (_, bytes) = files.max_by_key(|(at, _)| *at)?;
    Some(u64::from(u32::from_be_bytes(bytes.get(12..16)?.try_into().ok()?)))
}

/// Harm the faults have done, and whether the node is down, shutting down or stalled, or its disk full or failing, now.
fn troubled(sim: &Sim<M>) -> (u64, bool) {
    let harm = sim.fired().values().sum::<u64>();
    let world = sim.world();
    let nodes = world.nodes();
    let node_down = nodes.first().is_none_or(|node| !node.admitting() || node.stalled());
    let disk = world.reads_failing(1) || world.disk_damaged(1) || sim.disk_full_until(1).is_some();
    (harm, node_down || disk)
}

/// What the driver keeps between steps.
struct Driver {
    harm: u64,
    boots: u64,
}

/// One step, and what the driver then sees: more trouble, and the rows of a database a rebuild left.
fn step(sim: &mut Sim<M>, watch: &mut Watch, driver: &mut Driver) -> Result<(), Failure> {
    sim.run_for(1, watch)?;
    let (harm, disk) = troubled(sim);
    let boots = sim.world().nodes().first().map_or(0, |node| node.boots());
    watch.skew = sim.skew_ms(1);
    watch.rough += u64::from(disk);
    if harm != driver.harm || disk || boots != driver.boots {
        watch.trouble += 1;
        (driver.harm, driver.boots) = (harm, boots);
    }
    for call in std::mem::take(&mut watch.ended_now) {
        if let Some(ended) = watch.ended.get_mut(&call) {
            ended.trouble = watch.trouble;
        }
    }
    for index in std::mem::take(&mut watch.started_now) {
        if let Some((_, Some(start))) = watch.awaited.get_mut(index) {
            start.trouble = watch.trouble;
        }
    }
    for at in std::mem::take(&mut watch.stamp) {
        if let Some(read) = watch.rebuilds[at].ended.as_mut() {
            read.trouble_after = Some(watch.trouble);
        }
    }
    // A database not yet read is read once its handler lets it go, if nothing has committed since.
    if watch.pending.is_empty() {
        return Ok(());
    }
    let now = watch.read_now(&sim.world());
    watch.pending.retain(|at| {
        let Some(read) = watch.rebuilds[*at].ended.as_mut() else {
            return false;
        };
        if now.commits != read.commits {
            return false;
        }
        if !now.seen {
            return true;
        }
        let (at, start, trouble_after) = (read.at, read.start, read.trouble_after);
        *read = Read {
            at,
            start,
            trouble_after,
            ..now.clone()
        };
        false
    });
    Ok(())
}

fn now(sim: &Sim<M>) -> u64 {
    sim.world().elapsed_ms()
}

/// Steps until this call ends or its caller's patience is out.
fn until_ended(sim: &mut Sim<M>, watch: &mut Watch, driver: &mut Driver, call: u64) -> Result<(), Failure> {
    let until = now(sim) + PATIENCE_MS;
    while !watch.ended.contains_key(&call) && now(sim) < until {
        step(sim, watch, driver)?;
    }
    Ok(())
}

/// Sends this again, under its one key, after each end but a commit, until it commits or `SETTLES_WITHIN_MS` has
/// passed. Says whether it committed.
fn until_done(sim: &mut Sim<M>, watch: &mut Watch, driver: &mut Driver, body: &[u8]) -> Result<bool, Failure> {
    let full = watch.full.clone();
    let until = now(sim) + SETTLES_WITHIN_MS;
    while now(sim) < until {
        let call = sim.send(1, &full, body, watch)?;
        until_ended(sim, watch, driver, call)?;
        if watch.ended.get(&call).is_some_and(|ended| ended.told == Told::Done) {
            return Ok(true);
        }
        for _ in 0..20 {
            step(sim, watch, driver)?;
        }
    }
    Ok(false)
}

/// The set-up: a sheet to read, the bells, a pile and the sheets that bring the actor near its cap. Says what never
/// committed, if something did not.
fn fill(sim: &mut Sim<M>, watch: &mut Watch, driver: &mut Driver) -> Result<Option<String>, Failure> {
    let mut moves = vec![
        ("sheet s".to_owned(), a_move(("Sheet", "Write", "s"), "fill-s", SMALL)),
        ("sheet w".to_owned(), a_move(("Sheet", "Write", "w"), "fill-w", SMALL)),
    ];
    for at in 0..PILES {
        let key = format!("stack-{at}");
        moves.push((
            format!("pile {at}"),
            a_move(("Pile", "Stack", &format!("p{at}")), &key, BIG),
        ));
    }
    for at in 0..SHEETS {
        let key = format!("top-{at}");
        moves.push((
            format!("sheet {at}"),
            a_move(("Sheet", "Write", &format!("t{at}")), &key, BIG),
        ));
    }
    for (what, body) in moves {
        if !until_done(sim, watch, driver, &body)? {
            return Ok(Some(what));
        }
    }
    Ok(None)
}

/// One ask of a read and a small write sent together: when it went, the trouble then, and when its handler started and
/// it ended.
#[derive(Clone, Debug)]
struct Asked {
    read: bool,
    sent: u64,
    trouble: u64,
    started: Option<Ended>,
    ended: Option<Ended>,
}

impl Asked {
    /// How it ended, if no fault touched it until then and its node was there to answer.
    fn judged(&self) -> Option<Ended> {
        self.ended
            .filter(|ended| ended.trouble == self.trouble && ended.told != Told::NoConnection)
    }

    /// How long its handler took to start, if no fault touched it until then.
    fn to_start(&self) -> Option<u64> {
        let started = self.started.filter(|started| started.trouble == self.trouble)?;
        Some(started.at - self.sent)
    }
}

/// A read or a small write sent after a refusal at the cap, with when the build after that refusal's rollback ended,
/// and when the ask ahead of it in line ended: the read goes first, at its send, and the write after it.
#[derive(Clone, Debug)]
struct After {
    asked: Asked,
    rebuilt_at: Option<u64>,
    ahead_ended: Option<u64>,
}

#[derive(Default)]
struct Rounds {
    /// (a) Writes past the cap: those whose end no fault touched, and those of them that committed or were unknown.
    over: usize,
    over_judged: usize,
    over_wrong: Vec<String>,
    /// (c) The asks after a refusal.
    after: Vec<After>,
}

impl Rounds {
    /// Whether each judgment has had enough that no fault touched.
    fn enough(&self, watch: &Watch) -> bool {
        let after = self.after.iter().filter(|one| one.asked.judged().is_some()).count();
        let timed = self.after.iter().filter(|one| one.asked.to_start().is_some()).count();
        let spans = match message_rebuilds(watch).as_slice() {
            [first, .., last] => last.commits >= LONGER * first.commits.max(1),
            _ => false,
        };
        self.over_judged >= JUDGED && after >= JUDGED && timed >= JUDGED && spans
    }
}

/// Sends a read and a small write together, as a caller asks, and steps until both end.
fn a_pair(sim: &mut Sim<M>, watch: &mut Watch, driver: &mut Driver, key: &str) -> Result<[Asked; 2], Failure> {
    let (sent, trouble, full) = (now(sim), watch.trouble, watch.full.clone());
    let read = watch.read.clone();
    let small = a_move(("Sheet", "Write", "w"), key, SMALL);
    watch.awaited = vec![(read.clone(), None), (small.clone(), None)];
    let read_call = sim.send(1, &full, &read, watch)?;
    let write_call = sim.send(1, &full, &small, watch)?;
    until_ended(sim, watch, driver, read_call)?;
    until_ended(sim, watch, driver, write_call)?;
    let awaited = std::mem::take(&mut watch.awaited);
    let asked = |read: bool, call: u64, at: usize| Asked {
        read,
        sent,
        trouble,
        started: awaited[at].1,
        ended: watch.ended.get(&call).copied(),
    };
    Ok([asked(true, read_call, 0), asked(false, write_call, 1)])
}

fn rounds(sim: &mut Sim<M>, watch: &mut Watch, driver: &mut Driver) -> Result<Rounds, Failure> {
    let full = watch.full.clone();
    let mut rounds = Rounds::default();
    let mut key = 0_usize;
    for round in 0..ROUNDS * 4 {
        if round >= ROUNDS && rounds.enough(watch) {
            break;
        }
        // A new pile: sixteen copies of 60 KB and its commit, past what any state of the log leaves room for.
        let over = a_move(
            ("Pile", "Stack", &format!("over{round}")),
            &format!("over-{round}"),
            BIG,
        );
        let (trouble, rebuilds) = (watch.trouble, watch.rebuilds.len());
        let call = sim.send(1, &full, &over, watch)?;
        rounds.over += 1;
        until_ended(sim, watch, driver, call)?;
        let Some(ended) = watch.ended.get(&call).copied() else {
            history(sim, watch, driver, &mut key)?;
            continue;
        };
        if ended.told == Told::Done {
            rounds
                .over_wrong
                .push(format!("a write past the cap committed at {} ms", ended.at));
        }
        if ended.trouble != trouble || watch.trouble != trouble || ended.told == Told::NoConnection {
            history(sim, watch, driver, &mut key)?;
            continue;
        }
        rounds.over_judged += 1;
        if !matches!(ended.told, Told::NotDone | Told::HandlerFailed | Told::NeverRan) {
            rounds.over_wrong.push(format!(
                "a write past the cap was told {:?} at {} ms, and not that nothing of it committed",
                ended.told, ended.at
            ));
        }
        // Its caller asks again at once: a read, and a write that fits.
        key += 1;
        let pair = a_pair(sim, watch, driver, &format!("after-{key}"))?;
        let rebuild = watch.rebuilds[rebuilds..].iter().find(|one| one.fire.is_none());
        let rebuilt_at = rebuild.and_then(|one| Some(one.ended.as_ref()?.at));
        let read_ended = pair[0].ended.map(|ended| ended.at);
        rounds.after.extend(pair.map(|asked| After {
            ahead_ended: if asked.read { Some(asked.sent) } else { read_ended },
            asked,
            rebuilt_at,
        }));
        history(sim, watch, driver, &mut key)?;
    }
    Ok(rounds)
}

/// Writes that make the log's history long.
fn history(sim: &mut Sim<M>, watch: &mut Watch, driver: &mut Driver, key: &mut usize) -> Result<(), Failure> {
    for _ in 0..HISTORY_EACH {
        *key += 1;
        let body = a_move(("Sheet", "Write", "s"), &format!("history-{key}"), HISTORY);
        until_done(sim, watch, driver, &body)?;
    }
    Ok(())
}

/// The bells are armed, and a caller reads every few seconds until they have been watched long enough once due. Says
/// which bell never armed, if one did not.
fn bells(sim: &mut Sim<M>, watch: &mut Watch, driver: &mut Driver) -> Result<Option<String>, Failure> {
    let full = watch.full.clone();
    for wave in 0..WAVES {
        if wave > 0 && !judged_gaps(watch).is_empty() {
            break;
        }
        for at in 0..BELLS {
            let body = a_move(
                ("Bell", "Arm", &format!("b{at}")),
                &format!("arm-{wave}-{at}"),
                BELL_NOTE,
            );
            if !until_done(sim, watch, driver, &body)? {
                return Ok(Some(format!("bell {at}")));
            }
        }
        let until = now(sim) + u64::try_from(DUE_IN_MS).unwrap_or(u64::MAX) + BELLS_MS;
        let mut next = now(sim);
        while now(sim) < until {
            if now(sim) >= next {
                next = now(sim) + READ_EVERY_MS;
                let read = watch.read.clone();
                sim.send(1, &full, &read, watch)?;
            }
            step(sim, watch, driver)?;
        }
    }
    Ok(None)
}

fn cap_rolls_back(seed: u64) -> Ending {
    match judged(seed) {
        Ok((trace, None)) => Ending::passed(trace),
        Ok((trace, Some(why))) => Ending::failed(trace, why),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

fn judged(seed: u64) -> Result<(String, Option<String>), Failure> {
    let mut watch = Watch::new();
    let options = Options {
        nodes: vec![1],
        bundle: Some(held(the_app(), "bundle-cap-rolls-back")),
        ..Options::default()
    };
    let mut sim = Sim::<M>::start(seed, options, &mut watch)?;
    let (harm, _) = troubled(&sim);
    let mut driver = Driver { harm, boots: 0 };
    if let Some(what) = fill(&mut sim, &mut watch, &mut driver)? {
        let why = format!("nothing tested: the set-up's {what} never committed, so the actor never came near its cap");
        return Ok((sim.trace_hash(), Some(why)));
    }
    let rounds = rounds(&mut sim, &mut watch, &mut driver)?;
    if let Some(what) = bells(&mut sim, &mut watch, &mut driver)? {
        let why = format!("nothing tested of fires: {what} never armed");
        return Ok((sim.trace_hash(), Some(why)));
    }
    let pages = stored_db_pages(&sim, &watch.full).unwrap_or(0);
    Ok((sim.trace_hash(), verdict(&watch, &rounds, pages)))
}

/// Each failed fire and its timer's next, where nothing could bring that one sooner than the backoff: a fault may delay
/// a fire and never bring it sooner, but for a new holding, a skew of the clock, or a disk or node that could not write
/// its retry. With each, whether the fire before it was the last retry, after which the timer gives up.
fn judged_gaps(watch: &Watch) -> Vec<(&str, &Fire, &Fire, bool)> {
    let retries = TIMER_DELIVERY_RETRIES.value().0;
    let mut gaps = vec![];
    for (timer, fires) in &watch.fires {
        let mut failed_before = 0_u64;
        for pair in fires.windows(2) {
            let [one, next] = pair else { continue };
            failed_before += u64::from(one.failed == Some(true));
            if one.failed == Some(true)
                && one.holding == next.holding
                && one.skew == next.skew
                && one.rough == next.rough
            {
                gaps.push((timer.as_str(), one, next, failed_before >= retries));
            }
        }
    }
    gaps
}

/// Rebuilds after a message's failure at the cap that no fault touched, whose database was read as they ended.
fn message_rebuilds(watch: &Watch) -> Vec<&Read> {
    let judged = watch
        .rebuilds
        .iter()
        .filter(|one| one.fire.is_none() && judged_rebuild(one));
    judged
        .filter_map(|one| one.ended.as_ref().filter(|read| read.seen))
        .collect()
}

/// Whether no fault touched a rebuild from its rollback until a step after its build ended, in one holding.
fn judged_rebuild(one: &Rebuild) -> bool {
    let ended = one.ended.as_ref();
    ended.is_some_and(|read| read.trouble_after == Some(one.trouble) && read.holding == one.holding)
}

/// What is wrong with the run, if anything is.
fn verdict(watch: &Watch, rounds: &Rounds, pages: u64) -> Option<String> {
    let mut wrong: Vec<String> = vec![];
    // (a)
    wrong.extend(rounds.over_wrong.iter().cloned());
    if watch.rollback_wrote > 0 {
        wrong.push(format!(
            "{} rollbacks found the database at more commits than before them",
            watch.rollback_wrote
        ));
    }
    if pages > cap_pages() {
        wrong.push(format!(
            "the bucket holds the database at {pages} pages, past its cap of {}",
            cap_pages()
        ));
    }
    if rounds.over_judged == 0 {
        wrong.push(format!(
            "nothing tested: none of {} writes past the cap ended untouched by a fault",
            rounds.over
        ));
    }
    // (b) and (d)
    let judged: Vec<&Rebuild> = watch.rebuilds.iter().filter(|one| judged_rebuild(one)).collect();
    for one in &judged {
        if one.builds != 1 || !one.left.is_empty() {
            wrong.push(format!(
                "a run that failed at the cap at {} ms was built {} times before its next run, and {:?} came between",
                one.rolled_at, one.builds, one.left
            ));
        }
        let Some(read) = one.ended.as_ref().filter(|read| read.seen) else {
            continue;
        };
        if read.start > read.bound() {
            wrong.push(format!(
                "the rebuild at {} ms read {} bytes, past its checkpoint and log of {} ({:?})",
                read.at,
                read.start,
                read.bound(),
                read
            ));
        }
    }
    let messages = message_rebuilds(watch);
    match (messages.first(), messages.last()) {
        (Some(first), Some(last)) if last.commits >= LONGER * first.commits.max(1) => {
            let held_before = last
                .log_from
                .as_ref()
                .is_some_and(|from| *from <= log_key(first.commits));
            if held_before {
                wrong.push(format!(
                    "the log of the rebuild at {} commits still holds commits from before the one at {}: no checkpoint \
                     took the history out",
                    last.commits, first.commits
                ));
            }
        }
        (Some(first), Some(last)) => wrong.push(format!(
            "nothing tested of a long history: the last rebuild judged came at {} commits, and the first at \
             {}, less than {LONGER} times as many",
            last.commits, first.commits
        )),
        _ => wrong.push("nothing tested: no rebuild after a write past the cap ended untouched by a fault".to_owned()),
    }
    // (c)
    let (mut after_judged, mut timed) = (0, 0);
    for one in &rounds.after {
        let Some(ended) = one.asked.judged() else {
            continue;
        };
        after_judged += 1;
        let what = if one.asked.read { "a read" } else { "a write that fits" };
        if ended.told != Told::Done {
            wrong.push(format!(
                "{what} sent at {} ms, at once after a write was refused at the cap, was told {:?}",
                one.asked.sent, ended.told
            ));
            continue;
        }
        let (Some(to_start), Some(rebuilt_at), Some(ahead_ended)) =
            (one.asked.to_start(), one.rebuilt_at, one.ahead_ended)
        else {
            continue;
        };
        timed += 1;
        let (rebuild, ahead) = (rebuilt_at.saturating_sub(one.asked.sent), ahead_ended - one.asked.sent);
        if to_start > rebuild.max(ahead) {
            wrong.push(format!(
                "{what} sent at {} ms, at once after a write was refused at the cap, started {to_start} ms later, \
                 though the actor was built again {rebuild} ms after it was sent and the ask ahead of it ended {ahead} \
                 ms after: it waited",
                one.asked.sent
            ));
        }
    }
    if after_judged == 0 {
        wrong.push("nothing tested: no ask sent after a refusal at the cap ended untouched by a fault".to_owned());
    } else if timed == 0 && !wrong.iter().any(|one| one.contains("at once after")) {
        wrong.push("nothing tested: no ask after a refusal at the cap started untouched by a fault".to_owned());
    }
    // (e)
    let mut gaps = 0;
    for (timer, one, next, gives_up) in judged_gaps(watch) {
        gaps += 1;
        let gap = next.at - one.at;
        if gap < FIRST_RETRY_MS && !gives_up {
            wrong.push(format!(
                "{timer}'s fire that failed at the cap at {} ms came again {gap} ms later, sooner than the ordinary \
                 backoff's first wait of {FIRST_RETRY_MS} ms",
                one.at
            ));
        }
        if one.trouble == next.trouble && gap > LONGEST_RETRY_MS + READ_EVERY_MS {
            wrong.push(format!(
                "{timer}'s fire that failed at the cap at {} ms came again {gap} ms later, though no fault came \
                 between, past the ordinary backoff's longest wait of {LONGEST_RETRY_MS} ms",
                one.at
            ));
        }
    }
    let failed_fires = watch
        .fires
        .values()
        .flatten()
        .filter(|one| one.failed == Some(true))
        .count();
    if gaps == 0 {
        wrong.push(format!(
            "nothing tested: of {failed_fires} fires that failed at the cap, none came again in the same holding \
             with the clock unskewed"
        ));
    }
    if wrong.is_empty() {
        return None;
    }
    Some(format!(
        "a write past an actor's size cap must roll back like any other, the actor built again once and the next \
         message or timer run in its ordinary turn: {}. Writes past the cap {}, rollbacks {}, rebuilds {} ({} judged), \
         fires failed {failed_fires}",
        wrong.join("; "),
        rounds.over,
        watch.rollbacks,
        watch.rebuilds.len(),
        judged.len(),
    ))
}
