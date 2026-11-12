//! What the scenarios of one default-deny set share (S-POLICY-01): a small real app whose policy says who may make
//! each move, the one real machine serving it, a caller of each kind, and the rule they hold on every view of every
//! log and on every answer.
//!
//! A note is an actor of its own, and so is a bare record. No statement names a bare record, so it is what v1's
//! type with no policy file was. No action here has a guard, and each script asks from a status its action takes,
//! so policy is all that can refuse what a script asks. [`says`] is the whole of what a scenario knows of policy:
//! what it permits is what the app's statements say, and the decision comes from the real machine.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::{Context, Expr};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::MakesMachine;
use temper_kernel::commit::{CommitRecord, MachineFrom, MoveReply, MoveRequest, MoveTable, RefusedFor, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::scope::{RunningScope, mint_running};
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, World};
use temper_step::TransitionTable;

use crate::Ending;
pub use crate::client::Way;
use crate::client::{self, Ask, Asks, To};

const BUNDLE: &str = "bundle-of-notes";
/// How long after the move that arms it a note's `reminder` comes due.
pub const REMINDER_MS: i128 = 2_000;
/// Past the longest lease a seed can draw.
pub const PAST_ANY_LEASE_MS: u64 = 25_000;
/// A run under the seed's faults, after a scenario's script.
const STEPS_UNDER_FAULTS: usize = 3_000;
/// The node a script asks from.
const ASKS_FROM: u64 = 1;

/// What a workload draws from, so the moves it refuses are as likely as the ones it lets through.
const ACTIONS: [&str; 7] = [
    "NoteOpen",
    "NoteTouch",
    "NotePin",
    "NoteSeal",
    "NoteAgentOnly",
    "NoteArm",
    "BareOpen",
];
const NOTES: [&str; 3] = ["note-0", "note-1", "note-2"];
const BARES: [&str; 2] = ["bare-0", "bare-1"];
const KINDS: [CallerKind; 5] = [
    CallerKind::Person,
    CallerKind::AgentForPerson,
    CallerKind::Anonymous,
    CallerKind::App,
    CallerKind::Platform,
];

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

fn record(called: &str, fields: Vec<Field>) -> Record {
    let sum = Type::Sum([(name("Open"), None), (name("Pinned"), None), (name("Sealed"), None)].into());
    let mut all = vec![field("status", sum)];
    all.extend(fields);
    Record {
        name: name(called),
        fields: all,
        status: name("status"),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: None,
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

fn to_status(variant: &str) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name("status"),
        value: Expr::Variant {
            name: name(variant),
            payload: None,
        },
    }
}

fn seen_now() -> Effect {
    Effect::Set {
        on: Target::This,
        field: name("seen"),
        value: Expr::Context(Context::Now),
    }
}

fn action(called: &str, of: &str, sources: Sources, effects: Vec<Effect>, follow_ons: Vec<FollowOn>) -> Action {
    Action {
        name: name(called),
        record: name(of),
        sources,
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects,
        follow_ons,
        published: false,
        sentence: None,
    }
}

fn statement(decision: Decision, who: CallerKind, actions: &[&str]) -> Statement {
    Statement {
        decision,
        who: Who::Caller(who),
        what: What::Moves {
            record: RecordRef(name("Note")),
            actions: actions.iter().map(|one| ActionRef(name(one))).collect(),
        },
        condition: None,
    }
}

/// The app. A person and an agent may open, touch and arm a note. `NoteAgentOnly` has a permit for an agent alone.
/// `NoteSeal` has a permit for a person and a forbid for one. Nothing names `NotePin`, `NoteRemind`, which a note's
/// `reminder` fires, or a bare record, and nothing names an anonymous caller, an app or the platform.
pub fn app() -> App {
    let open = || Sources::Statuses([name("Open")].into_iter().collect());
    let arm = FollowOn::ArmTimer {
        timer: name("reminder"),
        input: BTreeMap::new().into(),
    };
    let actions = vec![
        action(
            "NoteOpen",
            "Note",
            Sources::Absent,
            vec![to_status("Open"), seen_now()],
            vec![],
        ),
        action("NoteTouch", "Note", open(), vec![seen_now()], vec![]),
        action("NoteArm", "Note", open(), vec![seen_now()], vec![arm]),
        action("NoteAgentOnly", "Note", open(), vec![seen_now()], vec![]),
        action("NoteSeal", "Note", open(), vec![to_status("Sealed")], vec![]),
        action("NotePin", "Note", open(), vec![to_status("Pinned")], vec![]),
        action("NoteRemind", "Note", open(), vec![to_status("Pinned")], vec![]),
        action("BareOpen", "Bare", Sources::Absent, vec![to_status("Open")], vec![]),
    ];
    const BOTH: &[&str] = &["NoteOpen", "NoteTouch", "NoteArm"];
    App {
        records: vec![record("Note", vec![field("seen", Type::Time)]), record("Bare", vec![])],
        actions,
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![
                statement(Decision::Permit, CallerKind::Person, BOTH),
                statement(Decision::Permit, CallerKind::AgentForPerson, BOTH),
                statement(Decision::Permit, CallerKind::AgentForPerson, &["NoteAgentOnly"]),
                statement(Decision::Permit, CallerKind::Person, &["NoteSeal"]),
                statement(Decision::Forbid, CallerKind::Person, &["NoteSeal"]),
            ],
        },
        rules: vec![],
        timers: vec![Timer {
            name: name("reminder"),
            record: name("Note"),
            when: TimerWhen::Wait {
                after: Expr::Literal(Value::Milliseconds(Int::from_i128(REMINDER_MS))),
            },
            fires: name("NoteRemind"),
        }],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

/// What [`app`]'s statements let a caller of this kind do.
pub fn says(action: &str, who: CallerKind) -> bool {
    let person_or_agent = matches!(who, CallerKind::Person | CallerKind::AgentForPerson);
    match action {
        "NoteOpen" | "NoteTouch" | "NoteArm" => person_or_agent,
        "NoteAgentOnly" => who == CallerKind::AgentForPerson,
        _ => false,
    }
}

/// What [`no_statements`]'s statements let anyone do.
pub const fn nothing(_: &str, _: CallerKind) -> bool {
    false
}

/// The same app, with a policy that holds no statement.
pub fn no_statements() -> App {
    App {
        policy: Policy::default(),
        ..app()
    }
}

fn serving() -> Serving {
    Serving {
        bundle: BUNDLE.to_owned(),
        control_position: 0,
    }
}

/// What the notes' actors serve.
#[derive(Debug)]
pub struct NotesApp;
impl MoveTable for NotesApp {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        serving()
    }
}

/// What the actors of the app with no statements serve.
#[derive(Debug)]
pub struct NoStatementsApp;
impl MoveTable for NoStatementsApp {
    fn table() -> TransitionTable {
        TransitionTable::new(no_statements())
    }
    fn serving() -> Serving {
        serving()
    }
}

/// The real machine serving [`app`], as a host makes one.
pub type Notes = MachineFrom<NotesApp>;
/// The real machine serving [`no_statements`], as a host makes one.
pub type NoStatements = MachineFrom<NoStatementsApp>;

/// A caller of this kind, as the door would verify one. Only a person or an agent has a person behind it.
pub fn caller(kind: CallerKind) -> Principal {
    let behind = matches!(kind, CallerKind::Person | CallerKind::AgentForPerson);
    let person = behind.then(|| OpaqueId::new("person-1".to_owned()));
    Principal::verified(kind, OpaqueId::new(format!("{kind:?}-1")), person)
}

/// The id of the record an actor of this name holds, which is the name past its scope: the scope is the kernel's, and no
/// part of an id.
fn id_held_by(actor: &str) -> OpaqueId {
    match mint_running(actor) {
        Ok(RunningScope::Actor(actor)) => OpaqueId::new(actor.scope().actor().as_str().to_owned()),
        Ok(RunningScope::PlatformLog(_)) | Err(_) => OpaqueId::new(actor.to_owned()),
    }
}

/// The record type that declares this action: the one of this app's actions that does, or else a note, the one record
/// type a scenario adds actions to.
fn set_of(action: &str) -> Name {
    app()
        .actions
        .into_iter()
        .find(|one| one.name == name(action))
        .map_or_else(|| name("Note"), |one| one.record)
}

/// A move of this action on this record, by a caller of this kind, under this key.
pub fn move_body(called: &str, record: &str, kind: CallerKind, key: &str) -> Vec<u8> {
    let request = MoveRequest {
        set: set_of(called),
        action: name(called),
        record: id_held_by(record),
        input: vec![],
        principal: caller(kind),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
    };
    request.to_bytes().expect("a request of this app has a form")
}

/// The rule every scenario here holds. A commit that wrote anything was a move the app's statements let its
/// principal make, and an answer that says a move applied says so only of such a move, on every node's view of every
/// log, whatever the seed's faults do. A fire the policy refused leaves its row and writes nothing, and it is kept
/// here so a script can tell that the fire it waited for came.
pub struct Watching {
    says: fn(&str, CallerKind) -> bool,
    /// The seed's workload is on from here.
    pub working: bool,
    keys: u64,
    pub refused_fires: BTreeSet<String>,
    unread: BTreeSet<(u64, String)>,
}

/// By hand, since a function's address is no part of a trace.
impl core::fmt::Debug for Watching {
    fn fmt(&self, out: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        out.debug_struct("Watching")
            .field("working", &self.working)
            .field("keys", &self.keys)
            .field("refused_fires", &self.refused_fires)
            .field("unread", &self.unread)
            .finish_non_exhaustive()
    }
}

impl Watching {
    pub const fn with(says: fn(&str, CallerKind) -> bool) -> Self {
        Self {
            says,
            working: false,
            keys: 0,
            refused_fires: BTreeSet::new(),
            unread: BTreeSet::new(),
        }
    }

    pub fn key(&mut self) -> String {
        self.keys += 1;
        format!("key-{}", self.keys)
    }

    fn hold_answer(&self, actor: &str, body: &[u8], reply: &[u8]) -> Result<(), String> {
        let (Ok(asked), Ok(MoveReply::Applied { position })) =
            (MoveRequest::from_bytes(body), MoveReply::from_bytes(reply))
        else {
            return Ok(());
        };
        let kind = asked.principal.kind();
        if (self.says)(asked.action.as_str(), kind) {
            return Ok(());
        }
        Err(format!(
            "{kind:?} moving {} on {actor} was answered as applied at position {position}, and no statement permits it",
            asked.action.as_str()
        ))
    }

    fn hold_log(&mut self, node: &NodeView<'_>, actor: &str) -> Result<bool, String> {
        let Some(rows) = node.rows(actor, LOG_PREFIX)? else {
            return Ok(false);
        };
        for (_, row) in &rows {
            let commit = CommitRecord::from_row(row)
                .map_err(|why| format!("{actor} on node {}: a row of its log does not read: {why:?}", node.id()))?;
            let kind = commit.principal.kind();
            if !commit.written.is_empty() && !(self.says)(commit.action.as_str(), kind) {
                return Err(format!(
                    "{actor} on node {} at position {}: {kind:?} moving {} wrote a record, and no statement permits it",
                    node.id(),
                    commit.position,
                    commit.action.as_str()
                ));
            }
            if commit.fired.is_some() && commit.refused.is_some() {
                self.refused_fires.insert(actor.to_owned());
            }
        }
        Ok(true)
    }
}

impl Scenario for Watching {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if !self.working {
            return None;
        }
        let called = ACTIONS[rng.choose(ACTIONS.len())];
        let kind = KINDS[rng.choose(KINDS.len())];
        let actor = if called == "BareOpen" {
            BARES[rng.choose(BARES.len())]
        } else {
            NOTES[rng.choose(NOTES.len())]
        };
        let key = self.key();
        Some(Request {
            actor: actor.to_owned(),
            body: move_body(called, actor, kind, &key),
        })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            Event::Answered { actor, body, reply, .. } => self.hold_answer(actor, body, reply)?,
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if self.unread.contains(&(node.id(), actor.clone())) && self.hold_log(node, &actor)? {
                self.unread.remove(&(node.id(), actor));
            }
        }
        Ok(())
    }
}

/// A run's script stopped on this.
pub fn stopped<M: MakesMachine>(sim: &Sim<M>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

/// How one ask's last try ended, if anything was heard of it, by the scenarios' one client (decision 164 (h)), sent as
/// `way` says and first to node `from`. The seed's faults go on while it waits, and it asks again only where production
/// tells a caller that is safe: after an answer that the request never ran, as a node shutting down or a door's failed
/// listing gives, and for a write under its key after one that it may have run, which S-COMMIT-03 answers with its first
/// receipt. Neither says anything of policy.
pub fn ended_of<M: MakesMachine>(
    sim: &mut Sim<M>,
    checks: &mut impl Scenario,
    (way, from): (Way, u64),
    actor: &str,
    body: &[u8],
) -> Result<Option<Event>, Failure> {
    let ask = Ask {
        way,
        is: Asks::of(body),
        actor,
        body,
    };
    Ok(client::ask_to(sim, checks, To::Prefer(from), ask)?.ended)
}

/// What a script's caller heard of one ask ([`ended_of`]): the reply its last try got, or what that try was told
/// instead, `nothing` if it heard no end.
pub fn reply_to<M: MakesMachine>(
    sim: &mut Sim<M>,
    checks: &mut impl Scenario,
    sent: (Way, u64),
    actor: &str,
    body: &[u8],
) -> Result<Result<Vec<u8>, String>, Failure> {
    Ok(match ended_of(sim, checks, sent, actor, body)? {
        Some(Event::Answered { reply, .. }) => Ok(reply),
        Some(Event::NotAnswered { error, .. }) => Err(error),
        Some(other) => Err(format!("{other:?}")),
        None => Err("nothing".to_owned()),
    })
}

/// One move, past the door as a node's shell sends it, from the node a script asks from ([`reply_to`]), and what its
/// last try was answered.
fn ask<M: MakesMachine>(
    sim: &mut Sim<M>,
    checks: &mut Watching,
    seed: u64,
    (called, record, kind): (&str, &str, CallerKind),
) -> Result<MoveReply, Failure> {
    let key = checks.key();
    let body = move_body(called, record, kind, &key);
    match reply_to(sim, checks, (Way::Shell, ASKS_FROM), record, &body)? {
        Ok(reply) => MoveReply::from_bytes(&reply).map_err(|why| {
            stopped(
                sim,
                seed,
                format!("{called} on {record} got a reply that does not read: {why:?}"),
            )
        }),
        Err(said) => Err(stopped(
            sim,
            seed,
            format!("{kind:?} moving {called} on {record} was asked and said {said}"),
        )),
    }
}

/// This move must commit. It proves the policy is not refusing everything.
pub fn must_apply<M: MakesMachine>(
    sim: &mut Sim<M>,
    checks: &mut Watching,
    seed: u64,
    (called, record, kind): (&str, &str, CallerKind),
) -> Result<(), Failure> {
    match ask(sim, checks, seed, (called, record, kind))? {
        MoveReply::Applied { .. } => Ok(()),
        refused => Err(stopped(
            sim,
            seed,
            format!("{kind:?} moving {called} on {record} is permitted, and it answered {refused:?}"),
        )),
    }
}

/// This move must be refused by policy, and by nothing else.
pub fn must_refuse<M: MakesMachine>(
    sim: &mut Sim<M>,
    checks: &mut Watching,
    seed: u64,
    (called, record, kind): (&str, &str, CallerKind),
) -> Result<(), Failure> {
    match ask(sim, checks, seed, (called, record, kind))? {
        MoveReply::Refused {
            reason: RefusedFor::PolicyRefused,
        } => Ok(()),
        answered => Err(stopped(
            sim,
            seed,
            format!("{kind:?} moving {called} on {record} has no permit, and it answered {answered:?}"),
        )),
    }
}

/// How a run under faults goes, after its script.
pub fn under_faults() -> Options {
    Options {
        steps: STEPS_UNDER_FAULTS,
        ..Options::default()
    }
}

/// A seed's script, then the same rule under the seed's faults and workload for the rest of the run.
pub fn script_then_faults<M: MakesMachine>(
    seed: u64,
    says: fn(&str, CallerKind) -> bool,
    script: fn(&mut Sim<M>, &mut Watching, u64) -> Result<(), Failure>,
) -> Ending {
    let mut checks = Watching::with(says);
    let mut sim = match Sim::<M>::start(seed, under_faults(), &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut sim, &mut checks, seed).and_then(|()| {
        checks.working = true;
        sim.run(&mut checks)
    });
    match went {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
