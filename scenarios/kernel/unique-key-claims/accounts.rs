//! What the scenarios of unique keys share (S-COMMIT-04): a small real app with one declared unique key, the real
//! machine serving it, a node-local task's asks carried through the simulator, and the rules on what logs hold.
//!
//! An account is an actor of its own with the seats it owns, and each email is held by the one registry actor of
//! `Account` and `email`. The task is the production one, [`ClaimedMove`], a pure step: carrying its bytes is all
//! a scenario does, as a node's shell would, so a claim's every decision is the kernel's.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{AlternateId, Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::claims::{ClaimFact, ClaimedMove, TaskStep, claims_in, registry_actor};
use temper_kernel::commit::{
    ClaimId, CommitRecord, MachineFrom, MoveReply, MoveRequest, MoveTable, NeededClaim, RefusedFor, Serving, Slot,
};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::{Event, Failure, NodeView, Options, Scenario, Sim, World};
use temper_step::TransitionTable;

use crate::Ending;

/// Past the longest lease a seed can draw.
pub const PAST_ANY_LEASE_MS: u64 = 25_000;
/// How long after an account's move it comes due, long after any run ends.
const EXPIRY_MS: i128 = 7 * 24 * 60 * 60 * 1_000;
/// How long a script waits for what must happen with nothing asking, a claim's release first of all.
const NOTHING_ASKING_MS: u64 = 40 * PAST_ANY_LEASE_MS;
/// How often it looks.
const LOOK_EVERY_MS: u64 = 1_000;
/// More asks than any task needs, with every attempt it gets.
const MOST_ASKS: usize = 200;

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

fn field(called: &str, ty: Type, initial: Option<Value>, personal_to: Option<&str>) -> Field {
    Field {
        name: name(called),
        ty,
        index: false,
        server_derived: false,
        personal_to: personal_to.map(name),
        initial,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    }
}

fn record(called: &str, parent: Option<&str>, statuses: &[&str], fields: Vec<Field>, keys: Vec<AlternateId>) -> Record {
    let sum = Type::Sum(statuses.iter().map(|status| (name(status), None)).collect());
    let mut all = vec![field("status", sum, None, None)];
    all.extend(fields);
    Record {
        name: name(called),
        fields: all,
        status: name("status"),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: keys,
        parent: parent.map(name),
    }
}

fn status(variant: &str) -> Expr {
    Expr::Variant {
        name: name(variant),
        payload: None,
    }
}

fn set(called: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(called),
        value,
    }
}

fn now() -> Expr {
    Expr::Context(Context::Now)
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

/// An action that takes an email from its caller, and writes it to the account.
fn giving_email(called: &str, sources: Sources, mut effects: Vec<Effect>, follow_ons: Vec<FollowOn>) -> Action {
    effects.push(set("email", Expr::Input(name("email"))));
    let mut giving = action(called, "Account", sources, effects, follow_ons);
    giving.input.keys.push(InputKey {
        name: name("email"),
        ty: Type::Text,
        source: InputSource::Caller,
    });
    giving
}

fn from(statuses: &[&str]) -> Sources {
    Sources::Statuses(statuses.iter().map(|status| name(status)).collect())
}

/// Everyone these scenarios run as may make every move and read every field.
fn everyone(actions: &[Action]) -> Policy {
    let moves = |who: CallerKind, of: &str| Statement {
        decision: Decision::Permit,
        who: Who::Caller(who),
        what: What::Moves {
            record: RecordRef(name(of)),
            actions: actions
                .iter()
                .filter(|action| action.record == name(of))
                .map(|action| ActionRef(action.name.clone()))
                .collect(),
        },
        condition: None,
    };
    let reads = |who: CallerKind, of: &str| Statement {
        decision: Decision::Permit,
        who: Who::Caller(who),
        what: What::Reads {
            record: RecordRef(name(of)),
            fields: ReadFields::All,
        },
        condition: None,
    };
    let of = ["Account", "Seat", "Guest"];
    Policy {
        groups: vec![],
        roles: vec![],
        statements: of
            .into_iter()
            .flat_map(|of| [moves(CallerKind::Person, of), reads(CallerKind::Person, of)])
            .collect(),
    }
}

/// The app. `Register` makes an account with its email, `RegisterWaiting` makes one straight into a timed status,
/// `Rename` gives one a new email and gives up its old one, `AddSeat` spawns one child, and `Visit` opens a guest
/// on an absent id or moves one that is there. Every other action on an absent id is not found.
pub fn app() -> App {
    const ANY: &[&str] = &["Active", "Waiting"];
    let seat = Expr::Binary(
        BinaryOp::ChildId,
        Box::new(Expr::This),
        Box::new(Expr::Literal(Value::Text("one".into()))),
    );
    let actions = vec![
        giving_email(
            "Register",
            Sources::Absent,
            vec![set("status", status("Active")), set("owner", Expr::Literal(no_owner()))],
            vec![],
        ),
        giving_email(
            "RegisterWaiting",
            Sources::Absent,
            vec![
                set("status", status("Waiting")),
                set("owner", Expr::Literal(no_owner())),
            ],
            vec![FollowOn::ArmTimer {
                timer: name("expiry"),
                input: Default::default(),
            }],
        ),
        giving_email("Rename", from(&["Active"]), vec![], vec![]),
        action("Touch", "Account", from(ANY), vec![set("seen", now())], vec![]),
        action("Expired", "Account", from(&["Waiting"]), vec![], vec![]),
        action(
            "AddSeat",
            "Account",
            from(ANY),
            vec![Effect::Spawn {
                record: name("Seat"),
                id: seat,
                fields: [(name("status"), status("Fresh"))].into(),
            }],
            vec![],
        ),
        action(
            "Visit",
            "Guest",
            Sources::Opening(vec![name("Visited")]),
            vec![set("status", status("Visited")), set("seen", now())],
            vec![],
        ),
        action("Leave", "Guest", from(&["Visited"]), vec![set("seen", now())], vec![]),
    ];
    App {
        records: vec![
            record(
                "Account",
                None,
                ANY,
                vec![
                    field("email", Type::Text, None, Some("owner")),
                    field("owner", Type::Text, None, None),
                    field("seen", Type::Time, None, None),
                ],
                vec![AlternateId {
                    name: name("email"),
                    fields: vec![name("email")],
                }],
            ),
            record("Seat", Some("Account"), &["Fresh"], vec![], vec![]),
            record(
                "Guest",
                None,
                &["Visited"],
                vec![field("seen", Type::Time, None, None)],
                vec![],
            ),
        ],
        policy: everyone(&actions),
        actions,
        rules: vec![],
        timers: vec![Timer {
            name: name("expiry"),
            record: name("Account"),
            when: TimerWhen::Wait {
                after: Expr::Literal(Value::Milliseconds(Int::from_i128(EXPIRY_MS))),
            },
            fires: name("Expired"),
        }],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

fn no_owner() -> Value {
    Value::Text("owner".into())
}

/// What the accounts' actors serve.
#[derive(Debug)]
pub struct AccountsApp;
impl MoveTable for AccountsApp {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-accounts".to_owned(),
            control_position: 2,
        }
    }
}

/// The real machine serving that app, as a host makes one.
pub type Accounts = MachineFrom<AccountsApp>;

/// A person, as the door would verify one.
pub fn person(called: &str) -> Principal {
    Principal::verified(CallerKind::Person, OpaqueId::new(called.to_owned()), None)
}

/// The record type of this app's one action of this name, which a move of it names.
fn set_of(app: &App, action: &str) -> Name {
    app.actions
        .iter()
        .find(|one| one.name == name(action))
        .map(|one| one.record.clone())
        .expect("a move here is of this app's action")
}

/// A move of this action on this record, under this key, with this email if it gives one.
pub fn move_of(called: &str, record: &str, key: &str, email: Option<&str>) -> MoveRequest {
    MoveRequest {
        set: set_of(&app(), called),
        action: name(called),
        record: OpaqueId::new(record.to_owned()),
        input: email
            .map(|email| ("email".to_owned(), Value::Text(email.into())))
            .into_iter()
            .collect(),
        principal: person("a-person"),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
    }
}

pub fn register(record: &str, key: &str, email: &str) -> MoveRequest {
    move_of("Register", record, key, Some(email))
}

pub fn rename(record: &str, key: &str, email: &str) -> MoveRequest {
    move_of("Rename", record, key, Some(email))
}

pub fn body_of(request: &MoveRequest) -> Vec<u8> {
    request.to_bytes().expect("a request of this app has a form")
}

/// The one registry actor these accounts' emails sit in.
pub fn the_registry() -> String {
    registry_actor(&name("Account"), &name("email"))
}

/// The email a commit left on this account, if it wrote one.
pub fn email_written(commit: &CommitRecord, record: &str) -> Option<String> {
    let of_account =
        |one: &&temper_kernel::commit::WrittenRecord| one.record == name("Account") && one.id.as_str() == record;
    match commit.written.iter().find(of_account)?.fields.get(&name("email")) {
        Some(Value::Text(email)) => Some(email.as_str().to_owned()),
        _ => None,
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|window| window == needle)
}

/// Which claim holds each slot: its id, its claiming actor, and whether it is bound.
pub type Holds = BTreeMap<Slot, (ClaimId, String, bool)>;

/// A registry actor's log, folded: which claim holds each slot, in what state. Says what breaks on the way.
pub fn registry_holds(actor: &str, commits: &[CommitRecord]) -> Result<Holds, String> {
    let mut holds = Holds::new();
    let slot_of = |holds: &Holds, wanted: &ClaimId| {
        holds
            .iter()
            .find(|(_, held)| held.0 == *wanted)
            .map(|(slot, _)| slot.clone())
    };
    for commit in commits {
        let at = commit.position;
        for fact in claims_in(commit) {
            match fact {
                ClaimFact::Claimed {
                    claim, claiming, slot, ..
                } => {
                    if let Some(held) = holds.get(&slot) {
                        return Err(format!("{actor} at {at}: {claim:?} claimed a slot {held:?} holds"));
                    }
                    holds.insert(slot, (claim, claiming, false));
                }
                ClaimFact::Bound { claim } => {
                    let Some(slot) = slot_of(&holds, &claim) else {
                        return Err(format!("{actor} at {at}: {claim:?} bound and holds no slot"));
                    };
                    holds.entry(slot).and_modify(|held| held.2 = true);
                }
                ClaimFact::Released { claim } => {
                    let Some(slot) = slot_of(&holds, &claim) else {
                        return Err(format!("{actor} at {at}: {claim:?} released and holds no slot"));
                    };
                    if holds.get(&slot).is_some_and(|held| held.2) {
                        return Err(format!(
                            "{actor} at {at}: {claim:?} was bound, and so can't be released"
                        ));
                    }
                    holds.remove(&slot);
                }
                ClaimFact::GivenUp { slot, by } => {
                    if holds.get(&slot).is_some_and(|held| held.1 == by) {
                        holds.remove(&slot);
                    }
                }
                ClaimFact::Carried { .. } | ClaimFact::Abandoned { .. } | ClaimFact::GivesUp { .. } => {
                    return Err(format!("{actor} at {at}: a holder actor's log says {fact:?}"));
                }
            }
        }
    }
    Ok(holds)
}

/// A claiming actor's log: each commit that gives a record a new email carries a claim, none carries one its
/// actor has abandoned, and none abandons one it carries.
fn claimer_holds(actor: &str, commits: &[CommitRecord]) -> Result<(), String> {
    let mut emails = BTreeMap::<String, String>::new();
    let mut carried = BTreeSet::new();
    let mut abandoned = BTreeSet::new();
    for commit in commits {
        let at = commit.position;
        let facts = claims_in(commit);
        for fact in &facts {
            match fact {
                ClaimFact::Carried { claim } if abandoned.contains(claim) => {
                    return Err(format!(
                        "{actor} at {at}: a record carries {claim:?}, which it abandoned"
                    ));
                }
                ClaimFact::Carried { claim } => {
                    carried.insert(claim.clone());
                }
                ClaimFact::Abandoned { claim } if carried.contains(claim) => {
                    return Err(format!(
                        "{actor} at {at}: it abandoned {claim:?}, which a record carries"
                    ));
                }
                ClaimFact::Abandoned { claim } => {
                    abandoned.insert(claim.clone());
                }
                _ => return Err(format!("{actor} at {at}: a record's log says {fact:?}")),
            }
        }
        for written in &commit.written {
            let id = written.id.as_str();
            let Some(email) = email_written(commit, id) else {
                continue;
            };
            let carries = facts.iter().any(|fact| matches!(fact, ClaimFact::Carried { .. }));
            if emails.get(id) != Some(&email) && !carries {
                return Err(format!(
                    "{actor} at {at}: {} gave {id} a new email and carries no claim on it",
                    commit.action.as_str()
                ));
            }
            emails.insert(id.to_owned(), email);
        }
    }
    Ok(())
}

/// Reads rows as a log.
fn commits_in(actor: &str, rows: &[temper_kernel::Row]) -> Result<Vec<CommitRecord>, String> {
    rows.iter()
        .map(|(_, row)| {
            CommitRecord::from_row(row).map_err(|why| format!("a row of {actor}'s log does not read: {why:?}"))
        })
        .collect()
}

/// What these scenarios hear of a run, and what each view must hold if `watching` says so.
#[derive(Debug, Default)]
pub struct Checks {
    /// Asks that have ended, by actor and body, with the reply if one came.
    ended: Vec<(String, Vec<u8>, Option<Vec<u8>>)>,
    /// Hold the rules on every view read again, so they hold on every transition and not only at a script's end.
    pub watching: bool,
    /// Every email the run has sent, none of which a registry actor's rows or any actor's name may hold.
    pub emails: BTreeSet<String>,
    unread: BTreeSet<(u64, String)>,
}

impl Scenario for Checks {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            Event::Answered { actor, body, reply, .. } => {
                self.ended.push((actor.clone(), body.clone(), Some(reply.clone())));
            }
            Event::NotAnswered { actor, body, .. } => self.ended.push((actor.clone(), body.clone(), None)),
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        if !self.watching {
            return Ok(());
        }
        for actor in node.actors() {
            let registry = actor == the_registry();
            if self.emails.iter().any(|email| actor.contains(email.as_str())) {
                return Err(format!("an actor's name holds a value of a unique key: {actor}"));
            }
            if !self.unread.contains(&(node.id(), actor.clone())) {
                continue;
            }
            let Some(rows) = node.rows(&actor, LOG_PREFIX)? else {
                continue;
            };
            self.unread.remove(&(node.id(), actor.clone()));
            let commits = commits_in(&actor, &rows)?;
            if registry {
                registry_holds(&actor, &commits)?;
                self.sealed(&actor, &rows)?;
            } else {
                claimer_holds(&actor, &commits)?;
            }
        }
        Ok(())
    }
}

impl Checks {
    pub fn watching() -> Self {
        Self {
            watching: true,
            ..Self::default()
        }
    }

    /// A personal value is held by a registry actor only sealed.
    fn sealed(&self, actor: &str, rows: &[temper_kernel::Row]) -> Result<(), String> {
        for email in &self.emails {
            if rows.iter().any(|(_, row)| contains(row, email.as_bytes())) {
                return Err(format!("{actor}'s log holds the personal value {email:?} in the clear"));
            }
        }
        Ok(())
    }

    /// What an ask has heard, if it has, off the list.
    pub fn take_ended(&mut self, actor: &str, body: &[u8]) -> Option<Option<Vec<u8>>> {
        let at = self
            .ended
            .iter()
            .position(|(to, sent, _)| to == actor && sent == body)?;
        Some(self.ended.remove(at).2)
    }

    /// Lets go of what the workload's tasks no longer wait for.
    pub fn take_all_ended(&mut self) -> Vec<(String, Vec<u8>, Option<Vec<u8>>)> {
        std::mem::take(&mut self.ended)
    }
}

/// One run: the simulator, what it hears, and the seed.
pub struct Run {
    pub sim: Sim<Accounts>,
    pub checks: Checks,
    pub seed: u64,
    next_attempt: u64,
}

/// A task on its way: where it asks from, and what it does next.
#[derive(Debug)]
pub struct Going {
    pub from: u64,
    pub task: ClaimedMove,
    pub step: TaskStep,
}

impl Run {
    pub const fn over(sim: Sim<Accounts>, checks: Checks, seed: u64) -> Self {
        Self {
            sim,
            checks,
            seed,
            next_attempt: 0,
        }
    }

    pub fn stop<T>(&self, message: impl Into<String>) -> Result<T, Failure> {
        Err(Failure {
            seed: self.seed,
            transition: self.sim.world().transition(),
            message: message.into(),
            trace: self.sim.trace_hash(),
        })
    }

    pub fn up(&self) -> Vec<u64> {
        self.sim.world().nodes().iter().map(NodeView::id).collect()
    }

    /// The next attempt's number, as a node counts them.
    pub const fn attempt(&mut self) -> u64 {
        self.next_attempt += 1;
        self.next_attempt
    }

    /// Time passes with every node up and its work done.
    pub fn pass(&mut self, ms: u64) -> Result<(), Failure> {
        if ms == 0 {
            return Ok(());
        }
        let up = self.up();
        self.sim.pass(ms, &up, &mut self.checks)
    }

    /// One call, with no faults drawn and no time passing unless the work needs it. Comes back with the reply, if
    /// one came.
    pub fn call(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<Option<Vec<u8>>, Failure> {
        self.checks.take_ended(actor, body);
        self.sim.send(from, actor, body, &mut self.checks)?;
        self.sim.drive(&mut self.checks, |_| true, |_| false)?;
        if self.checks.take_ended_peek(actor, body) {
            return Ok(self.checks.take_ended(actor, body).flatten());
        }
        self.pass(PAST_ANY_LEASE_MS)?;
        match self.checks.take_ended(actor, body) {
            Some(reply) => Ok(reply),
            None => self.stop(format!(
                "{actor} was asked from node {from} and its caller heard nothing"
            )),
        }
    }

    /// One call as a real node's route makes it, through the node's door, which answers some requests for an actor
    /// with no files itself. Comes back with the reply, if one came.
    pub fn through_the_door(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<Option<Vec<u8>>, Failure> {
        self.checks.take_ended(actor, body);
        self.sim.call(from, actor, body, &mut self.checks)?;
        self.sim.drive(&mut self.checks, |_| true, |_| false)?;
        if self.checks.take_ended_peek(actor, body) {
            return Ok(self.checks.take_ended(actor, body).flatten());
        }
        self.pass(PAST_ANY_LEASE_MS)?;
        match self.checks.take_ended(actor, body) {
            Some(reply) => Ok(reply),
            None => self.stop(format!(
                "{actor} was asked through the door from node {from} and its caller heard nothing"
            )),
        }
    }

    /// A call a script needs an answer to.
    pub fn ask(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<Vec<u8>, Failure> {
        match self.call(from, actor, body)? {
            Some(reply) => Ok(reply),
            None => self.stop(format!("{actor} was asked from node {from} and did not answer")),
        }
    }

    /// A task of this move.
    pub fn start(&mut self, actor: &str, request: MoveRequest) -> Result<(ClaimedMove, TaskStep), Failure> {
        self.remember(&request);
        let attempt = self.attempt();
        self.start_at(actor, request, attempt)
    }

    /// A task of this move, whose first attempt has this number.
    pub fn start_at(
        &mut self,
        actor: &str,
        request: MoveRequest,
        attempt: u64,
    ) -> Result<(ClaimedMove, TaskStep), Failure> {
        self.remember(&request);
        match ClaimedMove::start(actor, request, attempt) {
            Ok(started) => Ok(started),
            Err(why) => self.stop(format!("a task did not start: {why:?}")),
        }
    }

    fn remember(&mut self, request: &MoveRequest) {
        for (_, value) in &request.input {
            if let Value::Text(email) = value {
                self.checks.emails.insert(email.as_str().to_owned());
            }
        }
    }

    /// Takes the one ask this step is, and comes back with the reply and what the task does on hearing it.
    pub fn one_ask(
        &mut self,
        from: u64,
        task: &mut ClaimedMove,
        step: TaskStep,
    ) -> Result<(Option<Vec<u8>>, TaskStep), Failure> {
        let TaskStep::Ask { actor, body, after_ms } = step else {
            return self.stop(format!("a task had to ask, and it did {step:?}"));
        };
        self.pass(after_ms)?;
        let reply = self.call(from, &actor, &body)?;
        let next = self.heard(task, reply.as_deref())?;
        Ok((reply, next))
    }

    /// Tells a task what came back.
    pub fn heard(&self, task: &mut ClaimedMove, reply: Option<&[u8]>) -> Result<TaskStep, Failure> {
        let Some(reply) = reply else {
            return Ok(task.not_heard());
        };
        match task.heard(reply) {
            Ok(next) => Ok(next),
            Err(why) => self.stop(format!("a task could not read a reply: {why:?}")),
        }
    }

    /// Carries a task to how it ends. `None` means it can't tell.
    pub fn carry(&mut self, from: u64, task: &mut ClaimedMove, first: TaskStep) -> Result<Option<MoveReply>, Failure> {
        let mut step = first;
        for _ in 0..MOST_ASKS {
            step = match step {
                TaskStep::Answer(reply) => return Ok(Some(reply)),
                TaskStep::NoAnswer => return Ok(None),
                TaskStep::Ask { .. } => self.one_ask(from, task, step)?.1,
            };
        }
        self.stop(format!("a task was still asking after {MOST_ASKS} asks"))
    }

    /// A move through its task from node 1, which must end in an answer.
    pub fn moved(&mut self, actor: &str, request: MoveRequest) -> Result<MoveReply, Failure> {
        let (mut task, first) = self.start(actor, request)?;
        match self.carry(1, &mut task, first)? {
            Some(reply) => Ok(reply),
            None => self.stop("with no fault drawn, a task could not tell how its move ended"),
        }
    }

    /// A move a script needs to commit.
    pub fn committed(&mut self, what: &str, actor: &str, request: MoveRequest) -> Result<u64, Failure> {
        match self.moved(actor, request)? {
            MoveReply::Applied { position } => Ok(position),
            other => self.stop(format!("{what} did not commit: it answered {other:?}")),
        }
    }

    /// Several tasks at once, each asking from its own node. Every ask goes out before any moves on, so the seed
    /// decides how they meet. Comes back with how each ended, in order.
    pub fn race(&mut self, mut going: Vec<Going>) -> Result<Vec<Option<MoveReply>>, Failure> {
        let mut ended: Vec<Option<Option<MoveReply>>> = going.iter().map(|_| None).collect();
        for _ in 0..MOST_ASKS {
            let mut waiting = vec![];
            for (one, how) in going.iter_mut().zip(&mut ended) {
                match &one.step {
                    TaskStep::Answer(reply) => *how = Some(Some(reply.clone())),
                    TaskStep::NoAnswer => *how = Some(None),
                    TaskStep::Ask { actor, body, after_ms } if how.is_none() => {
                        waiting.push((one.from, actor.clone(), body.clone(), *after_ms));
                    }
                    TaskStep::Ask { .. } => {}
                }
            }
            if ended.iter().all(Option::is_some) {
                return Ok(ended.into_iter().flatten().collect());
            }
            let longest = waiting.iter().map(|ask| ask.3).max().unwrap_or(0);
            self.pass(longest)?;
            for (from, actor, body, _) in &waiting {
                self.sim.send(*from, actor, body, &mut self.checks)?;
            }
            self.sim.drive(&mut self.checks, |_| true, |_| false)?;
            if waiting
                .iter()
                .any(|(_, actor, body, _)| !self.checks.take_ended_peek(actor, body))
            {
                self.pass(PAST_ANY_LEASE_MS)?;
            }
            for at in 0..going.len() {
                let TaskStep::Ask { actor, body, .. } = going[at].step.clone() else {
                    continue;
                };
                if ended[at].is_some() {
                    continue;
                }
                let Some(reply) = self.checks.take_ended(&actor, &body) else {
                    return self.stop(format!("{actor} was asked in a race and its caller heard nothing"));
                };
                let next = self.heard(&mut going[at].task, reply.as_deref())?;
                going[at].step = next;
            }
        }
        self.stop(format!("a race was still going after {MOST_ASKS} rounds"))
    }

    /// The freshest log of this actor any node has now, read when no handler is open. An actor no one has a log
    /// of has an empty one.
    pub fn log(&self, actor: &str) -> Result<Vec<CommitRecord>, Failure> {
        let mut freshest = vec![];
        for view in self.sim.world().nodes() {
            let rows = match view.rows(actor, LOG_PREFIX) {
                Ok(Some(rows)) => rows,
                Ok(None) => continue,
                Err(why) => return self.stop(format!("{actor} on node {}: {why}", view.id())),
            };
            if rows.len() > freshest.len() {
                freshest = rows;
            }
        }
        commits_in(actor, &freshest).or_else(|why| self.stop(why))
    }

    /// The facts about claims in this actor's log, in order.
    pub fn facts(&self, actor: &str) -> Result<Vec<ClaimFact>, Failure> {
        Ok(self.log(actor)?.iter().flat_map(claims_in).collect())
    }

    /// Waits, with nothing asking, for what must come by itself.
    pub fn until(&mut self, what: &str, holds: impl Fn(&Self) -> Result<bool, Failure>) -> Result<(), Failure> {
        let mut waited = 0;
        while waited < NOTHING_ASKING_MS {
            if holds(self)? {
                return Ok(());
            }
            self.pass(LOOK_EVERY_MS)?;
            waited += LOOK_EVERY_MS;
        }
        self.stop(format!(
            "{what} had not come {NOTHING_ASKING_MS} ms on, with nothing asking"
        ))
    }

    /// The rules over every log, each on these actors: at most one record holds a value, a record's claim is in
    /// its holder's log before it, and a release comes only once its claiming actor has abandoned the claim and no
    /// record there carries it (U-1, U-3, U-4).
    pub fn logs_hold(&self, actors: &[String]) -> Result<(), Failure> {
        let registry = the_registry();
        let mut holders = BTreeMap::<String, String>::new();
        let holder_log = self.log(&registry)?;
        registry_holds(&registry, &holder_log).or_else(|why| self.stop(why))?;
        let holder_facts: Vec<ClaimFact> = holder_log.iter().flat_map(claims_in).collect();
        let mut all_carried = BTreeSet::new();
        let mut all_abandoned = BTreeSet::new();
        for actor in actors {
            let log = self.log(actor)?;
            claimer_holds(actor, &log).or_else(|why| self.stop(why))?;
            for commit in &log {
                for fact in claims_in(commit) {
                    match fact {
                        ClaimFact::Carried { claim } => {
                            let claimed = holder_facts.iter().any(|said| {
                                matches!(said, ClaimFact::Claimed { claim: asked, claiming, .. }
                                    if *asked == claim && claiming == actor)
                            });
                            if !claimed {
                                return self.stop(format!(
                                    "{actor} at {}: a record carries {claim:?}, which {registry}'s log never gave it",
                                    commit.position
                                ));
                            }
                            all_carried.insert((actor.clone(), claim));
                        }
                        ClaimFact::Abandoned { claim } => {
                            all_abandoned.insert((actor.clone(), claim));
                        }
                        _ => {}
                    }
                }
            }
            if let Some(email) = log.iter().rev().find_map(|commit| email_written(commit, actor))
                && let Some(other) = holders.insert(email.clone(), actor.clone())
            {
                return self.stop(format!("two records hold the one value {email:?}: {other} and {actor}"));
            }
        }
        for fact in &holder_facts {
            let ClaimFact::Released { claim } = fact else {
                continue;
            };
            let claiming = holder_facts.iter().find_map(|said| match said {
                ClaimFact::Claimed {
                    claim: asked, claiming, ..
                } if asked == claim => Some(claiming.clone()),
                _ => None,
            });
            let Some(claiming) = claiming else {
                return self.stop(format!("{registry} released {claim:?}, which its log never claimed"));
            };
            if !all_abandoned.contains(&(claiming.clone(), claim.clone())) {
                return self.stop(format!(
                    "{registry} released {claim:?}, which {claiming} never abandoned"
                ));
            }
            if all_carried.contains(&(claiming.clone(), claim.clone())) {
                return self.stop(format!(
                    "{registry} released {claim:?}, which a record of {claiming} carries"
                ));
            }
        }
        Ok(())
    }
}

impl Checks {
    /// Whether an ask has ended, leaving it on the list.
    pub fn take_ended_peek(&self, actor: &str, body: &[u8]) -> bool {
        self.ended.iter().any(|(to, sent, _)| to == actor && sent == body)
    }
}

/// The claims a move's first answer must name, or the run stops: it gives a value, so it can't commit before it
/// holds them, and the answer wrote nothing.
pub fn named_claims(run: &Run, what: &str, reply: Option<&[u8]>) -> Result<(u64, u64, Vec<NeededClaim>), Failure> {
    let said = reply.map(MoveReply::from_bytes);
    match said {
        Some(Ok(MoveReply::Refused {
            reason:
                RefusedFor::NeedsClaims {
                    epoch,
                    position,
                    claims,
                },
        })) => Ok((epoch, position, claims)),
        other => run.stop(format!(
            "{what} gives a value of a unique key, and must name its claims before anything else: it answered {other:?}"
        )),
    }
}

/// What a run came to.
pub fn ended(sim: &Sim<Accounts>, failure: Option<Failure>) -> Ending {
    match failure {
        Some(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
        None => Ending::passed(sim.trace_hash()),
    }
}

/// A seed's script, on nodes up with no faults drawn unless the script asks for them.
pub fn scripted(seed: u64, checks: Checks, script: fn(&mut Run) -> Result<(), Failure>) -> Ending {
    let mut checks = checks;
    // Nothing a script waits for may depend on an actor staying unloaded, and its logs are read where they are.
    let options = Options {
        idle_ms: 10 * NOTHING_ASKING_MS,
        ..Options::default()
    };
    let sim = match Sim::<Accounts>::start(seed, options, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let mut run = Run::over(sim, checks, seed);
    let went = script(&mut run);
    ended(&run.sim, went.err())
}
