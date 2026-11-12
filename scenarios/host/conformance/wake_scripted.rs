//! What the wake scenarios share: a small real app whose actors set timers, the real machine serving it,
//! and a timer on an unloaded actor, with the scan that finds it due placed exactly, so that nothing else
//! has woken the actor first and what the wake meets is what the script set up. The entry's minute is
//! where a scan starts to see it, so a script comes up to that minute with every node's timers running
//! and then takes no timer step until its scan has done its work.
use crate::Ending;
use std::collections::{BTreeMap, BTreeSet};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::MakesMachine;
use temper_kernel::commit::{CommitRecord, MachineFrom, MoveReply, MoveRequest, MoveTable, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::ReadRequest;
use temper_sim::{Event, Failure, NodeView, Options, Scenario, Sim, Step, World};
use temper_step::TransitionTable;

pub const ACTOR: &str = "woken";
pub const IDLE_MS: u64 = 5_000;
/// Long past the actor's unloading, and long past what a script does before its scan.
pub const DUE_IN_MS: u64 = 5 * 60_000;
/// How long after its setting the next timer comes due.
pub const NEXT_DUE_IN_MS: u64 = 10 * 60_000;
pub const MINUTE_MS: u64 = 60_000;
/// Long past the scan, through later scans and their backoff.
pub const WATCHED_MS: u64 = 45 * MINUTE_MS;
/// How many small moves take a clock three leases ahead.
const CREEPS: u64 = 12;

const JOB: &str = "Job";
const SET: &str = "Set";
const SET_NEXT: &str = "SetNext";
/// What the timer fires, and what the next one fires.
pub const RAN: &str = "Ran";
pub const RAN_NEXT: &str = "RanNext";

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

fn action(called: &str, sources: Sources, effects: Vec<Effect>, follow_ons: Vec<FollowOn>) -> Action {
    Action {
        name: name(called),
        record: name(JOB),
        sources,
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects,
        follow_ons,
        published: false,
        sentence: None,
    }
}

fn arm(timer: &str) -> FollowOn {
    FollowOn::ArmTimer {
        timer: name(timer),
        input: Default::default(),
    }
}

fn timer(called: &str, after_ms: u64, fires: &str) -> Timer {
    Timer {
        name: name(called),
        record: name(JOB),
        when: TimerWhen::Wait {
            after: Expr::Literal(Value::Milliseconds(Int::from_i128(i128::from(after_ms)))),
        },
        fires: name(fires),
    }
}

/// The app: a job comes to be with its timer set, can have a next one set, and each timer's fire is a
/// move of its own. The first timer comes due this long after its setting.
fn app(due_ms: u64) -> App {
    let set_status = Effect::Set {
        on: Target::This,
        field: name("status"),
        value: Expr::Variant {
            name: name(SET),
            payload: None,
        },
    };
    let once_set = || Sources::Statuses([name(SET)].into_iter().collect());
    let actions = vec![
        action(SET, Sources::Absent, vec![set_status], vec![arm("t")]),
        action(SET_NEXT, once_set(), vec![], vec![arm("u")]),
        action(RAN, once_set(), vec![], vec![]),
        action(RAN_NEXT, once_set(), vec![], vec![]),
    ];
    let status = Field {
        name: name("status"),
        ty: Type::Sum([(name(SET), None)].into()),
        index: false,
        server_derived: false,
        personal_to: None,
        initial: None,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    };
    App {
        records: vec![Record {
            name: name(JOB),
            fields: vec![status],
            status: name("status"),
            status_sentences: Default::default(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![Statement {
                decision: Decision::Permit,
                who: Who::Caller(CallerKind::AgentForPerson),
                what: What::Moves {
                    record: RecordRef(name(JOB)),
                    actions: actions.iter().map(|action| ActionRef(action.name.clone())).collect(),
                },
                condition: None,
            }],
        },
        actions,
        rules: vec![],
        timers: vec![timer("t", due_ms, RAN), timer("u", NEXT_DUE_IN_MS, RAN_NEXT)],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

/// What these actors serve: that app's table, whose first timer comes due this long after its setting.
#[derive(Debug)]
pub struct JobsDueIn<const DUE_MS: u64>;
impl<const DUE_MS: u64> MoveTable for JobsDueIn<DUE_MS> {
    fn table() -> TransitionTable {
        TransitionTable::new(app(DUE_MS))
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-jobs".to_owned(),
            control_position: 1,
        }
    }
}

/// The real machine serving that app, as a host makes one.
pub type Jobs = MachineFrom<JobsDueIn<DUE_IN_MS>>;

fn the_agent() -> Principal {
    Principal::verified(
        CallerKind::AgentForPerson,
        OpaqueId::new("agent-1".to_owned()),
        Some(OpaqueId::new("person-1".to_owned())),
    )
}

fn move_of(called: &str, actor: &str) -> Vec<u8> {
    let request = MoveRequest {
        set: name(JOB),
        action: name(called),
        record: OpaqueId::new(actor.to_owned()),
        input: vec![],
        principal: the_agent(),
        key: format!("{called} of {actor}"),
        trace_context: vec![],
        platform_positions: vec![],
    };
    request.to_bytes().expect("a request of this app has a form")
}

/// The move that makes this actor's job and sets its timer.
pub fn setting(actor: &str) -> Vec<u8> {
    move_of(SET, actor)
}

/// The move that sets this actor's next timer.
pub fn setting_next(actor: &str) -> Vec<u8> {
    move_of(SET_NEXT, actor)
}

/// A read of this actor, which writes nothing, whether or not it holds a job.
pub fn read_of(actor: &str) -> Vec<u8> {
    let request = ReadRequest {
        record: name(JOB),
        id: OpaqueId::new(actor.to_owned()),
        principal: the_agent(),
    };
    request.to_bytes().expect("a read of this app has a form")
}

/// This answer says a move committed.
pub fn committed(body: &[u8], reply: &[u8]) -> bool {
    let a_move = MoveRequest::from_bytes(body).is_ok();
    a_move && matches!(MoveReply::from_bytes(reply), Ok(MoveReply::Applied { .. }))
}

/// How many fires of a timer this node's view of this actor's log holds, by the action it fires. A fire
/// is one commit, so this is how many runs the actor's history keeps.
pub fn runs_of(node: &NodeView<'_>, actor: &str, fires: &str) -> Result<usize, String> {
    let mut runs = 0;
    for (_, row) in node.rows(actor, LOG_PREFIX)?.unwrap_or_default() {
        let commit = CommitRecord::from_row(&row)
            .map_err(|why| format!("{actor} on node {}: a row of its log does not read: {why:?}", node.id()))?;
        if commit.action.as_str() == fires && commit.refused.is_none() {
            runs += 1;
        }
    }
    Ok(runs)
}

/// What a run came to, with what the scenario still has to assert.
pub fn ended<M: MakesMachine>(sim: &Sim<M>, last: Result<(), String>) -> Ending {
    match last {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(message) => Ending::failed(sim.trace_hash(), message),
    }
}

/// What a script can see of a wake and of what it woke.
#[derive(Default)]
pub struct Watch {
    pub answered: bool,
    pub unloaded_from: BTreeSet<u64>,
    /// From each node to each other, in the order they left.
    pub wakes: Vec<(u64, u64)>,
    pub connections_asked: Vec<(u64, u64)>,
    /// The nodes that restored the actor, in order.
    pub restored_on: Vec<u64>,
    pub fired_on: BTreeSet<u64>,
    pub stopped: BTreeSet<u64>,
    /// When each timer's first run showed.
    pub first_applied_ms: BTreeMap<&'static str, u64>,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { actor, body, reply, .. } if actor == ACTOR => {
                self.answered |= committed(body, reply);
            }
            Event::Unloaded { node, actor } if actor == ACTOR => {
                self.unloaded_from.insert(*node);
            }
            Event::WakeSent { from, to, actor, .. } if actor == ACTOR => self.wakes.push((*from, *to)),
            Event::ConnectionAsked { from, to } => self.connections_asked.push((*from, *to)),
            Event::Restored { node, actor, .. } if actor == ACTOR => self.restored_on.push(*node),
            Event::Stopped { node, .. } => {
                self.stopped.insert(*node);
            }
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        if runs_of(node, ACTOR, RAN)? > 0 {
            self.fired_on.insert(node.id());
        }
        Ok(())
    }
    /// However many copies of a wake arrive, no holder's history may hold a timer's run twice.
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        for node in world.nodes() {
            for (timer, fires) in [("t", RAN), ("u", RAN_NEXT)] {
                let runs = runs_of(&node, ACTOR, fires)?;
                if runs > 1 {
                    return Err(format!("node {} holds {runs} runs of timer {timer}", node.id()));
                }
                if runs == 1 {
                    self.first_applied_ms.entry(timer).or_insert_with(|| world.wall_ms());
                }
            }
        }
        Ok(())
    }
}
impl Watch {
    /// A wake left `from` for `to`, as a frame or by asking for a connection to send it on.
    pub fn reached_for(&self, from: u64, to: u64) -> bool {
        self.wakes.contains(&(from, to)) || self.connections_asked.contains(&(from, to))
    }
}

/// The actor's first request sets its timer on this node, which claims it. Returns the minute a scan
/// starts to see the timer's entry.
pub fn timer_set_on(owner: u64, seed: u64, checks: &mut Watch) -> Result<(Sim<Jobs>, u64), Failure> {
    let options = Options {
        faults: vec![],
        idle_ms: IDLE_MS,
        ..Options::default()
    };
    let mut sim = Sim::<Jobs>::start(seed, options, checks)?;
    let due = sim.world().wall_ms() + DUE_IN_MS;
    sim.send(owner, ACTOR, &setting(ACTOR), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok((sim, due / MINUTE_MS * MINUTE_MS))
}

/// This node reads the actor, which leaves it with a route to the actor's holder and a connection to it.
pub fn knows_the_way(sim: &mut Sim<Jobs>, node: u64, checks: &mut Watch) -> Result<(), Failure> {
    sim.send(node, ACTOR, &read_of(ACTOR), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(())
}

/// Time passes on these nodes until the actor's entry is one millisecond from due.
pub fn up_to_the_minute(sim: &mut Sim<Jobs>, minute: u64, nodes: &[u64], checks: &mut Watch) -> Result<(), Failure> {
    let now = sim.world().wall_ms();
    sim.pass(minute.saturating_sub(1).saturating_sub(now), nodes, checks)
}

/// The minute comes and this node scans, before any node's timer can.
pub fn scan_at_the_minute(sim: &mut Sim<Jobs>, node: u64, checks: &mut Watch) -> Result<(), Failure> {
    sim.apply(Step::Advance(1), checks)?;
    sim.apply(Step::Scan(node), checks)
}

/// Everything moves along but the frames on their way, so a wake a scan sent is still out.
pub fn frames_held_back(sim: &mut Sim<Jobs>, checks: &mut Watch) -> Result<(), Failure> {
    sim.drive(checks, |step| !matches!(step, Step::NetCarry(_)), |_| false)?;
    Ok(())
}

/// Node 2's clock creeps ahead, a little at each renewal, so it keeps its own lease and comes to read
/// node 1's as lapsed. Every node goes on serving.
pub fn node_2_creeps_past_node_1(sim: &mut Sim<Jobs>, checks: &mut Watch) -> Result<(), Failure> {
    let lease = sim.lease_ms();
    for creeps in 1..=CREEPS {
        sim.pass(lease / 3 + 1, &[1, 2, 3], checks)?;
        sim.apply(Step::ClockAhead(2, creeps * lease / 4), checks)?;
    }
    sim.pass(lease / 3 + 1, &[1, 2, 3], checks)
}
