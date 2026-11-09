//! `checks/83-start-read-idle` (S-CLUSTER-06, B-06, B-07): what a start, a read and an idle stretch cost, measured on
//! the real machine, on real nodes over the pinned runtime's real engine and its simulated bucket and disk.
use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;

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
use temper_kernel::start::StartRead;
use temper_sim::{BucketWork, Event, Failure, Options, Scenario, Sim, World};
use temper_step::TransitionTable;

const NODES: [u64; 3] = [1, 2, 3];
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
#[derive(Clone, Copy, Debug)]
struct Sizes {
    notes: u64,
    lines: u64,
    others: u64,
}

/// What a cold read of one order cost.
#[derive(Clone, Copy, Debug)]
struct Cold {
    start: StartRead,
    bucket_own: BucketWork,
    bucket_all: BucketWork,
    disk_reads_after_restore: u64,
}

/// Builds the fixture, lets it go cold and reads it.
fn cold_read(seed: u64, sizes: Sizes) -> Done<Cold> {
    const ORDER: &str = "order-1";
    let mut run = Run::start(seed, IDLE_MS)?;
    let mut last = run.moved(1, ORDER, "Hold", vec![])?;
    for line in 0..sizes.lines {
        let input = vec![("part".to_owned(), Value::Text(format!("line-{line:06}")))];
        last = run.moved(1, ORDER, "AddLine", input)?;
    }
    for _ in 0..sizes.notes {
        last = run.moved(1, ORDER, "Note", vec![])?;
    }
    // The same tail on every size: the last commits are this many notes past where a read of the log's end starts.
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
        return Err(format!("{ORDER} did not unload: nothing is measured"));
    }
    run.heard.restored_at.clear();
    let before_all = run.work_total();
    let before_own = run.work_under(&Sim::<Orders>::bucket_prefix(ORDER));
    run.read(2, ORDER)?;
    let held_on = *run.heard.held_on.get(ORDER).ok_or("the read restored nothing")?;
    let world = run.sim.world();
    let nodes = world.nodes();
    let holder = nodes.iter().find(|one| one.id() == held_on).ok_or("the holder is gone")?;
    let start = holder.read_by_start(ORDER).ok_or("its start did not end ready")?;
    let at_restore = run.heard.restored_at.get(&(held_on, ORDER.to_owned())).copied().unwrap_or_default();
    let disk_reads_after_restore = holder.disk_reads().saturating_sub(at_restore);
    drop(nodes);
    drop(world);
    let own = run.work_under(&Sim::<Orders>::bucket_prefix(ORDER));
    let all = run.work_total();
    let minus = |now: BucketWork, was: BucketWork| BucketWork {
        gets: now.gets - was.gets,
        bytes_read: now.bytes_read - was.bytes_read,
        lists: now.lists - was.lists,
        puts: now.puts - was.puts,
        bytes_written: now.bytes_written - was.bytes_written,
        deletes: now.deletes - was.deletes,
    };
    Ok(Cold {
        start,
        bucket_own: minus(own, before_own),
        bucket_all: minus(all, before_all),
        disk_reads_after_restore,
    })
}

fn main() -> ExitCode {
    println!("idle period {:?}, tail {:?}", ACTOR_IDLE_PERIOD.value(), LOG_TAIL_COMMITS.value());
    for (what, sizes) in [
        ("base", Sizes { notes: 100, lines: 10, others: 5 }),
        ("others x10", Sizes { notes: 100, lines: 10, others: 50 }),
        ("lines x10", Sizes { notes: 100, lines: 100, others: 5 }),
        ("notes x10", Sizes { notes: 1000, lines: 10, others: 5 }),
    ] {
        match cold_read(7, sizes) {
            Ok(cold) => println!("{what}: {cold:?}"),
            Err(why) => {
                println!("{what}: {why}");
                return ExitCode::from(2);
            }
        }
    }
    ExitCode::SUCCESS
}
