//! `checks/49-actor-at-its-cap` (S-LOG-10): a record actor whose database is at its cap, its log long and holding no
//! checkpoint, as release 1 leaves the actors on production that fail every move with "database or disk is full"
//! (focus, Forum a Forum post: 26 actors on a node at `ACTOR_DATABASE`, every commit kept from position 0, the
//! free list empty, no checkpoint).
//!
//! The machine is the kernel's own `MoveMachine` over the runtime's own store: temperd's `ActorDb`, with the page cap
//! the runtime sets from `Config::max_db_bytes`. The store rolls back a transaction that grows past it and says "this
//! actor's database is at its cap" (`FailureKind::AtItsCap`, the store's `within_its_cap`), before SQLite's own
//! "database or disk is full" can come: a fill that stops on that, or on anything else, means the cap was not the
//! store's first word, and fails here. The cap is the small-cap profile's `ACTOR_DATABASE` (production's divided by
//! `SMALL_CAPS_DIVISOR`), and the machine runs under that profile.
//!
//! The log is filled the way release 1 fills it: moves, each through the machine in one transaction of the store, until
//! a move fails at the cap. A release that writes checkpoints would take its log out as it goes, so while the log is
//! filled this store keeps every commit and stores no checkpoint, nor the dedup bucket rows a checkpoint writes beside
//! it, which is what release 1 does of its own accord (at a release that writes none, nothing is ever held back here,
//! and the count of what was says so). A log with no checkpoint is due one at every commit, so a bucket row let through
//! would be written again at every move of the fill, which release 1 never did: under the small-cap profile's 16
//! buckets those rows pass SQLite's 1,002 bytes, and rewriting a row that keeps overflow pages leaves pages free.
//!
//! Then, as the release under check (a) the next move must commit and answer, store the checkpoint it is due (a log
//! with none is due one at its next commit), take out every commit before it, and leave the database's rows bounded;
//! and (b) a start of the actor's machine over that full store must start, within the store's cap. At a release that
//! writes no checkpoint the next move fails at the cap as it does on production, and that is a broken promise: this
//! check is release 2's red until the release writes them.
//!
//! A retry of the first, a middle and the last move's keys, once their commits are taken out and again after a second
//! checkpoint, must get the receipts they got before, the same chain heads among them (S-LOG-07, finding 74). Where
//! every move arms the record's timer, as World records may, the move on the full store must commit as well, and the
//! store hold the timer row that move armed. And a conversion pass's ask to an actor whose only move was refused, its
//! log empty, must answer without naming a position (release 2 review findings 1-3). A first move told on nothing, as a
//! request handler asks an actor with no files, must go to the actor.
//!
//! The script builds this file as a program. Exit 1 is a broken promise.

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::time::Instant;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::limits::{ACTOR_DATABASE, CHECKPOINT_ROOM, Caps, POLICY_WORK};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Text, Type, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::actor_name;
use temper_kernel::commit::{
    KernelCause, KernelMove, MoveMachine, MoveReply, MoveRequest, Serving,
};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::{CallEnded, chain_head_named};
use temper_kernel::platform::PlatformMachine;
use temper_kernel::policy::Authority;
use temper_kernel::read_models::{CHECKPOINT_PREFIX, DEDUP_BUCKET_PREFIX};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::served::{HeldBundle, NodeBundles};
use temper_kernel::{ActorMachine, MachineError, Row, Txn};
use temper_policy::{CedarAuthorizers, machine_for};
use temperd_storage::Config;
use temperd_storage::db::{ActorDb, LocalDisk, TimerRow};

/// The tenant and the app the item's actor is under.
const TENANT: &str = "00000000000000000000000000000001";
const APP: &str = "00000000000000000000000000000002";
/// Most moves the fill takes before the cap stops one: far more than fit, so a cap never reached is a finding.
const MOST_MOVES: u64 = 1_000_000;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this check is a name")
}

fn set(field: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(field),
        value,
    }
}

fn status(variant: &str) -> Effect {
    set(
        "status",
        Expr::Variant {
            name: name(variant),
            payload: None,
        },
    )
}

/// Whether each move arms the record's timer, and with what the timer's fire is to take: World records may arm one on
/// every move, and a store at its cap has no page for a timer row that grows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Timed {
    No,
    /// The same short text every move: a timer row that never changes its size.
    Short,
    /// The move's own body, so the timer row is as long as the move's body and grows with it.
    Body,
}

/// The timer every move arms when the case says so, and the action its fire runs.
const NUDGE: &str = "nudge";

fn action(called: &str, sources: Sources, to: &str, timed: Timed) -> Action {
    let takes = match timed {
        Timed::No => None,
        Timed::Short => Some(Expr::Literal(Value::Text(Text::new("a short nudge")))),
        Timed::Body => Some(Expr::Input(name("body"))),
    };
    Action {
        name: name(called),
        record: name("World"),
        sources,
        input: InputSchema {
            keys: vec![InputKey {
                name: name("body"),
                ty: Type::Text,
                source: InputSource::Caller,
            }],
        },
        guard: vec![],
        effects: vec![status(to), set("body", Expr::Input(name("body")))],
        follow_ons: takes
            .map(|takes| FollowOn::ArmTimer {
                timer: name(NUDGE),
                input: BTreeMap::from([(name("body"), takes)]).into(),
            })
            .into_iter()
            .collect(),
        published: false,
        sentence: None,
    }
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

/// One record whose every move writes its whole body again, as Axia's World records do, and arms its timer as the case
/// says.
fn app(timed: Timed) -> App {
    let sum = Type::Sum(["A", "B"].iter().map(|one| (name(one), None)).collect());
    let from = |one: &str| Sources::Statuses(vec![name(one)]);
    App {
        records: vec![Record {
            name: name("World"),
            fields: vec![field("status", sum), field("body", Type::Text)],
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
                    record: RecordRef(name("World")),
                    actions: ["Open", "Flip", "Back"]
                        .iter()
                        .map(|one| ActionRef(name(one)))
                        .collect(),
                },
                condition: None,
            }],
        },
        actions: vec![
            action("Open", Sources::Absent, "A", timed),
            action("Flip", from("A"), "B", timed),
            action("Back", from("B"), "A", timed),
            Action {
                effects: vec![set("body", Expr::Input(name("body")))],
                ..action("Nudged", Sources::Statuses(vec![name("A"), name("B")]), "A", Timed::No)
            },
        ],
        rules: vec![],
        timers: vec![Timer {
            name: name(NUDGE),
            record: name("World"),
            when: TimerWhen::Wait {
                after: Expr::Literal(Value::Milliseconds(Int::from_i128(60_000))),
            },
            fires: name("Nudged"),
        }],
        imports: vec![],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

/// The move at this position: the record opened, then flipped and back, each writing a body of `bytes` bytes that
/// differs from the last, under its own key.
fn a_move(at: u64, bytes: usize) -> Result<Vec<u8>, MachineError> {
    let called = match at {
        0 => "Open",
        _ if at % 2 == 1 => "Flip",
        _ => "Back",
    };
    let stamp = format!("{at:020}");
    let body: String = stamp.chars().cycle().take(bytes).collect();
    let someone = OpaqueId::new("someone".to_owned());
    MoveRequest {
        set: name("World"),
        action: name(called),
        record: OpaqueId::new("world".to_owned()),
        input: vec![("body".to_owned(), Value::Text(Text::new(&body)))],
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

/// One actor's database, as the runtime opens it, and the transaction a handler runs in.
struct Store {
    db: ActorDb,
    /// While the log is filled as release 1 fills it: no row is taken out and no checkpoint stored, nor its dedup
    /// buckets' rows, and how many a release that writes them asked for.
    as_release_1: bool,
    held_back: u64,
    /// While it is: under each of the two prefixes a release that writes checkpoints takes out from, the last row it
    /// took out in this transaction. Those rows read as gone until the transaction ends, so its loop goes on, and stay.
    hidden_through: BTreeMap<&'static [u8], Vec<u8>>,
}

/// Which of the log's two prefixes this key is under, if either.
fn trimmed_prefix(key: &[u8]) -> Option<&'static [u8]> {
    [LOG_PREFIX, CHECKPOINT_PREFIX]
        .into_iter()
        .find(|prefix| key.starts_with(prefix))
}

fn store_said(failure: temperd_storage::failure::Failure) -> MachineError {
    MachineError(failure.said)
}

impl Txn for Store {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        1_000
    }
    fn epoch(&self) -> u64 {
        1
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        let hidden = trimmed_prefix(key).and_then(|prefix| self.hidden_through.get(prefix));
        if hidden.is_some_and(|last| key <= last.as_slice()) {
            return Ok(None);
        }
        self.db.txn().and_then(|mut txn| txn.get(key)).map_err(store_said)
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        let of_a_checkpoint = key.starts_with(CHECKPOINT_PREFIX) || key.starts_with(DEDUP_BUCKET_PREFIX);
        if self.as_release_1 && of_a_checkpoint {
            self.held_back += 1;
            return Ok(());
        }
        self.db
            .txn()
            .and_then(|mut txn| txn.put(key, value))
            .map_err(store_said)
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        if let Some(prefix) = trimmed_prefix(key).filter(|_| self.as_release_1) {
            // A release that writes checkpoints takes out the rows under a prefix from its first on, one by one, and
            // only so is hiding through the last one taken out the same as taking each out.
            let first = self.list(prefix, b"", 1)?.into_iter().next().map(|(first, _)| first);
            if first.as_deref() != Some(key) {
                return Err(MachineError(format!(
                    "the fill took out {key:?}, not the first row under its prefix"
                )));
            }
            self.hidden_through.insert(prefix, key.to_vec());
            self.held_back += 1;
            return Ok(());
        }
        self.db.txn().and_then(|mut txn| txn.delete(key)).map_err(store_said)
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let mut from = start.to_vec();
        if let Some(last) = trimmed_prefix(prefix).and_then(|under| self.hidden_through.get(under)) {
            if from.as_slice() <= last.as_slice() {
                from = last.clone();
                from.push(0);
            }
        }
        self.db
            .txn()
            .and_then(|mut txn| txn.list_page(prefix, &from, most))
            .map(|page| page.rows)
            .map_err(store_said)
    }
    fn send(&mut self, _: &str, _: u64, _: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(&mut self, name: &str, deadline_ms: u64, payload: &[u8], retries: u32) -> Result<(), MachineError> {
        self.db
            .txn()
            .and_then(|mut txn| txn.set_timer(name, deadline_ms, payload, retries))
            .map_err(store_said)
    }
    fn cancel_timer(&mut self, name: &str) -> Result<(), MachineError> {
        self.db
            .txn()
            .and_then(|mut txn| txn.cancel_timer(name))
            .map_err(store_said)
    }
}

/// What a store holds, by the rows a kernel reads and the pages SQLite counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Held {
    commits: usize,
    checkpoints: usize,
    first_commit: Option<u64>,
    row_bytes: u64,
    pages: u64,
    free_pages: u64,
}

fn pragma(store: &mut Store, which: &str) -> Result<u64, String> {
    let said = store
        .db
        .txn()
        .and_then(|mut txn| txn.sql(&format!("PRAGMA {which}"), &[]))
        .map_err(|why| why.said)?;
    let shown = format!("{said:?}");
    let digits: String = shown.chars().filter(char::is_ascii_digit).collect();
    digits.parse().map_err(|_| format!("PRAGMA {which} said {shown}"))
}

impl Store {
    fn held(&mut self) -> Result<Held, String> {
        self.db.begin().map_err(|why| why.said)?;
        let looked = (|| {
            let commits = self.list(LOG_PREFIX, b"", usize::MAX).map_err(|why| why.0)?;
            let checkpoints = self.list(CHECKPOINT_PREFIX, b"", usize::MAX).map_err(|why| why.0)?;
            let everything = self.list(b"", b"", usize::MAX).map_err(|why| why.0)?;
            let first_commit = commits.first().and_then(|(key, _)| {
                let digits: String = key
                    .iter()
                    .map(|byte| char::from(*byte))
                    .filter(char::is_ascii_digit)
                    .collect();
                digits.parse().ok()
            });
            Ok(Held {
                commits: commits.len(),
                checkpoints: checkpoints.len(),
                first_commit,
                row_bytes: everything.iter().map(|(key, row)| (key.len() + row.len()) as u64).sum(),
                pages: pragma(self, "page_count")?,
                free_pages: pragma(self, "freelist_count")?,
            })
        })();
        self.db.rollback().map_err(|why| why.said)?;
        looked
    }

    /// Runs one handler in one transaction, as the runtime does: kept if it answers, rolled back if it fails.
    fn handle(&mut self, machine: &mut impl ActorMachine, request: &[u8]) -> Result<Vec<u8>, String> {
        self.hidden_through.clear();
        self.db.begin().map_err(|why| why.said)?;
        let handled = machine.handle(request, self);
        // What the fill hid was hidden for that transaction alone.
        self.hidden_through.clear();
        match handled {
            Ok(reply) => match self.db.commit() {
                Ok(_) => Ok(reply),
                Err(why) => Err(format!("its commit failed: {}", why.said)),
            },
            Err(why) => {
                let _ = self.db.rollback();
                Err(why.0)
            }
        }
    }

    /// Starts the item's actor as a node starts it when it holds the app's bundle, over this store.
    fn start(&mut self, timed: Timed) -> Result<PlatformMachine, String> {
        let actor = actor_name(&name("World"), "world");
        let running = mint_running(&format!("t{TENANT}-a{APP}-{actor}")).map_err(|why| format!("{why:?}"))?;
        let RunningScope::Actor(scope) = &running else {
            return Err(format!("{actor} names no app's actor"));
        };
        let serving = Serving {
            bundle: "bundle-of-worlds".to_owned(),
            control_position: 1,
        };
        let mut given = NodeBundles::default();
        given.hold(&scope.app(), HeldBundle::of(app(timed), serving));
        let mut machine = PlatformMachine::default();
        machine.runs_in(Ok(running.clone())).map_err(|why| why.0)?;
        machine.serves(&given, scope);
        machine.answers_through(&CedarAuthorizers, &running);
        self.db.begin().map_err(|why| why.said)?;
        let started = machine.start(self).map_err(|why| why.0).and_then(|()| {
            machine
                .recovered(Some(&running), self)
                .map_err(|why| why.word().to_owned())
        });
        match started {
            Ok(()) => {
                self.db
                    .commit()
                    .map_err(|why| format!("its start's commit failed: {}", why.said))?;
                Ok(machine)
            }
            Err(why) => {
                let _ = self.db.rollback();
                Err(why)
            }
        }
    }
}

fn config(cap: u64) -> Config {
    Config {
        max_db_bytes: cap,
        ..Config::default()
    }
}

/// A new, empty database for an actor, as a node makes one.
fn open(dir: &str, cap: u64) -> Result<ActorDb, String> {
    ActorDb::install(&LocalDisk::real(), dir, &[], &config(cap)).map_err(|why| why.said)
}

/// The database whose files are in this directory, as a node opens the files it kept.
fn reopen(dir: &str, cap: u64) -> Result<ActorDb, String> {
    ActorDb::reopen(&LocalDisk::real(), dir, &config(cap), None).map_err(|why| why.said)
}

/// A copy of a database's files, taken while no handler runs, so the database and its log agree.
fn copy_files(from: &str, to: &str) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|why| why.to_string())?;
    for one in std::fs::read_dir(from).map_err(|why| why.to_string())? {
        let one = one.map_err(|why| why.to_string())?;
        std::fs::copy(one.path(), format!("{to}/{}", one.file_name().to_string_lossy()))
            .map_err(|why| why.to_string())?;
    }
    Ok(())
}

fn machine(caps: Caps, timed: Timed) -> MoveMachine {
    machine_for(app(timed), Authority::of(vec![]), POLICY_WORK.value()).under_caps(caps)
}

/// The key of the fill's move at this position asked again: what it came to, and the chain head its receipt names.
fn asked_again(store: &mut Store, moves: &mut MoveMachine, at: u64, body: usize) -> Result<Asked, String> {
    let answer = store.handle(moves, &a_move(at, body).map_err(|why| why.0)?)?;
    Ok((
        MoveReply::from_bytes(&answer),
        chain_head_named(CallEnded::Replied(&answer)),
    ))
}

type Asked = (Result<MoveReply, MachineError>, Option<Vec<u8>>);

fn hex(head: &Option<Vec<u8>>) -> Option<String> {
    head.as_ref()
        .map(|head| head.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The keys asked again: the fill's first move's, a middle one's and its last's, so a head looked up by the wrong
/// position, or carried to a later checkpoint under the wrong one, names another commit's.
fn asked_keys(filled: u64) -> Vec<u64> {
    let mut keys = vec![0, filled / 2, filled.saturating_sub(1)];
    keys.dedup();
    keys
}

/// Each of these keys asked again must come back as the repeat of its own commit, naming the head it named before
/// its commit was taken out (S-LOG-07).
fn heads_kept(
    store: &mut Store,
    moves: &mut MoveMachine,
    (case, body): (&str, usize),
    before: &[(u64, Option<Vec<u8>>)],
    when: &str,
    broken: &mut Vec<String>,
) -> Result<(), String> {
    for (at, first) in before {
        let (reply, head) = asked_again(store, moves, *at, body)?;
        let replayed = matches!(reply, Ok(MoveReply::Replayed { position }) if position == *at);
        if !replayed || head != *first || first.as_ref().is_none_or(Vec::is_empty) {
            broken.push(format!(
                "{case}: the key of move {at} asked again {when} named head {:?} with {reply:?}, not {:?} as before",
                hex(&head),
                hex(first),
            ));
        }
    }
    Ok(())
}

/// The row a store holds for this record's timer, read in a transaction of its own.
fn timer_row(store: &mut Store) -> Result<Option<TimerRow>, String> {
    let row = format!("{NUDGE}/{}", actor_name(&name("World"), "world"));
    store.db.begin().map_err(|why| why.said)?;
    let read = store
        .db
        .txn()
        .and_then(|mut txn| txn.timer(&row))
        .map_err(|why| why.said);
    store.db.rollback().map_err(|why| why.said)?;
    read
}

/// A conversion pass's ask, as `temper-host`'s pointers send it to every actor of an app with converters (pointers.rs
/// `go_on_with_the_pass`), to an actor whose only move was refused: its database is there and holds no commit. It must
/// answer, and name no position, since its log has none (S-LOG-07; release 2 review finding 1).
fn refused_only(root: &str, broken: &mut Vec<String>) -> Result<String, String> {
    let caps = Caps::Small;
    let dir = format!("{root}/refused-only");
    let mut store = Store {
        db: open(&dir, ACTOR_DATABASE.under(caps).value().0)?,
        as_release_1: false,
        held_back: 0,
        hidden_through: BTreeMap::new(),
    };
    let mut moves = machine(caps, Timed::No);
    // Flip, from status A, on a record never opened.
    let refused = store.handle(&mut moves, &a_move(1, 100).map_err(|why| why.0)?)?;
    let refused = MoveReply::from_bytes(&refused);
    if !matches!(refused, Ok(MoveReply::Refused { .. })) {
        return Err(format!("the refused-only actor's move came to {refused:?}"));
    }
    let ask = KernelMove {
        cause: KernelCause::Conversion { deploy: 1 },
    };
    let answered = store.handle(&mut moves, &ask.to_bytes());
    let held = store.held()?;
    let reply = answered.as_ref().map(|reply| MoveReply::from_bytes(reply));
    let named = matches!(reply, Ok(Ok(MoveReply::Applied { .. } | MoveReply::Replayed { .. })));
    if answered.is_err() || named || held.commits != 0 {
        broken.push(format!(
            "refused-only: a conversion ask to an actor whose only move was refused came to {reply:?}, with {} commits",
            held.commits
        ));
    }
    Ok(format!(
        "refused-only: its move came to {refused:?}; a conversion ask then came to {reply:?}, with {} commits",
        held.commits
    ))
}

/// A first move asked of an actor with no files, as a request handler asks it before any node takes the actor up (temper-host
/// intercept.rs `intercept`): it tries to leave a row, so it goes to the actor, whatever its reply on a store that keeps
/// nothing came to. Its commit has no row there, and no head, so a reply built on it fails, and a request handler that took that
/// failure for the answer would fail the ask on every retry (the storm's 55 misses on a_storm_holds_every_invariant
/// seed 4, release 2).
fn first_move_on_nothing(broken: &mut Vec<String>) -> String {
    let mut moves = machine(Caps::Small, Timed::No);
    let told = a_move(0, 100).and_then(|request| moves.told_on_nothing(None, &request, 1_000));
    if !matches!(told, Ok(None)) {
        broken.push(format!(
            "on-nothing: a first move told on nothing was not sent to the actor: it came to {told:?}"
        ));
    }
    format!("on-nothing: a first move told on nothing came to {told:?}")
}

/// One case: a body of this many bytes a move, under this profile.
struct Case {
    called: &'static str,
    caps: Caps,
    body: usize,
    /// Prints how long every this many moves of the fill take, or none at 0.
    every: u64,
    timed: Timed,
    /// How many bytes longer each move's body is once the store is full than the fill's were: a record's body varies
    /// from move to move, as Axia's World records' did, and a longer one needs pages it did not before.
    grows: usize,
}

fn run(case: &Case, root: &str, broken: &mut Vec<String>) -> Result<String, String> {
    let cap = ACTOR_DATABASE.under(case.caps).value().0;
    let room = CHECKPOINT_ROOM.under(case.caps).value().0;
    let dir = format!("{root}/{}", case.called);
    // A measurement may take up a store an earlier build filled, at production's cap a long fill (AT_CAP_REUSE).
    let reused = std::env::var("AT_CAP_REUSE").is_ok() && std::path::Path::new(&format!("{dir}/db.sqlite")).exists();
    let mut store = Store {
        db: if reused { reopen(&dir, cap)? } else { open(&dir, cap)? },
        as_release_1: true,
        held_back: 0,
        hidden_through: BTreeMap::new(),
    };
    let mut moves = machine(case.caps, case.timed);
    let later_body = case.body + case.grows;
    // The fill: release 1's moves until the cap stops one.
    let mut next = if reused { store.held()?.commits as u64 } else { 0 };
    let stopped = loop {
        if reused {
            break String::from("this actor's database is at its cap (a store filled before, taken up)");
        }
        if next >= MOST_MOVES {
            return Err(format!(
                "{MOST_MOVES} moves of {} bytes never reached the cap of {cap}",
                case.body
            ));
        }
        let request = a_move(next, case.body).map_err(|why| why.0)?;
        let took = Instant::now();
        let answered = store.handle(&mut moves, &request);
        // How long a move takes as the log grows, for the record: every move of release 1 folds its whole log.
        if case.every > 0 && next % case.every == 0 {
            println!(
                "{}: fill move {next} over about {} log bytes took {:?}",
                case.called,
                next * case.body as u64,
                took.elapsed()
            );
        }
        match answered {
            Ok(reply) => match MoveReply::from_bytes(&reply) {
                Ok(MoveReply::Applied { position }) if position == next => next += 1,
                other => return Err(format!("the fill's move at {next} came to {other:?}")),
            },
            Err(why) => break why,
        }
    };
    let full = store.held()?;
    let fill_held_back = store.held_back;
    if !reused {
        copy_files(&dir, &format!("{dir}-start-kept"))?;
    }
    if !stopped.contains("this actor's database is at its cap") {
        return Err(format!(
            "the fill stopped at {next} for something other than the cap: {stopped}"
        ));
    }
    if full.checkpoints != 0 || full.first_commit != Some(0) || full.free_pages != 0 {
        return Err(format!("the fill did not leave release 1's store: {full:?}"));
    }
    let mut said = vec![format!(
        "{}: the fill stopped at move {next} with \"{stopped}\": {} commits from 0, no checkpoint, {} of {} pages, \
         {} free, {} row bytes; release 1's store kept by holding back {fill_held_back} writes",
        case.called,
        full.commits,
        full.pages,
        cap / 4096,
        full.free_pages,
        full.row_bytes,
    )];
    // (a) The release under check: the next move on the full store.
    store.as_release_1 = false;
    // The keys asked again before their commits are taken out: what their receipts name, the chain head among it.
    let mut before = Vec::new();
    for at in asked_keys(next) {
        let (reply, head) = asked_again(&mut store, &mut moves, at, case.body)?;
        said.push(format!(
            "{}: the key of move {at} asked again came to {reply:?} naming head {:?} before its commit was taken out",
            case.called,
            hex(&head)
        ));
        before.push((at, head));
    }
    let timer_before = timer_row(&mut store)?;
    let request = a_move(next, later_body).map_err(|why| why.0)?;
    let took = Instant::now();
    let answered = store.handle(&mut moves, &request);
    let took = took.elapsed();
    let after = store.held()?;
    match answered.as_ref().map(|reply| MoveReply::from_bytes(reply)) {
        Ok(Ok(MoveReply::Applied { position })) if position == next => {
            said.push(format!(
                "{}: the move at {next} on the full store committed in {took:?}: {} commits from {:?}, {} checkpoint, \
                 {} pages, {} free, {} row bytes",
                case.called,
                after.commits,
                after.first_commit,
                after.checkpoints,
                after.pages,
                after.free_pages,
                after.row_bytes
            ));
            if after.checkpoints != 1 || after.first_commit != Some(next) || after.commits != 1 {
                broken.push(format!(
                    "{}: the move at {next} committed but left {after:?}, not its checkpoint and its own commit alone",
                    case.called
                ));
            }
            if after.row_bytes >= room {
                broken.push(format!(
                    "{}: after its checkpoint the store holds {} row bytes, past CHECKPOINT_ROOM {room}",
                    case.called, after.row_bytes
                ));
            }
        }
        other => {
            broken.push(format!(
                "{}: the move at {next} on the full store came to {other:?}, with {after:?}",
                case.called
            ));
            return Ok(said.join("\n"));
        }
    }
    // The timer the move armed is in the store, armed by this move: its fire's key names this move's position, and
    // where it takes the body, this move's body (review finding 3).
    if case.timed != Timed::No {
        let after = timer_row(&mut store)?;
        let stamp = format!("{next:020}");
        let armed_now = after.as_ref().is_some_and(|row| {
            row.deadline_ms == 61_000
                && Some(&row.payload) != timer_before.as_ref().map(|row| &row.payload)
                && (case.timed != Timed::Body || row.payload.windows(stamp.len()).any(|part| part == stamp.as_bytes()))
        });
        said.push(format!(
            "{}: after the move at {next} its timer row has deadline {:?} and {:?} payload bytes",
            case.called,
            after.as_ref().map(|row| row.deadline_ms),
            after.as_ref().map(|row| row.payload.len())
        ));
        if !armed_now {
            broken.push(format!(
                "{}: after the move at {next} its timer row is {:?}, not the one that move armed (deadline 61000, \
                 its own payload); before the move it was {:?}",
                case.called,
                after.as_ref().map(|row| (row.deadline_ms, row.payload.len())),
                timer_before.as_ref().map(|row| (row.deadline_ms, row.payload.len())),
            ));
        }
    }
    // The same keys asked again once their commits are taken out: the receipt a caller's retry gets (finding 74's case).
    let asked = (case.called, case.body);
    heads_kept(
        &mut store,
        &mut moves,
        asked,
        &before,
        "after its commit was taken out",
        broken,
    )?;
    // The moves after it go on, within the cap, and the log stays bounded.
    let mut most = after;
    for at in next + 1..next + 1 + 4 * full.commits as u64 {
        let request = a_move(at, later_body).map_err(|why| why.0)?;
        let answered = store.handle(&mut moves, &request);
        let held = store.held()?;
        if !matches!(answered.as_ref().map(|reply| MoveReply::from_bytes(reply)),
            Ok(Ok(MoveReply::Applied { position })) if position == at)
        {
            broken.push(format!(
                "{}: the move at {at} after the checkpoint came to {answered:?}, with {held:?}",
                case.called
            ));
            break;
        }
        if held.row_bytes > most.row_bytes {
            most = held;
        }
    }
    said.push(format!(
        "{}: {} moves after it each committed; the most the store held was {} commits, {} row bytes, {} pages",
        case.called,
        4 * full.commits,
        most.commits,
        most.row_bytes,
        most.pages
    ));
    if most.row_bytes >= cap {
        broken.push(format!(
            "{}: the moves after it reached {} row bytes, the cap",
            case.called, most.row_bytes
        ));
    }
    // A later checkpoint carries the heads of the dedup entries the first one kept: the same keys asked again after it
    // (review finding 2).
    let last = store.held()?;
    if last.first_commit.is_none_or(|first| first <= next) {
        broken.push(format!(
            "{}: the moves after the first checkpoint stored no second one: {last:?}",
            case.called
        ));
    }
    heads_kept(
        &mut store,
        &mut moves,
        asked,
        &before,
        "after a second checkpoint",
        broken,
    )?;
    // (b) A start over a store full as release 1 left it: a copy of its files as they were before (a).
    let _ = std::fs::remove_dir_all(format!("{dir}-start"));
    copy_files(&format!("{dir}-start-kept"), &format!("{dir}-start"))?;
    let mut again = Store {
        db: reopen(&format!("{dir}-start"), cap)?,
        as_release_1: false,
        held_back: 0,
        hidden_through: BTreeMap::new(),
    };
    let took = Instant::now();
    match again.start(case.timed) {
        Ok(mut started) => {
            let took = took.elapsed();
            let request = a_move(next, later_body).map_err(|why| why.0)?;
            let answered = again.handle(&mut started, &request);
            let held = again.held()?;
            said.push(format!(
                "{}: a start over {} commits at the cap started in {took:?}; its next move came to {:?}, with {} \
                 commits and {} checkpoint",
                case.called,
                next,
                answered.as_ref().map(|reply| MoveReply::from_bytes(reply)),
                held.commits,
                held.checkpoints
            ));
            if !matches!(
                answered.as_ref().map(|reply| MoveReply::from_bytes(reply)),
                Ok(Ok(MoveReply::Applied { .. }))
            ) {
                broken.push(format!(
                    "{}: the started actor's next move came to {answered:?}",
                    case.called
                ));
            }
        }
        Err(why) => broken.push(format!("{}: a start over a full store failed: {why}", case.called)),
    }
    Ok(said.join("\n"))
}

fn main() -> ExitCode {
    let root = std::env::var("AT_CAP_DIR").unwrap_or_else(|_| {
        std::env::temp_dir()
            .join(format!("at-cap-{}", std::process::id()))
            .display()
            .to_string()
    });
    let production = std::env::var("AT_CAP_PRODUCTION").is_ok();
    // Axia's World records were 120-180 KiB a commit; the second case is that divided as the profile divides sizes.
    let cases = if production {
        vec![Case {
            called: "production-150KiB",
            caps: Caps::Production,
            body: 150 * 1024,
            every: 100,
            timed: Timed::No,
            grows: 0,
        }]
    } else {
        vec![
            Case {
                called: "small-150KiB",
                caps: Caps::Small,
                body: 150 * 1024,
                every: 0,
                timed: Timed::No,
                grows: 0,
            },
            Case {
                called: "small-2400B",
                caps: Caps::Small,
                body: 2_400,
                every: 0,
                timed: Timed::No,
                grows: 0,
            },
            // Every move arms the record's timer, its row the same size each time, and the store's next move is a
            // page longer than the fill's.
            Case {
                called: "small-2400B-timer-short",
                caps: Caps::Small,
                body: 2_400,
                every: 0,
                timed: Timed::Short,
                grows: 4_096,
            },
            // Every move arms it with its body, so the timer's row spills to overflow pages and the store's next move,
            // a page longer, needs more of them: written before anything is taken out, they find no page.
            Case {
                called: "small-2400B-timer-body",
                caps: Caps::Small,
                body: 2_400,
                every: 0,
                timed: Timed::Body,
                grows: 4_096,
            },
            Case {
                called: "small-150KiB-timer-body",
                caps: Caps::Small,
                body: 150 * 1024,
                every: 0,
                timed: Timed::Body,
                grows: 4_096,
            },
        ]
    };
    let mut broken = Vec::new();
    println!("{}", first_move_on_nothing(&mut broken));
    match refused_only(&root, &mut broken) {
        Ok(said) => println!("{said}"),
        Err(why) => {
            println!("at-cap: could not run refused-only: {why}");
            return ExitCode::from(2);
        }
    }
    for case in &cases {
        match run(case, &root, &mut broken) {
            Ok(said) => println!("{said}"),
            Err(why) => {
                println!("at-cap: could not run {}: {why}", case.called);
                return ExitCode::from(2);
            }
        }
    }
    if broken.is_empty() {
        println!(
            "at-cap: every actor at its cap with no checkpoint committed its next move, stored its checkpoint, took its log out and started"
        );
        ExitCode::SUCCESS
    } else {
        for one in broken {
            println!("at-cap: {one}");
        }
        ExitCode::from(1)
    }
}
