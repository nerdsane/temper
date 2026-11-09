//! `checks/83-start-read-idle` (S-CLUSTER-06, B-06, B-07): what a start, a read and an idle stretch cost, measured on
//! the real machine, on real nodes over the pinned runtime's real engine and its simulated bucket and disk, with no
//! fault on, so that each number is the same on every run of a seed.
//!
//! A start: what its machine read through its transaction, which is all a machine can read, and what the bucket was
//! asked on its way, the restore's part shown apart, since that is the runtime's own and grows with this actor alone
//! (S-CLUSTER-06's default). Each must not grow with the app's other actors, and what the machine read must not grow with
//! this actor's history or with its records that have nothing due.
//!
//! An idle stretch: on actors unloaded and on actors left loaded, what each of them caused, which must be nothing, and
//! what the whole cluster did, which must stay under its budget per minute and not grow with the actors.
//!
//! Memory: what a machine keeps from one move to the next, read from the allocator at the moment it is dropped, which
//! must not grow with the records it touched, and must hold no copy of its app's bundle.
//!
//! Times are what section 16's profiles charge for the counted work, and only those counters decide.
//!
//! Exit 1 means a budget is broken, and exit 2 means this could not run.
use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};

use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Expr};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::kinds::App;
use temper_ir::limits::{ACTOR_IDLE_PERIOD, LOG_TAIL_COMMITS};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::commit::{MachineFrom, MoveReply, MoveRequest, MoveTable, Serving};
use temper_kernel::outcome::ReadRequest;
use temper_kernel::platform::PlatformMachine;
use temper_kernel::scope::mint_running;
use temper_kernel::served::HeldBundle;
use temper_kernel::start::StartRead;
use temper_kernel::{ActorMachine, MachineError, Row, Txn};
use temper_sim::{BucketWork, Event, Failure, Options, Scenario, Sim, Step, World};
use temper_step::TransitionTable;

/// The seeds measured. Each is one schedule, and the numbers are the worst of them.
const SEEDS: [u64; 2] = [11, 12];
const NODES: [u64; 3] = [1, 2, 3];
/// A start's budget, on the slow-drive profile: B-06's first number, v1's 20 s serve deadline. It only tightens.
const START_BUDGET_MS: u64 = 20_000;
/// A first read's budget, cold or warm, on the slow-drive profile: B-06's first number. It only tightens.
const FIRST_READ_BUDGET_MS: u64 = 1_000;
/// The slow-drive profile's worst charge for a durable write, in ms, and its worst rate for cold reads (section 16).
const SLOW_DRIVE_WRITE_MS: u64 = 300;
const SLOW_DRIVE_READ_BYTES_PER_S: u64 = 13_000_000;
/// The slow-network profile's worst charge for a remote round trip (section 16). B-06 is not measured on it, so it is
/// shown and decides nothing.
const SLOW_NETWORK_TRIP_MS: u64 = 215;
/// How long an idle stretch goes.
const STRETCH_MS: u64 = 10 * 60 * 1_000;
/// How the fixture's sizes go up.
const TIMES: u64 = 10;
const NOTES: u64 = 40;
const LINES: u64 = 8;
const OTHERS: u64 = 4;
/// The most a tail's bytes may differ by across sizes, in the digits of a position or a time, as a share of them.
const TAIL_BYTES_WITHIN: u64 = 16;
/// How long an actor stays loaded with nothing to do, here. Far shorter than the stated period, which is simulated time
/// that costs a run nothing but its leases' renewals, but then a run would have to go by it for each actor.
const IDLE_MS: u64 = 5_000;
/// Long past any stretch here, so no timer of these actors falls due unless a fixture says so.
const FAR_OFF_MS: i128 = 30 * 24 * 60 * 60 * 1_000;
/// How long a timer that is to fall due in a stretch waits.
const SOON_MS: i128 = 2 * 60 * 1_000;
/// Past the longest lease a seed can draw.
const PAST_ANY_LEASE_MS: u64 = 25_000;
/// What these actors run under.
const BUNDLE: &str = "bundle-of-orders";

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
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

fn record(called: &str, parent: Option<&str>) -> Record {
    let statuses = Type::Sum([(name("Live"), None), (name("Done"), None)].into());
    Record {
        name: name(called),
        fields: vec![field("status", statuses)],
        status: name("status"),
        status_sentences: BTreeMap::new(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: parent.map(name),
    }
}

fn to(variant: &str) -> Expr {
    Expr::Variant {
        name: name(variant),
        payload: None,
    }
}

fn action(called: &str, sources: Sources, input: Vec<InputKey>, effects: Vec<Effect>, follow_ons: Vec<FollowOn>) -> Action {
    Action {
        name: name(called),
        record: name("Order"),
        sources,
        input: InputSchema { keys: input },
        guard: vec![],
        effects,
        follow_ons,
        published: false,
        sentence: None,
    }
}

/// The app measured: an order is an actor of its own, with a timer and the lines it owns. `Hold` makes one with its timer
/// due far off, `Soon` one with its timer due in a stretch, `Note` adds a commit and `AddLine` a record to its actor.
fn app() -> App {
    let live = || Sources::Statuses(vec![name("Live")]);
    let becomes_live = || {
        vec![Effect::Set {
            on: Target::This,
            field: name("status"),
            value: to("Live"),
        }]
    };
    let arm = |timer: &str| {
        vec![FollowOn::ArmTimer {
            timer: name(timer),
            input: BTreeMap::new(),
        }]
    };
    let part = InputKey {
        name: name("part"),
        ty: Type::Text,
        source: InputSource::Caller,
    };
    let spawn_a_line = Effect::Spawn {
        record: name("Line"),
        id: Expr::Binary(BinaryOp::ChildId, Box::new(Expr::This), Box::new(Expr::Input(name("part")))),
        fields: [(name("status"), to("Live"))].into(),
    };
    let actions = vec![
        action("Hold", Sources::Absent, vec![], becomes_live(), arm("expiry")),
        action("Soon", Sources::Absent, vec![], becomes_live(), arm("soon")),
        action("Note", live(), vec![], vec![], vec![]),
        action("AddLine", live(), vec![part], vec![spawn_a_line], vec![]),
        action("Expire", live(), vec![], vec![], vec![]),
    ];
    let everyone = |what: What| Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::AgentForPerson),
        what,
        condition: None,
    };
    let reads = |record: &str| {
        everyone(What::Reads {
            record: RecordRef(name(record)),
            fields: ReadFields::All,
        })
    };
    let moves = everyone(What::Moves {
        record: RecordRef(name("Order")),
        actions: actions.iter().map(|one| ActionRef(one.name.clone())).collect(),
    });
    let timer = |called: &str, after_ms: i128| Timer {
        name: name(called),
        record: name("Order"),
        when: TimerWhen::Wait {
            after: Expr::Literal(Value::Milliseconds(Int::from_i128(after_ms))),
        },
        fires: name("Expire"),
    };
    App {
        records: vec![record("Order", None), record("Line", Some("Order"))],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![moves, reads("Order"), reads("Line")],
        },
        actions,
        rules: vec![],
        timers: vec![timer("expiry", FAR_OFF_MS), timer("soon", SOON_MS)],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

#[derive(Debug)]
struct OrdersApp;
impl MoveTable for OrdersApp {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: BUNDLE.to_owned(),
            control_position: 1,
        }
    }
}
type Orders = MachineFrom<OrdersApp>;

fn the_agent() -> Principal {
    Principal::verified(
        CallerKind::AgentForPerson,
        OpaqueId::new("agent-1".to_owned()),
        Some(OpaqueId::new("person-1".to_owned())),
    )
}

/// What a run hears.
#[derive(Debug, Default)]
struct Heard {
    ended: BTreeMap<Vec<u8>, Event>,
    unloaded: BTreeSet<String>,
    /// Runs on each actor, of a request or a timer.
    runs: BTreeMap<String, u64>,
    fires: BTreeMap<String, u64>,
    frames: u64,
    wakes: u64,
    /// The disk reads of each node when a restore there ended.
    restored_at: BTreeMap<(u64, String), u64>,
    held_on: BTreeMap<String, u64>,
}

impl Scenario for Heard {
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { body, .. } | Event::NotAnswered { body, .. } => {
                self.ended.insert(body.clone(), event.clone());
            }
            Event::Unloaded { actor, .. } => {
                self.unloaded.insert(actor.clone());
            }
            Event::Started { actor, .. } => *self.runs.entry(actor.clone()).or_default() += 1,
            Event::TimerStarted { actor, .. } => {
                *self.runs.entry(actor.clone()).or_default() += 1;
                *self.fires.entry(actor.clone()).or_default() += 1;
            }
            Event::Transmitted { .. } => self.frames += 1,
            Event::WakeSent { .. } => self.wakes += 1,
            Event::Restored { node, actor, .. } => {
                let nodes = world.nodes();
                let reads = nodes.iter().find(|one| one.id() == *node).map_or(0, |one| one.disk_reads());
                self.restored_at.insert((*node, actor.clone()), reads);
                self.held_on.insert(actor.clone(), *node);
            }
            _ => {}
        }
        Ok(())
    }
}

struct Run {
    sim: Sim<Orders>,
    heard: Heard,
    next_key: u64,
}

type Done<T> = Result<T, String>;

fn said(failure: Failure) -> String {
    format!("seed {} transition {}: {}", failure.seed, failure.transition, failure.message)
}

impl Run {
    fn start(seed: u64, idle_ms: u64) -> Done<Self> {
        let options = Options {
            nodes: NODES.to_vec(),
            faults: vec![],
            idle_ms,
            count_bucket: true,
            ..Options::default()
        };
        let mut heard = Heard::default();
        let sim = Sim::<Orders>::start(seed, options, &mut heard).map_err(said)?;
        Ok(Self { sim, heard, next_key: 0 })
    }

    fn pass(&mut self, ms: u64) -> Done<()> {
        self.sim.pass(ms, &NODES, &mut self.heard).map_err(said)
    }

    fn ask(&mut self, from: u64, actor: &str, body: &[u8]) -> Done<Event> {
        self.heard.ended.remove(body);
        self.sim.call(from, actor, body, &mut self.heard).map_err(said)?;
        self.sim.drive(&mut self.heard, |_| true, |_| false).map_err(said)?;
        let mut waited = 0;
        while !self.heard.ended.contains_key(body) && waited < 6 {
            self.pass(PAST_ANY_LEASE_MS)?;
            waited += 1;
        }
        self.heard.ended.get(body).cloned().ok_or_else(|| format!("{actor} was asked and said nothing"))
    }

    fn moved(&mut self, from: u64, actor: &str, action: &str, input: Vec<(String, Value)>) -> Done<u64> {
        self.next_key += 1;
        let request = MoveRequest {
            action: name(action),
            record: OpaqueId::new(actor.to_owned()),
            input,
            principal: the_agent(),
            key: format!("key-{}", self.next_key),
            trace_context: vec![],
            platform_positions: vec![],
        };
        let body = request.to_bytes().map_err(|why| format!("{why:?}"))?;
        match self.ask(from, actor, &body)? {
            Event::Answered { reply, .. } => match MoveReply::from_bytes(&reply) {
                Ok(MoveReply::Applied { position }) => Ok(position),
                other => Err(format!("{action} on {actor} was told {other:?}")),
            },
            other => Err(format!("{action} on {actor} ended as {other:?}")),
        }
    }

    fn read(&mut self, from: u64, actor: &str) -> Done<()> {
        let request = ReadRequest {
            record: name("Order"),
            id: OpaqueId::new(actor.to_owned()),
            principal: the_agent(),
        };
        let body = request.to_bytes().map_err(|why| format!("{why:?}"))?;
        match self.ask(from, actor, &body)?.read_outcome() {
            Some(temper_kernel::outcome::ReadOutcome::Found { .. }) => Ok(()),
            other => Err(format!("a read of {actor} was told {other:?}")),
        }
    }

    fn work_total(&self) -> BucketWork {
        self.sim.bucket_work().values().fold(BucketWork::default(), |all, one| all.and(*one))
    }

    fn work_under(&self, prefix: &str) -> BucketWork {
        let under = self.sim.bucket_work().iter().filter(|(key, _)| key.starts_with(prefix));
        under.fold(BucketWork::default(), |all, (_, one)| all.and(*one))
    }

    fn disk_reads(&self, node: u64) -> u64 {
        let world = self.sim.world();
        let nodes = world.nodes();
        nodes.iter().find(|one| one.id() == node).map_or(0, |one| one.disk_reads())
    }
}

/// What a fixture holds.
#[derive(Clone, Copy, Debug, Default)]
struct Sizes {
    notes: u64,
    lines: u64,
    others: u64,
}

impl Sizes {
    const fn base() -> Self {
        Self {
            notes: NOTES,
            lines: LINES,
            others: OTHERS,
        }
    }
}

/// What a read of one actor no node holds cost, its start included.
#[derive(Clone, Copy, Debug, Default)]
struct Cold {
    start: StartRead,
    /// What the bucket was asked of this actor.
    own: BucketWork,
    /// What it was asked of anything else meanwhile.
    elsewhere: BucketWork,
    /// What it was asked of another actor of the app.
    other_actors: BucketWork,
    /// What a second read then cost.
    warm: BucketWork,
}

fn minus(now: BucketWork, was: BucketWork) -> BucketWork {
    BucketWork {
        gets: now.gets - was.gets,
        bytes_read: now.bytes_read - was.bytes_read,
        lists: now.lists - was.lists,
        puts: now.puts - was.puts,
        bytes_written: now.bytes_written - was.bytes_written,
        deletes: now.deletes - was.deletes,
    }
}

/// What slow-drive charges for this work: a durable write is a trip to the bucket that confirms, under a fence at the
/// reply, and a cold read goes at its worst rate.
fn on_slow_drive(work: BucketWork) -> u64 {
    work.puts * SLOW_DRIVE_WRITE_MS + work.bytes_read * 1_000 / SLOW_DRIVE_READ_BYTES_PER_S
}

fn on_slow_network(work: BucketWork) -> u64 {
    work.trips() * SLOW_NETWORK_TRIP_MS
}

const ORDER: &str = "order-1";

/// Builds the fixture, lets it go cold with its holder's disk gone, so nothing is left to it but the bucket, and reads it
/// from another node, twice.
fn cold_read(seed: u64, sizes: Sizes) -> Done<Cold> {
    let mut run = Run::start(seed, IDLE_MS)?;
    let mut last = run.moved(1, ORDER, "Hold", vec![])?;
    for line in 0..sizes.lines {
        let input = vec![("part".to_owned(), Value::Text(format!("line-{line:06}")))];
        last = run.moved(1, ORDER, "AddLine", input)?;
    }
    for _ in 0..sizes.notes {
        last = run.moved(1, ORDER, "Note", vec![])?;
    }
    // The same tail on every size: this many notes past where a read of the log's end starts.
    let every = LOG_TAIL_COMMITS.value().0;
    while last.checked_rem(every) != Some(5) {
        last = run.moved(1, ORDER, "Note", vec![])?;
    }
    for other in 0..sizes.others {
        let actor = format!("other-{other:05}");
        run.moved(1, &actor, "Hold", vec![])?;
        run.moved(1, &actor, "Note", vec![])?;
    }
    run.pass(4 * IDLE_MS)?;
    if !run.heard.unloaded.contains(ORDER) {
        return Err(format!("{ORDER} did not unload, so nothing is measured"));
    }
    let holder = *run.heard.held_on.get(ORDER).ok_or("nothing ever held it")?;
    run.sim.apply(Step::LoseNode(holder), &mut run.heard).map_err(said)?;
    run.pass(PAST_ANY_LEASE_MS)?;
    let asking = NODES.into_iter().find(|node| *node != holder).ok_or("no node is left")?;
    let own_prefix = Sim::<Orders>::bucket_prefix(ORDER);
    let others_prefix = Sim::<Orders>::bucket_prefix("other-");
    let others_prefix = others_prefix.trim_end_matches('/').to_owned();
    let before = (run.work_total(), run.work_under(&own_prefix), run.work_under(&others_prefix));
    run.heard.held_on.remove(ORDER);
    run.read(asking, ORDER)?;
    let own = minus(run.work_under(&own_prefix), before.1);
    let all = minus(run.work_total(), before.0);
    let other_actors = minus(run.work_under(&others_prefix), before.2);
    let held_on = *run.heard.held_on.get(ORDER).ok_or("a read of a cold actor restored nothing")?;
    let start = {
        let world = run.sim.world();
        let nodes = world.nodes();
        let holding = nodes.iter().find(|one| one.id() == held_on).ok_or("its holder is gone")?;
        holding.read_by_start(ORDER).ok_or("its start did not end ready")?
    };
    let elsewhere = minus(all, own);
    let before_warm = run.work_total();
    run.read(asking, ORDER)?;
    let warm = minus(run.work_total(), before_warm);
    Ok(Cold {
        start,
        own,
        elsewhere,
        other_actors,
        warm,
    })
}

/// What the cluster did over one idle stretch.
#[derive(Clone, Copy, Debug, Default)]
struct Idle {
    /// What the bucket was asked of the actors' own keys.
    actors: BucketWork,
    /// What it was asked of anything else: leases, the timers' scan.
    nodes: BucketWork,
    /// Runs on the actors.
    runs: u64,
    frames: u64,
    disk_reads: u64,
}

/// `count` actors, each with a timer due far off, then an idle stretch. With `unloaded`, each has gone first.
fn idle_stretch(seed: u64, count: u64, unloaded: bool) -> Done<Idle> {
    let idle_ms = if unloaded { IDLE_MS } else { 10 * STRETCH_MS };
    let mut run = Run::start(seed, idle_ms)?;
    let actors: Vec<String> = (0..count).map(|one| format!("idle-{one:05}")).collect();
    for (at, actor) in actors.iter().enumerate() {
        let from = NODES[at % NODES.len()];
        run.moved(from, actor, "Hold", vec![])?;
        run.moved(from, actor, "Note", vec![])?;
    }
    run.pass(4 * IDLE_MS)?;
    for actor in &actors {
        if unloaded != run.heard.unloaded.contains(actor) {
            return Err(format!("{actor} was to be unloaded {unloaded} and has not gone that way"));
        }
    }
    if unloaded {
        let world = run.sim.world();
        for node in world.nodes() {
            let holding: Vec<String> = node.actors().into_iter().filter(|actor| actors.contains(actor)).collect();
            if !holding.is_empty() {
                return Err(format!("node {} still has a place for {holding:?} once they have unloaded", node.id()));
            }
        }
    }
    let prefix = Sim::<Orders>::bucket_prefix("idle-");
    let prefix = prefix.trim_end_matches('/').to_owned();
    let (actors_before, all_before) = (run.work_under(&prefix), run.work_total());
    let (runs_before, frames_before): (u64, u64) = (run.heard.runs.values().sum(), run.heard.frames);
    let disk_before: u64 = NODES.iter().map(|node| run.disk_reads(*node)).sum();
    run.pass(STRETCH_MS)?;
    let actors_work = minus(run.work_under(&prefix), actors_before);
    let all = minus(run.work_total(), all_before);
    let disk: u64 = NODES.iter().map(|node| run.disk_reads(*node)).sum();
    let runs: u64 = run.heard.runs.values().sum();
    Ok(Idle {
        actors: actors_work,
        nodes: minus(all, actors_work),
        runs: runs - runs_before,
        frames: run.heard.frames - frames_before,
        disk_reads: disk - disk_before,
    })
}

/// One timer falls due among many actors with nothing due: it fires once, found by the runtime's timers alone, and no
/// other actor is read or run.
fn one_due_among_many(seed: u64, others: u64, broken: &mut Vec<String>) -> Done<()> {
    let mut run = Run::start(seed, IDLE_MS)?;
    let actors: Vec<String> = (0..others).map(|one| format!("idle-{one:05}")).collect();
    for actor in &actors {
        run.moved(1, actor, "Hold", vec![])?;
    }
    run.moved(1, "due-1", "Soon", vec![])?;
    run.pass(4 * IDLE_MS)?;
    if !run.heard.unloaded.contains("due-1") {
        return Err("the actor due soon did not unload, so nothing is measured".to_owned());
    }
    let prefix = Sim::<Orders>::bucket_prefix("idle-");
    let prefix = prefix.trim_end_matches('/').to_owned();
    let before = run.work_under(&prefix);
    let runs_before = run.heard.runs.clone();
    run.pass(STRETCH_MS)?;
    let read = minus(run.work_under(&prefix), before);
    if read.trips() != 0 {
        broken.push(format!(
            "S-CLUSTER-06: seed {seed}: finding one due actor asked the bucket of the others' keys: {read:?}"
        ));
    }
    for actor in &actors {
        if run.heard.runs.get(actor) != runs_before.get(actor) {
            broken.push(format!("S-CLUSTER-06: seed {seed}: {actor} had nothing due and ran"));
        }
    }
    if run.heard.fires.get("due-1").copied().unwrap_or(0) == 0 {
        broken.push(format!("S-CLUSTER-06: seed {seed}: the due actor's timer did not fire with nothing else asking"));
    }
    Ok(())
}

// ---- Memory ----

/// The bytes the allocator has given out and not had back.
static LIVE: AtomicU64 = AtomicU64::new(0);

struct Counting;

// SAFETY: every call goes straight to the system's allocator, and only a count is added.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LIVE.fetch_add(layout.size() as u64, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size() as u64, Ordering::Relaxed);
        unsafe { System.dealloc(at, layout) }
    }
    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        LIVE.fetch_sub(layout.size() as u64, Ordering::Relaxed);
        LIVE.fetch_add(size as u64, Ordering::Relaxed);
        unsafe { System.realloc(at, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn live() -> u64 {
    LIVE.load(Ordering::Relaxed)
}

/// The seam's rows in memory, and the host's way of running a machine, with nothing else stood in for.
#[derive(Default)]
struct Rows {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    now_ms: u64,
}

impl Txn for Rows {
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
        let from = prefix.max(start).to_vec();
        let under = self.rows.range(from..).take_while(|(key, _)| key.starts_with(prefix));
        Ok(under.take(most).map(|(key, value)| (key.clone(), value.clone())).collect())
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) {}
    fn set_timer(&mut self, _name: &str, _deadline: u64, _payload: &[u8], _retries: u32) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _name: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

/// What one machine, as a node makes it for an actor of an app it holds, still holds once it has run these moves and is
/// about to be dropped.
fn kept_after(held: &HeldBundle, lines: u64) -> Done<u64> {
    let running = mint_running("t00000000000000000000000000000001-a00000000000000000000000000000001-order-1")
        .map_err(|why| format!("{why:?}"))?;
    let mut rows = Rows::default();
    let mut machine = PlatformMachine::default();
    machine.runs_in(Ok(running.clone())).map_err(|why| why.0)?;
    machine.serves(Some(held));
    machine.start(&mut rows).map_err(|why| why.0)?;
    machine.recovered(Some(&running), &mut rows).map_err(|why| why.word().to_owned())?;
    let asked = |action: &str, key: String, input: Vec<(String, Value)>| MoveRequest {
        action: name(action),
        record: OpaqueId::new(ORDER.to_owned()),
        input,
        principal: the_agent(),
        key,
        trace_context: vec![],
        platform_positions: vec![],
    };
    let mut moves = vec![asked("Hold", "first".to_owned(), vec![])];
    for line in 0..lines {
        let input = vec![("part".to_owned(), Value::Text(format!("line-{line:06}")))];
        moves.push(asked("AddLine", format!("line-{line}"), input));
    }
    for one in moves {
        let body = one.to_bytes().map_err(|why| format!("{why:?}"))?;
        machine.handle(&body, &mut rows).map_err(|why| why.0)?;
    }
    let read = ReadRequest {
        record: name("Order"),
        id: OpaqueId::new(ORDER.to_owned()),
        principal: the_agent(),
    };
    let body = read.to_bytes().map_err(|why| format!("{why:?}"))?;
    machine.handle(&body, &mut rows).map_err(|why| why.0)?;
    let held_before = live();
    drop(machine);
    Ok(held_before.saturating_sub(live()))
}

/// A machine keeps none of what it touched from one move to the next, and shares its app's bundle with the others on its
/// node, so a node holds that once (B-06, B-07).
fn memory(broken: &mut Vec<String>) -> Done<()> {
    let before = live();
    let serving = Serving {
        bundle: BUNDLE.to_owned(),
        control_position: 1,
    };
    let held = HeldBundle::of(app(), serving);
    let bundle_bytes = live().saturating_sub(before);
    let few = kept_after(&held, 2)?;
    let many = kept_after(&held, 200)?;
    println!("memory: a node holds the app's bundle in {bundle_bytes} bytes; a loaded machine keeps {few} bytes after 3 moves and {many} after 201");
    if many > few {
        broken.push(format!(
            "B-07: a machine keeps {many} bytes after 201 moves and {few} after 3, so what it keeps grows with the records it touched"
        ));
    }
    Ok(())
}

// ---- What decides ----

/// Whether the second number is within what the digits of a position or a time allow of the first.
const fn about_the_same(first: u64, second: u64) -> bool {
    second <= first + first / TAIL_BYTES_WITHIN
}

fn starts(seed: u64, broken: &mut Vec<String>) -> Done<()> {
    let base = cold_read(seed, Sizes::base())?;
    let more_others = cold_read(
        seed,
        Sizes {
            others: OTHERS * TIMES,
            ..Sizes::base()
        },
    )?;
    let more_lines = cold_read(
        seed,
        Sizes {
            lines: LINES * TIMES,
            ..Sizes::base()
        },
    )?;
    let more_notes = cold_read(
        seed,
        Sizes {
            notes: NOTES * TIMES,
            ..Sizes::base()
        },
    )?;
    let tail_most = LOG_TAIL_COMMITS.value().0 + 1;
    for (what, cold) in [
        ("base", base),
        ("ten times the app's other actors", more_others),
        ("ten times its lines", more_lines),
        ("ten times its history", more_notes),
    ] {
        let first_read = on_slow_drive(cold.own);
        println!(
            "start, seed {seed}, {what}: read {} rows and {} bytes through its transaction; restore and first snapshot \
             shown apart: {:?}; elsewhere {:?}; slow drive {first_read} ms, slow network {} ms; a warm read {:?}, slow \
             drive {} ms, slow network {} ms",
            cold.start.rows,
            cold.start.bytes,
            cold.own,
            cold.elsewhere,
            on_slow_network(cold.own.and(cold.elsewhere)),
            cold.warm,
            on_slow_drive(cold.warm),
            on_slow_network(cold.warm),
        );
        if cold.start.rows > tail_most {
            broken.push(format!(
                "S-CLUSTER-06: seed {seed}, {what}: a start read {} rows, and it reads at most {tail_most} of its log",
                cold.start.rows
            ));
        }
        if !about_the_same(base.start.bytes, cold.start.bytes) || cold.start.rows > base.start.rows {
            broken.push(format!(
                "S-CLUSTER-06, B-06: seed {seed}: with {what} a start read {} rows and {} bytes, against {} and {}",
                cold.start.rows, cold.start.bytes, base.start.rows, base.start.bytes
            ));
        }
        if cold.other_actors.trips() != 0 {
            broken.push(format!(
                "S-CLUSTER-06: seed {seed}, {what}: a start asked the bucket of another actor's keys: {:?}",
                cold.other_actors
            ));
        }
        if first_read > FIRST_READ_BUDGET_MS {
            broken.push(format!(
                "B-06: seed {seed}, {what}: a cold first read costs {first_read} ms on the slow drive, past {FIRST_READ_BUDGET_MS} ms"
            ));
        }
        if first_read > START_BUDGET_MS {
            broken.push(format!(
                "B-06: seed {seed}, {what}: a start costs {first_read} ms on the slow drive, past {START_BUDGET_MS} ms"
            ));
        }
        if on_slow_drive(cold.warm) > FIRST_READ_BUDGET_MS {
            broken.push(format!(
                "B-06: seed {seed}, {what}: a warm read costs {} ms on the slow drive, past {FIRST_READ_BUDGET_MS} ms",
                on_slow_drive(cold.warm)
            ));
        }
    }
    if more_others.own.trips() > base.own.trips() || more_others.own.bytes_read > base.own.bytes_read {
        broken.push(format!(
            "B-06: seed {seed}: with ten times the app's other actors a start asked the bucket {:?}, against {:?}",
            more_others.own, base.own
        ));
    }
    Ok(())
}

fn idling(seed: u64, broken: &mut Vec<String>) -> Done<()> {
    for unloaded in [true, false] {
        let how = if unloaded { "unloaded" } else { "loaded" };
        let few = idle_stretch(seed, OTHERS, unloaded)?;
        let many = idle_stretch(seed, OTHERS * TIMES, unloaded)?;
        println!("idle, seed {seed}, {OTHERS} actors {how}: {few:?}");
        println!("idle, seed {seed}, {} actors {how}: {many:?}", OTHERS * TIMES);
        for (count, idle) in [(OTHERS, few), (OTHERS * TIMES, many)] {
            if idle.actors.trips() != 0 || idle.runs != 0 {
                broken.push(format!(
                    "B-07, S-CLUSTER-06: seed {seed}: {count} idle actors {how} caused {} runs and asked the bucket {:?} of their own keys",
                    idle.runs, idle.actors
                ));
            }
            if idle.disk_reads != 0 {
                broken.push(format!(
                    "S-CLUSTER-06: seed {seed}: {count} idle actors {how} caused {} disk reads, and an idle actor reads no record, loaded or not",
                    idle.disk_reads
                ));
            }
        }
        if many.nodes.trips() > few.nodes.trips() || many.frames > few.frames {
            broken.push(format!(
                "B-07: seed {seed}: an idle cluster's work grew with its actors: {few:?} and then {many:?}"
            ));
        }
    }
    Ok(())
}

fn check(broken: &mut Vec<String>) -> Done<()> {
    println!(
        "the stated idle period is {} ms, and a start reads at most {} commits of its log",
        ACTOR_IDLE_PERIOD.value().0,
        LOG_TAIL_COMMITS.value().0
    );
    memory(broken)?;
    for seed in SEEDS {
        starts(seed, broken)?;
        idling(seed, broken)?;
        one_due_among_many(seed, OTHERS * TIMES, broken)?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    if let Err(why) = check(&mut broken) {
        println!("start-read-idle: could not measure: {why}");
        return ExitCode::from(2);
    }
    for line in &broken {
        println!("broken: {line}");
    }
    if broken.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
