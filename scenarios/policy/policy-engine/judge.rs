//! What the scenarios here share: how a move must end, the real machine as a host makes one, and a judge that
//! holds every answer and every commit row to what was asked, on every transition, whatever the faults do.
//!
//! A scenario states what each move must end as, and that is the whole of what it knows of policy. The
//! decision comes from the real machine under its real door, through the simulator. A seed first walks its
//! moves with no fault drawn, so every one is answered at least once, and then draws them again under faults.
use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;

use temper_ir::kinds::principal::Principal;
use temper_ir::values::Name;
use temper_kernel::commit::{CommitRecord, MoveMachine, MoveReply, MoveRequest, RefusedFor};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};
use temper_sim::{Event, Failure, FaultKind, NodeView, Options, Request, Scenario, Schedule, Sim, World};

use crate::Ending;
use crate::workload::ending;

/// Past the longest lease a seed can draw.
const PAST_ANY_LEASE_MS: u64 = 25_000;
/// How long after its arming a scenario's fire comes due.
const FIRE_AFTER_MS: u64 = 2_000;
/// How many times a fire that could not run may run again.
const FIRE_RETRIES: u32 = 8;
/// What a scenario's request to arm a fire starts with. No move's form does.
const ARM: &[u8] = b"arm/";
/// How many fires a seed arms under faults, after its script's.
const FIRES_UNDER_FAULTS: usize = 16;
/// How many more times a move is asked after the faults end, each once what stopped it has been replaced, before
/// it counts as never answered.
const TRIES_ONCE_SETTLED: usize = 4;

/// How a move must end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    Applied,
    /// Policy decided, and it did not permit.
    PolicyRefused,
    /// Policy could not decide.
    EngineError,
    Undeclared,
    /// The action's closed schema refused the input.
    BadInput,
}

impl Ends {
    fn holds_for_refusal(self, reason: &RefusedFor) -> bool {
        match self {
            Self::Applied => false,
            Self::PolicyRefused => matches!(reason, RefusedFor::PolicyRefused { .. }),
            Self::EngineError => matches!(reason, RefusedFor::EngineError { .. }),
            Self::Undeclared => matches!(reason, RefusedFor::UndeclaredAction { .. }),
            Self::BadInput => matches!(reason, RefusedFor::BadInput { .. }),
        }
    }

    fn holds_for(self, reply: &MoveReply) -> bool {
        match reply {
            MoveReply::Applied { .. } => self == Self::Applied,
            MoveReply::Refused { reason } => self.holds_for_refusal(reason),
        }
    }

    /// A kernel move's ending is in its commit row, since no caller hears it.
    fn holds_for_row(self, commit: &CommitRecord) -> bool {
        match &commit.refused {
            None => self == Self::Applied && !commit.written.is_empty(),
            Some(reason) => self.holds_for_refusal(reason) && commit.written.is_empty(),
        }
    }
}

/// One move a scenario asks, and how it must end.
#[derive(Clone, Debug)]
pub struct Asked {
    pub actor: String,
    pub request: MoveRequest,
    pub ends: Ends,
}

impl Asked {
    /// How a failure names this, with no value of its input.
    fn said(&self) -> String {
        format!(
            "{} moving {} on {} must end as {:?}",
            self.request.principal.id().as_str(),
            self.request.action.as_str(),
            self.actor,
            self.ends
        )
    }
}

/// What makes an app's machine.
pub trait Makes: Send + 'static {
    fn machine() -> MoveMachine;
}

/// The real machine as a host makes one, by `Default`. Beside the moves it takes one request of a scenario's
/// own, to set a timer through the seam whose payload is a move. Its fire is the real one, and the machine runs
/// it as it runs any.
#[derive(Debug)]
pub struct Served<F> {
    machine: MoveMachine,
    app: PhantomData<F>,
}

impl<F: Makes> Default for Served<F> {
    fn default() -> Self {
        Self {
            machine: F::machine(),
            app: PhantomData,
        }
    }
}

impl<F: Makes> ActorMachine for Served<F> {
    fn start(&mut self, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.machine.start(txn)
    }
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let Some(armed) = request.strip_prefix(ARM) else {
            return self.machine.handle(request, txn);
        };
        let Some(end) = armed.iter().position(|byte| *byte == b'/') else {
            return Err(MachineError("a fire has a name".to_owned()));
        };
        let (timer, payload) = armed.split_at(end);
        let timer = std::str::from_utf8(timer).map_err(|_| MachineError("a fire's name is text".to_owned()))?;
        let due = txn.now().saturating_add(FIRE_AFTER_MS);
        txn.set_timer(timer, due, &payload[1..], FIRE_RETRIES)?;
        Ok(Vec::new())
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.machine.on_timer(timer, txn)
    }
}

/// What a seed draws under faults.
pub trait Work {
    fn draw(&mut self, rng: &mut Schedule) -> Option<Drawn>;
}

/// One draw: a move, or a fire of one.
#[derive(Clone, Debug)]
pub enum Drawn {
    Move(Asked),
    Fire { timer: String, asked: Asked },
}

/// Moves drawn from a list, each as likely as its place on the list.
#[derive(Debug)]
pub struct FromList(pub Vec<Asked>);
impl Work for FromList {
    fn draw(&mut self, rng: &mut Schedule) -> Option<Drawn> {
        let index = rng.choose(self.0.len());
        self.0.get(index).cloned().map(Drawn::Move)
    }
}

/// How a request's body reads back: what it must end as, and how to say so.
#[derive(Clone, Debug)]
struct Registered {
    ends: Ends,
    said: String,
}

/// The rules every run here is held to.
#[derive(Debug)]
pub struct Judge<W> {
    work: W,
    /// What each actor's request bodies must end as.
    asked: BTreeMap<String, BTreeMap<Vec<u8>, Registered>>,
    /// Each move a request or a fire may commit: asked, and meant to apply.
    may_commit: BTreeSet<(String, Name, Principal)>,
    /// The logs that may have changed since they were read.
    unread: BTreeSet<(u64, String)>,
    reply: Option<Vec<u8>>,
    not_answered: Option<String>,
    /// Which node's turn it is to call.
    calls: usize,
    /// How many fires each actor's answered arming asked.
    fires_answered: BTreeMap<String, usize>,
}

impl<W> Judge<W> {
    pub fn new(work: W) -> Self {
        Self {
            work,
            asked: BTreeMap::new(),
            may_commit: BTreeSet::new(),
            unread: BTreeSet::new(),
            reply: None,
            not_answered: None,
            calls: 0,
            fires_answered: BTreeMap::new(),
        }
    }

    fn body_of(asked: &Asked) -> Result<Vec<u8>, String> {
        asked
            .request
            .to_bytes()
            .map_err(|why| format!("{} has no form: {why:?}", asked.said()))
    }

    fn expect(&mut self, asked: &Asked) {
        if asked.ends == Ends::Applied {
            let (action, principal) = (&asked.request.action, &asked.request.principal);
            self.may_commit
                .insert((asked.actor.clone(), action.clone(), principal.clone()));
        }
    }

    /// Notes how this move must end, and gives the body that asks it.
    fn register(&mut self, asked: &Asked) -> Result<Vec<u8>, String> {
        let body = Self::body_of(asked)?;
        self.expect(asked);
        let registered = Registered {
            ends: asked.ends,
            said: asked.said(),
        };
        let bodies = self.asked.entry(asked.actor.clone()).or_default();
        bodies.insert(body.clone(), registered);
        Ok(body)
    }

    /// The body that arms a fire of this move. A fire's ending is read from its commit row.
    fn arm(&mut self, timer: &str, asked: &Asked) -> Result<Vec<u8>, String> {
        let payload = Self::body_of(asked)?;
        self.expect(asked);
        let mut body = ARM.to_vec();
        body.extend_from_slice(timer.as_bytes());
        body.push(b'/');
        body.extend_from_slice(&payload);
        Ok(body)
    }
}

impl<W: Work> Scenario for Judge<W> {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let drawn = self.work.draw(rng)?;
        let (actor, body) = match &drawn {
            Drawn::Move(asked) => (&asked.actor, self.register(asked)),
            Drawn::Fire { timer, asked } => (&asked.actor, self.arm(timer, asked)),
        };
        // A body with no form fails its scenario's script long before this, so a draw of one is no request.
        Some(Request {
            actor: actor.clone(),
            body: body.ok()?,
        })
    }

    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { actor, body, reply, .. } => {
                self.reply = Some(reply.clone());
                if body.starts_with(ARM) {
                    *self.fires_answered.entry(actor.clone()).or_default() += 1;
                    return Ok(());
                }
                let Some(asked) = self.asked.get(actor).and_then(|bodies| bodies.get(body)) else {
                    return Ok(());
                };
                let answered = MoveReply::from_bytes(reply).map_err(|why| format!("{}: {why:?}", asked.said))?;
                if !asked.ends.holds_for(&answered) {
                    return Err(format!("{}, and it answered {answered:?}", asked.said));
                }
            }
            Event::NotAnswered { error, .. } => self.not_answered = Some(error.clone()),
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            _ => {}
        }
        Ok(())
    }

    /// A move that policy does not let through is in no log, on any node, at any moment.
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if !self.unread.contains(&(node.id(), actor.clone())) {
                continue;
            }
            let Some(rows) = node.rows(&actor, LOG_PREFIX)? else {
                continue;
            };
            self.unread.remove(&(node.id(), actor.clone()));
            for (_, row) in rows {
                let commit = CommitRecord::from_row(&row)
                    .map_err(|why| format!("{actor} on node {}: a row of its log does not read: {why:?}", node.id()))?;
                let key = (actor.clone(), commit.action.clone(), commit.principal.clone());
                if commit.refused.is_none() && !self.may_commit.contains(&key) {
                    return Err(format!(
                        "{actor} on node {}: {} by {} is in its log at {}, and nothing that policy lets through asked it",
                        node.id(),
                        commit.action.as_str(),
                        commit.principal.id().as_str(),
                        commit.position
                    ));
                }
            }
        }
        Ok(())
    }
}

/// A run's script stopped on this.
pub fn stopped<M: ActorMachine + Default + Send + 'static>(sim: &Sim<M>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

/// Sends one body and waits for its answer, with no fault drawn. The judge hears the answer on the way.
fn answer_to<M: ActorMachine + Default + Send + 'static, W: Work>(
    sim: &mut Sim<M>,
    judge: &mut Judge<W>,
    seed: u64,
    (actor, body, said): (&str, &[u8], &str),
) -> Result<(), Failure> {
    judge.reply = None;
    judge.not_answered = None;
    let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
    let from = up.get(judge.calls % up.len().max(1)).copied().unwrap_or(1);
    judge.calls += 1;
    sim.send(from, actor, body, judge)?;
    sim.drive(judge, |_| true, |_| false)?;
    if judge.reply.is_none() && judge.not_answered.is_none() {
        sim.pass(PAST_ANY_LEASE_MS, &up, judge)?;
    }
    if judge.reply.is_some() {
        return Ok(());
    }
    let told = judge.not_answered.take().unwrap_or_else(|| "nothing".to_owned());
    Err(stopped(sim, seed, format!("{said}, and it was told {told}")))
}

/// Asks one move, with no fault drawn, and holds its answer to how it must end.
pub fn ask<M: ActorMachine + Default + Send + 'static, W: Work>(
    sim: &mut Sim<M>,
    judge: &mut Judge<W>,
    seed: u64,
    asked: &Asked,
) -> Result<(), Failure> {
    let body = judge.register(asked).map_err(|why| stopped(sim, seed, why))?;
    answer_to(sim, judge, seed, (&asked.actor, &body, &asked.said()))
}

/// Asks one move once a run's faults have ended, with time for what they left behind to settle: a node on its way
/// out tells its caller so, and that says nothing about the move. Its answer, when it comes, is judged.
pub fn ask_once_settled<M: ActorMachine + Default + Send + 'static, W: Work>(
    sim: &mut Sim<M>,
    judge: &mut Judge<W>,
    seed: u64,
    asked: &Asked,
) -> Result<(), Failure> {
    let body = judge.register(asked).map_err(|why| stopped(sim, seed, why))?;
    let said = asked.said();
    let mut last = answer_to(sim, judge, seed, (&asked.actor, &body, &said));
    for _ in 0..TRIES_ONCE_SETTLED {
        if last.is_ok() {
            break;
        }
        sim.quiet(judge)?;
        last = answer_to(sim, judge, seed, (&asked.actor, &body, &said));
    }
    last
}

/// Sets a fire of this move going, with no fault drawn.
pub fn arm_fire<M: ActorMachine + Default + Send + 'static, W: Work>(
    sim: &mut Sim<M>,
    judge: &mut Judge<W>,
    seed: u64,
    timer: &str,
    asked: &Asked,
) -> Result<(), Failure> {
    let body = judge.arm(timer, asked).map_err(|why| stopped(sim, seed, why))?;
    answer_to(sim, judge, seed, (&asked.actor, &body, &asked.said()))
}

/// This actor's log as this node has it now. A script reads it when no handler is open.
pub fn log_on<M: ActorMachine + Default + Send + 'static>(
    sim: &Sim<M>,
    seed: u64,
    node: u64,
    actor: &str,
) -> Result<Vec<CommitRecord>, Failure> {
    let world = sim.world();
    let nodes = world.nodes();
    let view = nodes.iter().find(|view| view.id() == node);
    let Some(Ok(Some(rows))) = view.map(|view| view.rows(actor, LOG_PREFIX)) else {
        return Err(stopped(sim, seed, format!("node {node} has no log of {actor} to read")));
    };
    let read = rows.iter().map(|(_, row)| {
        CommitRecord::from_row(row).map_err(|why| stopped(sim, seed, format!("{actor}'s log does not read: {why:?}")))
    });
    read.collect()
}

/// A seed's shuffle of a walk.
pub fn shuffled<T>(mut items: Vec<T>, rng: &mut Schedule) -> Vec<T> {
    for at in (1..items.len()).rev() {
        items.swap(at, rng.choose(at + 1));
    }
    items
}

/// A seed's run: these records made, each of these moves asked once with no fault drawn, in the seed's order,
/// then this much of the seed's faults with these moves drawn again, each held to how it must end. So every
/// answer and every commit row is judged, in calm and under faults.
pub fn run_moves<F: Makes>(seed: u64, options: Options, opens: &[Asked], moves: Vec<Asked>, walk: &[Asked]) -> Ending {
    let mut judge = Judge::new(FromList(moves));
    let mut sim = match Sim::<Served<F>>::start(seed, options, &mut judge) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let script = |sim: &mut Sim<Served<F>>, judge: &mut Judge<FromList>| -> Result<(), Failure> {
        for asked in opens.iter().chain(walk) {
            ask(sim, judge, seed, asked)?;
        }
        Ok(())
    };
    let went = script(&mut sim, &mut judge).and_then(|()| sim.run(&mut judge));
    ending(&sim, went.err(), Ok(()))
}

/// What a fire must become. Each actor here has one move armed on it, so its log can say.
#[derive(Clone, Debug)]
pub struct Fires {
    pub opens: Vec<Asked>,
    pub fires: Vec<Asked>,
    /// Moves of the same app asked by a caller, each its own actor's, whose answers are judged as any.
    pub asked: Vec<Asked>,
    /// A move nothing lets through, which writes nothing, and brings an actor back to be read.
    pub looks: fn(&str) -> Asked,
}

/// A fire's seed's faults: those the runtime keeps its timer facts under, on one node, where it does.
pub fn fires_options() -> Options {
    Options {
        nodes: vec![1],
        faults: vec![
            FaultKind::CrashRestart,
            FaultKind::StalledHolder,
            FaultKind::StoreReplyLost,
            FaultKind::MessageLost,
            FaultKind::ClockSkew,
        ],
        steps: 3_000,
        ..Options::default()
    }
}

/// Fires drawn under faults, each under a timer of its own, and moves between them.
#[derive(Debug)]
struct DrawnFires {
    fires: Vec<Asked>,
    asked: Vec<Asked>,
    armed: usize,
}
impl Work for DrawnFires {
    fn draw(&mut self, rng: &mut Schedule) -> Option<Drawn> {
        if self.armed < FIRES_UNDER_FAULTS && rng.choose(2) == 0 {
            let asked = self.fires.get(rng.choose(self.fires.len()))?.clone();
            self.armed += 1;
            return Some(Drawn::Fire {
                timer: format!("drawn-{}", self.armed),
                asked,
            });
        }
        self.asked.get(rng.choose(self.asked.len())).cloned().map(Drawn::Move)
    }
}

/// Every commit row of a fired move on this actor ends as the move must, and there are as many as were armed.
fn fires_ended_as_they_must<M: ActorMachine + Default + Send + 'static>(
    sim: &Sim<M>,
    seed: u64,
    fire: &Asked,
    armed: usize,
) -> Result<(), Failure> {
    let log = log_on(sim, seed, 1, &fire.actor)?;
    let rows: Vec<&CommitRecord> = log.iter().filter(|row| row.action == fire.request.action).collect();
    if let Some(row) = rows.iter().find(|row| !fire.ends.holds_for_row(row)) {
        let said = format!(
            "{}, and its row at {} ended {:?}",
            fire.said(),
            row.position,
            row.refused
        );
        return Err(stopped(sim, seed, said));
    }
    if rows.len() < armed {
        let found = rows.len();
        let said = format!("{}, with {armed} fires armed, and its log holds {found}", fire.said());
        return Err(stopped(sim, seed, said));
    }
    Ok(())
}

/// A seed's run of fires: each armed with no fault drawn and run, then more under faults, and at the end every
/// fire armed has become what it must, in its actor's log.
pub fn run_fires<F: Makes>(seed: u64, plan: &Fires) -> Ending {
    let work = DrawnFires {
        fires: plan.fires.clone(),
        asked: plan.asked.clone(),
        armed: 0,
    };
    let mut judge = Judge::new(work);
    let mut sim = match Sim::<Served<F>>::start(seed, fires_options(), &mut judge) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let look = |sim: &mut Sim<Served<F>>, judge: &mut Judge<DrawnFires>| -> Result<(), Failure> {
        for fire in &plan.fires {
            ask_once_settled(sim, judge, seed, &(plan.looks)(&fire.actor))?;
            let armed = judge.fires_answered.get(&fire.actor).copied().unwrap_or(0);
            fires_ended_as_they_must(sim, seed, fire, armed)?;
        }
        Ok(())
    };
    let script = |sim: &mut Sim<Served<F>>, judge: &mut Judge<DrawnFires>| -> Result<(), Failure> {
        for asked in plan.opens.iter().chain(&plan.asked) {
            ask(sim, judge, seed, asked)?;
        }
        for (at, fire) in plan.fires.iter().enumerate() {
            arm_fire(sim, judge, seed, &format!("first-{at}"), fire)?;
        }
        sim.pass(2 * FIRE_AFTER_MS, &[1], judge)?;
        look(sim, judge)?;
        sim.run(judge)?;
        sim.quiet(judge)?;
        look(sim, judge)
    };
    let went = script(&mut sim, &mut judge);
    ending(&sim, went.err(), Ok(()))
}
