//! What the scenarios here share: an app the one loader takes from Quint's text, who calls it, and a judge that holds
//! every answer and every commit row to what each caller's move must end as, on every transition, whatever the faults
//! do. Each kind of caller walks every move once with no fault drawn, and then the seed draws them again under faults.
use std::collections::{BTreeMap, BTreeSet};

use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::values::{Name, OpaqueId};
use temper_kernel::MakesMachine;
use temper_kernel::commit::{CommitCause, CommitKey, CommitRecord, MoveReply, MoveRequest, RefusedFor};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::{Event, Failure, FaultKind, NodeView, Options, Request, Scenario, Schedule, Sim, Step, World};

use crate::Ending;

/// Past the longest lease a seed can draw.
const PAST_ANY_LEASE_MS: u64 = 25_000;
/// How long every node stays down, from before an armed move comes due to after.
const DOWN_MS: [u64; 2] = [500, 10_000];
/// Long past any due time here, through scans and their backoff, with nothing asking.
const WATCHED_MS: u64 = 8 * MINUTE_MS;
const MINUTE_MS: u64 = 60_000;
const STEPS_UNDER_FAULTS: usize = 2_500;
/// How many more runs with no faults a roll under way may take to finish.
const SETTLING_RUNS: usize = 5;
/// How many first moves a seed draws under faults, past its script's.
const DRAWN_ARMINGS: usize = 6;

/// A first move anyone may make, and one that arms `arm_soon`.
pub const OPEN: &str = "open";
pub const ARM: &str = "arm";
/// What the guards below stand for.
pub const CAPPED: &str = "capped";
pub const PERSON_OR_HELPER: &str = "person_or_helper";

pub const HELPER: &str = "helper";
pub const SERVICE: &str = "service";
pub const REVIEWER: &str = "reviewer";

/// One app a seed runs: the moves `capped` and `person_or_helper` read the caller's kind in their guards, as the
/// library says it may be read, and `arm` arms a timer that fires `capped` as whoever armed it.
pub const GUARDED: &str = r#"module note_record {
  import temper.* from "./temper"

  type NoteId = Id
  type Phase = | Standing
  type Row = { phase: Phase, moves: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Note", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "open", from: FirstMove },
    { name: "arm", from: FirstMove },
    { name: "capped", from: Statuses([Standing]) },
    { name: "person_or_helper", from: Statuses([Standing]) },
  ]
  pure val timers: List[TimerDecl] = [{ name: "soon", fires: "capped", when: WaitFor(seconds(2)) }]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Standing, moves: 0 }, follow: [] }
  pure def arm_guard(i: NoInput, c: Ctx): bool = true
  pure def arm_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Standing, moves: 0 },
    follow: [ArmTimer({ timer: "soon", input: DoCapped(Nothing) })],
  }
  pure def capped_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(agent_kind_is(c, "helper") or agent_kind_is(c, "service"), "Only a person's helper or a service moves this.")
  pure def capped_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, moves: t.moves + 1 }, follow: [] }
  pure def person_or_helper_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(is_person(c) or agent_kind_is(c, "helper"), "A person, or a person's helper, moves this.")
  pure def person_or_helper_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, moves: t.moves + 1 }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module notes {
  import temper.* from "./temper"
  import note_record as note_record

  pure val agent_kinds: List[str] = ["helper", "service", "reviewer"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Note", moves: ["open", "arm", "capped", "person_or_helper"] }), when: Always },
    { decide: Permit, who: CallerAgent, what: MovesOf({ record: "Note", moves: ["open", "arm", "capped", "person_or_helper"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
"#;

fn ceilings() -> Ceilings {
    Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    }
}

/// An app as the one loader reads it, with the generator's own marked part.
pub fn loaded(spec: &str) -> Result<App, String> {
    let spec = generate_marked_part(spec).map_err(|why| format!("the app has no marked part: {why:?}"))?;
    let file = BundleFile {
        path: "notes.qnt".to_owned(),
        text: spec,
    };
    let admitted = load(&[file], &ceilings()).map_err(|why| format!("the one loader refused the app: {why:?}"))?;
    Ok(admitted.ir)
}

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

fn opaque(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

/// The person behind every agent here.
fn ann() -> OpaqueId {
    opaque("ann")
}

/// Ann, in person.
pub fn person() -> Principal {
    Principal::verified(CallerKind::Person, ann(), None)
}

/// An agent acting for Ann, of a kind or of none.
pub fn agent(kind: Option<&str>) -> Principal {
    let id = opaque(&format!("agent-{}", kind.unwrap_or("of-no-kind")));
    Principal::verified_agent(id, ann(), kind.map(name))
}

/// An agent as whatever predates kinds builds one.
pub fn bare_agent() -> Principal {
    Principal::verified(CallerKind::AgentForPerson, opaque("agent-bare"), Some(ann()))
}

pub fn an_app() -> Principal {
    Principal::verified(CallerKind::App, opaque("another-app"), None)
}

pub fn the_platform() -> Principal {
    Principal::verified(CallerKind::Platform, opaque("platform"), None)
}

pub fn no_one() -> Principal {
    Principal::verified(CallerKind::Anonymous, opaque("anonymous"), None)
}

/// How a move must end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    Applied,
    /// A guard refused it.
    Guarded,
}

impl Ends {
    fn holds_for(self, reason: &RefusedFor) -> bool {
        match self {
            Self::Applied => false,
            Self::Guarded => matches!(reason, RefusedFor::Guard { .. }),
        }
    }

    fn says_of(self, reply: &MoveReply) -> bool {
        match reply {
            MoveReply::Applied { .. } | MoveReply::Replayed { .. } => self == Self::Applied,
            MoveReply::Refused { reason } => self.holds_for(reason),
        }
    }

    fn says_of_row(self, commit: &CommitRecord) -> bool {
        match &commit.refused {
            None => self == Self::Applied && !commit.written.is_empty(),
            Some(reason) => self.holds_for(reason) && commit.written.is_empty(),
        }
    }
}

/// One move a seed asks, and how it must end.
#[derive(Clone, Debug)]
pub struct Asked {
    pub action: String,
    pub actor: String,
    pub principal: Principal,
    pub ends: Ends,
}

impl Asked {
    pub fn new(action: &str, actor: &str, principal: &Principal, ends: Ends) -> Self {
        Self {
            action: action.to_owned(),
            actor: actor.to_owned(),
            principal: principal.clone(),
            ends,
        }
    }

    /// How a failure names this. It holds no input.
    fn said(&self) -> String {
        format!(
            "{:?} moving {} on {} must end as {:?}",
            self.principal, self.action, self.actor, self.ends
        )
    }

    fn request(&self, key: &str) -> MoveRequest {
        MoveRequest {
            action: name(&self.action),
            record: opaque(&self.actor),
            input: vec![],
            principal: self.principal.clone(),
            key: key.to_owned(),
            trace_context: vec![],
            platform_positions: vec![],
        }
    }
}

/// A timer `arm` set, which fires this move as whoever armed it, and how that must end.
#[derive(Clone, Debug)]
pub struct Armed {
    pub fired: Asked,
}

/// The rules every run here is held to.
#[derive(Debug, Default)]
pub struct Judge {
    /// What a seed draws under faults, as moves and as what gets armed.
    work: Vec<Asked>,
    /// What each request body must end as.
    asked: BTreeMap<(String, Vec<u8>), Asked>,
    /// What each actor may commit, each move with the principal it must carry.
    may_commit: BTreeSet<(String, String, Principal)>,
    /// What a timer on this actor must fire as, once its arming is answered.
    fires: BTreeMap<String, Asked>,
    /// Armings a caller heard were applied, whose fire is owed.
    owed: BTreeSet<String>,
    /// Fires seen in a log.
    fired: BTreeSet<String>,
    unread: BTreeSet<(u64, String)>,
    reply: Option<Vec<u8>>,
    not_answered: Option<String>,
    keys: u64,
    drawn_armings: usize,
}

impl Judge {
    pub fn drawing(work: Vec<Asked>) -> Self {
        Self {
            work,
            ..Self::default()
        }
    }

    /// The body of one ask of this move, under a key no other ask has.
    fn register(&mut self, asked: &Asked) -> Result<Vec<u8>, String> {
        self.keys += 1;
        let request = asked.request(&format!("ask-{}", self.keys));
        let body = request
            .to_bytes()
            .map_err(|why| format!("{} has no form: {why:?}", asked.said()))?;
        if asked.ends == Ends::Applied {
            self.may_commit
                .insert((asked.actor.clone(), asked.action.clone(), asked.principal.clone()));
        }
        self.asked.insert((asked.actor.clone(), body.clone()), asked.clone());
        Ok(body)
    }

    /// The arming of this fire, on an actor of its own: a first move that always applies.
    fn register_armed(&mut self, armed: &Armed) -> Result<Vec<u8>, String> {
        let arming = Asked::new(ARM, &armed.fired.actor, &armed.fired.principal, Ends::Applied);
        self.fires.insert(armed.fired.actor.clone(), armed.fired.clone());
        self.register(&arming)
    }

    fn read_log(&mut self, node: &NodeView<'_>, actor: &str) -> Result<bool, String> {
        let Some(rows) = node.rows(actor, LOG_PREFIX)? else {
            return Ok(false);
        };
        for (_, row) in &rows {
            let commit = CommitRecord::from_row(row)
                .map_err(|why| format!("{actor} on node {}: a row of its log does not read: {why:?}", node.id()))?;
            self.hold(actor, &commit)?;
        }
        Ok(true)
    }

    /// A commit row is what its caller's move must make of it, with the principal it was asked with to the letter.
    fn hold(&mut self, actor: &str, commit: &CommitRecord) -> Result<(), String> {
        let action = commit.action.as_str().to_owned();
        match (&commit.key, commit.cause) {
            (CommitKey::Caller(_), CommitCause::Move(Cause::Request)) => {
                let meant = (actor.to_owned(), action, commit.principal.clone());
                if self.may_commit.contains(&meant) {
                    return Ok(());
                }
                Err(format!("{actor} committed a move no caller may make: {meant:?}"))
            }
            (_, CommitCause::Move(Cause::TimerFire)) => {
                let Some(fired) = self.fires.get(actor).cloned() else {
                    return Err(format!("{actor} fired {action}, and nothing here armed it"));
                };
                if commit.principal != fired.principal {
                    return Err(format!(
                        "{}: its fire ran as {:?}, so the kind it was armed with did not stay",
                        fired.said(),
                        commit.principal
                    ));
                }
                if !fired.ends.says_of_row(commit) {
                    return Err(format!("{}: its row reads {:?}", fired.said(), commit.refused));
                }
                self.fired.insert(actor.to_owned());
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn hear_reply(&mut self, actor: &str, body: &[u8], reply: &[u8]) -> Result<(), String> {
        let Some(asked) = self.asked.get(&(actor.to_owned(), body.to_vec())) else {
            return Ok(());
        };
        let said = MoveReply::from_bytes(reply).map_err(|why| format!("{}: its reply reads {why:?}", asked.said()))?;
        if !asked.ends.says_of(&said) {
            return Err(format!("{}, and it answered {said:?}", asked.said()));
        }
        if asked.action == ARM && matches!(said, MoveReply::Applied { .. }) {
            self.owed.insert(actor.to_owned());
        }
        Ok(())
    }
}

impl Scenario for Judge {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let index = rng.choose(self.work.len());
        let drawn = self.work.get(index)?.clone();
        let (actor, body) = if drawn.action == CAPPED && rng.choose(4) == 0 && self.drawn_armings < DRAWN_ARMINGS {
            self.drawn_armings += 1;
            let actor = format!("drawn-{}", self.drawn_armings);
            let armed = Armed {
                fired: Asked {
                    actor: actor.clone(),
                    ..drawn
                },
            };
            (actor, self.register_armed(&armed).ok()?)
        } else {
            (drawn.actor.clone(), self.register(&drawn).ok()?)
        };
        Some(Request { actor, body })
    }

    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            Event::Answered { actor, body, reply, .. } => {
                self.reply = Some(reply.clone());
                self.hear_reply(actor, body, reply)?;
            }
            Event::NotAnswered { error, .. } => self.not_answered = Some(error.clone()),
            _ => {}
        }
        Ok(())
    }

    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        for node in world.nodes() {
            let here: Vec<String> = self
                .unread
                .iter()
                .filter(|(id, _)| *id == node.id())
                .map(|(_, actor)| actor.clone())
                .collect();
            for actor in here {
                if self.read_log(&node, &actor)? {
                    self.unread.remove(&(node.id(), actor));
                }
            }
        }
        Ok(())
    }
}

fn stopped<M: MakesMachine>(sim: &Sim<M>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

fn up<M: MakesMachine>(sim: &Sim<M>) -> Vec<u64> {
    sim.world().nodes().iter().map(NodeView::id).collect()
}

/// A body that must be answered, with no faults on and no time passing unless the work needs it. The judge reads
/// what it answers.
fn answered<M: MakesMachine>(
    sim: &mut Sim<M>,
    judge: &mut Judge,
    seed: u64,
    (from, actor): (u64, &str),
    body: &[u8],
) -> Result<(), Failure> {
    judge.reply = None;
    judge.not_answered = None;
    sim.send(from, actor, body, judge)?;
    sim.drive(judge, |_| true, |_| false)?;
    if judge.reply.is_none() && judge.not_answered.is_none() {
        let nodes = up(sim);
        sim.pass(PAST_ANY_LEASE_MS, &nodes, judge)?;
    }
    if judge.reply.is_some() {
        return Ok(());
    }
    let said = judge.not_answered.take().unwrap_or_else(|| "nothing".to_owned());
    Err(stopped(
        sim,
        seed,
        format!("{actor} was asked from node {from} with no fault on, and said {said}"),
    ))
}

/// The scenario's script, its draws and what it arms: every move once with no fault drawn, a restart of every node,
/// every move again from what they restored, its draws under the seed's faults, and every fire it owes.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// What must already stand before a scripted move.
    pub opening: Vec<Asked>,
    pub moves: Vec<Asked>,
    pub armed: Vec<Armed>,
}

fn walk<M: MakesMachine>(sim: &mut Sim<M>, judge: &mut Judge, seed: u64, moves: &[Asked]) -> Result<(), Failure> {
    let nodes = up(sim);
    for (at, asked) in moves.iter().enumerate() {
        let body = judge.register(asked).map_err(|why| stopped(sim, seed, why))?;
        let from = nodes.get(at % nodes.len().max(1)).copied().unwrap_or(1);
        answered(sim, judge, seed, (from, &asked.actor), &body)?;
    }
    Ok(())
}

fn every_node_restarts<M: MakesMachine>(sim: &mut Sim<M>, judge: &mut Judge, seed: u64) -> Result<(), Failure> {
    let nodes = up(sim);
    for node in &nodes {
        sim.apply(Step::Crash(*node), judge)?;
    }
    let down = DOWN_MS[Schedule::stream(seed, "down").choose(DOWN_MS.len())];
    sim.apply(Step::Advance(down), judge)?;
    for node in &nodes {
        sim.apply(Step::Boot(*node), judge)?;
    }
    // Whatever the old holders had leased runs out, so the first ask after this meets holders who serve.
    sim.pass(PAST_ANY_LEASE_MS, &nodes, judge)
}

fn settle<M: MakesMachine>(sim: &mut Sim<M>, judge: &mut Judge, seed: u64) -> Result<(), Failure> {
    sim.quiet(judge)?;
    for _ in 0..SETTLING_RUNS {
        if sim.watch().rolls.iter().all(|roll| roll.finished_ms.is_some()) {
            return Ok(());
        }
        sim.run(judge)?;
        sim.quiet(judge)?;
    }
    Err(stopped(
        sim,
        seed,
        format!("a roll had not finished after {SETTLING_RUNS} runs"),
    ))
}

fn script<M: MakesMachine>(sim: &mut Sim<M>, judge: &mut Judge, seed: u64, plan: &Plan) -> Result<(), Failure> {
    walk(sim, judge, seed, &plan.opening)?;
    walk(sim, judge, seed, &plan.moves)?;
    let nodes = up(sim);
    for (at, armed) in plan.armed.iter().enumerate() {
        let body = judge.register_armed(armed).map_err(|why| stopped(sim, seed, why))?;
        let from = nodes.get(at % nodes.len().max(1)).copied().unwrap_or(1);
        answered(sim, judge, seed, (from, &armed.fired.actor), &body)?;
    }
    every_node_restarts(sim, judge, seed)?;
    walk(sim, judge, seed, &plan.moves)?;
    sim.run(judge)?;
    settle(sim, judge, seed)?;
    let mut left = WATCHED_MS;
    while left > 0 {
        let by = left.min(MINUTE_MS);
        left -= by;
        let nodes = sim.world().nodes().iter().map(NodeView::id).collect::<Vec<_>>();
        sim.pass(by, &nodes, judge)?;
        sim.quiet(judge)?;
    }
    let unfired: Vec<&String> = judge.owed.difference(&judge.fired).collect();
    if !unfired.is_empty() {
        return Err(stopped(
            sim,
            seed,
            format!("these were armed and answered, and no log holds their fire: {unfired:?}"),
        ));
    }
    Ok(())
}

/// The seed's faults, but for a full disk, on which a due timer spends no retry and runs again at once.
fn faults_here() -> Vec<FaultKind> {
    let on = Options::default().faults.into_iter();
    on.filter(|kind| *kind != FaultKind::DiskFull).collect()
}

/// One seed of a scenario, on this machine.
pub fn run<M: MakesMachine>(seed: u64, plan: &Plan) -> Ending {
    let options = Options {
        steps: STEPS_UNDER_FAULTS,
        faults: faults_here(),
        ..Options::default()
    };
    let mut judge = Judge::drawing(plan.moves.clone());
    let mut sim = match Sim::<M>::start(seed, options, &mut judge) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    match script(&mut sim, &mut judge, seed, plan) {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
