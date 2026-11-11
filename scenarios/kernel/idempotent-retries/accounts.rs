//! What the scenarios of idempotent retries share (S-COMMIT-03): a small real app, the real machine serving it
//! through the simulator, and each node's view of each actor's log and dedup index.
//!
//! An account is an actor of its own. Depositing shows in its balance, so a write that ran twice shows twice.
//! Its timers run, with short waits, and its messages and intents are carried out from their commit (S-WORK-05),
//! so a message's outcome takes a position of its sender's log when it comes back, and what a later move fills
//! depends on when that was.
//!
//! A deploy here is a real one, through the app's control actor ([`Script::deploy`]), and then every node starts again,
//! since beyond one node the barrier waits on `cluster-and-barrier`, so a node that holds no control actor hears of it at
//! its next start.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::action::{Action, Effect, FollowOn, OutcomePaths, Require, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::kinds::{App, Sentence};
use temper_ir::limits::KERNEL_DIGEST;
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_ir::verdict_record::THIS_RELEASE;
use temper_kernel::MakesMachine;
use temper_kernel::commit::{
    CommitKey, CommitRecord, Conditional, MachineFrom, MoveReply, MoveRequest, MoveTable, Serving,
};
use temper_kernel::control::{AdmissionOutcome, CONTROL_ACTOR, ControlReply, ControlRequest};
use temper_kernel::dedup::{DEDUP_PREFIX, DedupEntry};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::served::HeldBundle;
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, Step, World};
use temper_step::TransitionTable;

use crate::Ending;

/// The hash of the bundle a holder serves before the deploy, and the one it serves after.
pub const BUNDLE_BEFORE: &str = "5e4d3c2b1a09f8e7d6c5b4a3928170f65e4d3c2b1a09f8e7d6c5b4a3928170f6";
const BUNDLE_AFTER: &str = "6f5e4d3c2b1a09f8e7d6c5b4a39281706f5e4d3c2b1a09f8e7d6c5b4a3928170";
/// How long after the move that arms it `settle` comes due.
const SETTLES_IN_MS: u64 = 2_000;
/// How long after the move that arms it `tick` or `tock` comes due.
const TICKS_IN_MS: u64 = 1_000;
/// How many ticks apply before the next is refused, which ends the chain.
pub const TICKS: i128 = 4;
/// Past the longest lease a seed can draw.
pub const PAST_ANY_LEASE_MS: u64 = 25_000;
/// What a deposit or a withdrawal's `memo` says.
const MEMO: &str = "a memo";
/// A run under a scenario's faults, after its script.
const STEPS_UNDER_FAULTS: usize = 3_000;
/// How many times a script sends what got no answer, each after a lease has passed.
const SENDS: usize = 5;
/// How long a script looks for what a timer's fire should leave, a little at a time, before it says so.
const WAITS: usize = 120;
const WAIT_MS: u64 = 1_000;
/// How long a script waits for a deploy's answer, a little at a time.
const DEPLOY_WAITS: usize = 240;
const DEPLOY_WAIT_MS: u64 = 1_000;

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

pub fn int(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

fn field(called: &str, ty: Type, initial: Option<Value>) -> Field {
    Field {
        name: name(called),
        ty,
        index: false,
        server_derived: false,
        personal_to: None,
        initial,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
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

fn this(called: &str) -> Expr {
    Expr::Field {
        of: Box::new(Expr::This),
        record: name("Account"),
        field: name(called),
    }
}

fn sum(op: BinaryOp, one: Expr, two: Expr) -> Expr {
    Expr::Binary(op, Box::new(one), Box::new(two))
}

fn input(key: &str) -> Expr {
    Expr::Input(name(key))
}

fn seen_now() -> Effect {
    set("seen", Expr::Context(Context::Now))
}

fn arm(timer: &str) -> FollowOn {
    FollowOn::ArmTimer {
        timer: name(timer),
        input: Default::default(),
    }
}

/// The message `Tell` and `Everything` leave in their commit.
fn tell() -> FollowOn {
    FollowOn::Message {
        action: name("Touch"),
        to: Expr::Literal(Value::Id {
            record: name("Account"),
            id: OpaqueId::new("told".to_owned()),
        }),
        input: Default::default(),
        paths: OutcomePaths::default(),
    }
}

fn touch_later() -> FollowOn {
    FollowOn::Intent {
        action: name("Touch"),
        on: Target::This,
        input: Default::default(),
    }
}

fn action(
    called: &str,
    sources: Sources,
    keys: &[(&str, Type)],
    effects: Vec<Effect>,
    follow: Vec<FollowOn>,
) -> Action {
    Action {
        name: name(called),
        record: name("Account"),
        sources,
        input: InputSchema {
            keys: keys
                .iter()
                .map(|(key, ty)| InputKey {
                    name: name(key),
                    ty: ty.clone(),
                    source: InputSource::Caller,
                })
                .collect(),
        },
        guard: vec![],
        effects,
        follow_ons: follow,
        published: false,
        sentence: None,
    }
}

fn timer(called: &str, after_ms: u64, fires: &str) -> Timer {
    Timer {
        name: name(called),
        record: name("Account"),
        when: TimerWhen::Wait {
            after: Expr::Literal(Value::Milliseconds(Int::from_i128(i128::from(after_ms)))),
        },
        fires: name(fires),
    }
}

/// A tick, up to the last, and the timer it arms next.
fn tick(called: &str, next: &str) -> Action {
    let mut tick = action(
        called,
        Sources::Statuses(vec![name("Open")]),
        &[],
        vec![set("ticks", sum(BinaryOp::Add, this("ticks"), Expr::Literal(int(1))))],
        vec![arm(next)],
    );
    tick.guard = vec![Require {
        condition: sum(BinaryOp::Less, this("ticks"), Expr::Literal(int(TICKS))),
        sentence: Sentence("an account ticks a few times and stops".into()),
    }];
    tick
}

/// The app. `memo` says whether a deposit still takes a memo, which the version after the deploy does not.
fn app(memo: bool) -> App {
    let open = || Sources::Statuses(vec![name("Open")]);
    let money: &[(&str, Type)] = &[("amount", Type::Int), ("memo", Type::Text)];
    let deposit_keys: &[(&str, Type)] = if memo { money } else { &money[..1] };
    let actions = vec![
        action(
            "Open",
            Sources::Absent,
            &[],
            vec![set("status", status("Open")), seen_now()],
            vec![],
        ),
        action(
            "Deposit",
            open(),
            deposit_keys,
            vec![set("balance", sum(BinaryOp::Add, this("balance"), input("amount")))],
            vec![],
        ),
        action(
            "Withdraw",
            open(),
            money,
            vec![set(
                "balance",
                sum(BinaryOp::Subtract, this("balance"), input("amount")),
            )],
            vec![],
        ),
        action("Touch", open(), &[], vec![seen_now()], vec![]),
        action("Close", open(), &[], vec![set("status", status("Closed"))], vec![]),
        action("Tell", open(), &[], vec![seen_now()], vec![tell()]),
        action(
            "Everything",
            open(),
            &[],
            vec![seen_now()],
            vec![arm("settle"), tell(), touch_later()],
        ),
        action("StartSettling", open(), &[], vec![seen_now()], vec![arm("settle")]),
        action(
            "Settled",
            open(),
            &[],
            vec![set(
                "balance",
                sum(BinaryOp::Add, this("balance"), Expr::Literal(int(1))),
            )],
            vec![],
        ),
        action("StartTicking", open(), &[], vec![seen_now()], vec![arm("tick")]),
        tick("Ticked", "tock"),
        tick("Tocked", "tick"),
    ];
    let everyone = |who: CallerKind| Statement {
        decision: Decision::Permit,
        who: Who::Caller(who),
        what: What::Moves {
            record: RecordRef(name("Account")),
            actions: actions.iter().map(|action| ActionRef(action.name.clone())).collect(),
        },
        condition: None,
    };
    let statements = vec![everyone(CallerKind::Person), everyone(CallerKind::AgentForPerson)];
    let statuses = Type::Sum(["Open", "Closed"].iter().map(|status| (name(status), None)).collect());
    App {
        records: vec![Record {
            name: name("Account"),
            fields: vec![
                field("status", statuses, None),
                field("seen", Type::Time, None),
                field("balance", Type::Int, Some(int(0))),
                field("ticks", Type::Int, Some(int(0))),
            ],
            status: name("status"),
            status_sentences: Default::default(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements,
        },
        actions,
        rules: vec![],
        timers: vec![
            timer("settle", SETTLES_IN_MS, "Settled"),
            timer("tick", TICKS_IN_MS, "Ticked"),
            timer("tock", TICKS_IN_MS, "Tocked"),
        ],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

/// Which app the one real machine serves, in a run that deploys nothing.
#[derive(Debug)]
pub struct Accounts;
impl MoveTable for Accounts {
    fn table() -> TransitionTable {
        TransitionTable::new(app(true))
    }
    fn serving() -> Serving {
        Serving {
            bundle: BUNDLE_BEFORE.to_owned(),
            control_position: 1,
        }
    }
}

/// What a node holds of this app in a run that deploys: the version before, and the one after.
pub fn both_versions() -> HeldBundle {
    let serving = Serving {
        bundle: BUNDLE_BEFORE.to_owned(),
        control_position: 0,
    };
    HeldBundle::of(app(true), serving).also_holds(BUNDLE_AFTER, app(false))
}
pub type AccountsMachine = MachineFrom<Accounts>;

/// What the door verified for the caller these scenarios mostly are.
pub fn alice() -> Principal {
    Principal::verified(CallerKind::Person, OpaqueId::new("alice".to_owned()), None)
}

/// Another caller, who may know or guess alice's keys.
pub fn bob() -> Principal {
    Principal::verified(CallerKind::Person, OpaqueId::new("bob".to_owned()), None)
}

/// A move of this action on this account under this key, with no params.
pub fn plain(called: &str, account: &str, key: &str) -> MoveRequest {
    MoveRequest {
        action: name(called),
        record: OpaqueId::new(account.to_owned()),
        input: vec![],
        principal: alice(),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
    }
}

/// A deposit or a withdrawal of this much.
pub fn money(called: &str, account: &str, key: &str, amount: i128) -> MoveRequest {
    MoveRequest {
        input: vec![
            ("amount".to_owned(), int(amount)),
            ("memo".to_owned(), Value::Text(MEMO.into())),
        ],
        ..plain(called, account, key)
    }
}

pub fn body_of(request: &MoveRequest) -> Vec<u8> {
    request.to_bytes().expect("a request of this app has a form")
}

pub fn conditional_body(conditional: &Conditional) -> Vec<u8> {
    conditional.to_bytes().expect("a request of this app has a form")
}

/// The request this body asks, however it is sent: `None` for what is no write of a caller.
pub fn asked_write(body: &[u8]) -> Option<MoveRequest> {
    let conditional = Conditional::from_bytes(body).map(|conditional| conditional.request);
    conditional.or_else(|_| MoveRequest::from_bytes(body)).ok()
}

/// A digest as text, as a caller who has learnt it may send it for a key.
pub fn as_text(key: &CommitKey) -> String {
    match key {
        CommitKey::Kernel(digest) => digest.iter().map(|byte| format!("{byte:02x}")).collect(),
        CommitKey::Caller(key) => key.clone(),
    }
}

/// A time as a number, to compare two of them by how far apart they are.
pub fn millis(time: &Time) -> i128 {
    let magnitude = time.0.magnitude().iter();
    let value = magnitude.fold(0_i128, |total, byte| total * 256 + i128::from(*byte));
    if time.0.is_negative() { -value } else { value }
}

/// How long a kernel key must be.
pub fn kernel_key_bytes() -> usize {
    usize::try_from(KERNEL_DIGEST.value().0).expect("a key's length is small")
}

/// One node's committed view of one actor's log and dedup index.
#[derive(Clone, Debug)]
pub struct LogView {
    pub node: u64,
    pub actor: String,
    pub commits: Vec<CommitRecord>,
    /// Each commit's row as it is stored, beside it.
    pub rows: Vec<Vec<u8>>,
    pub index: Vec<DedupEntry>,
}
impl LogView {
    fn read(node: &NodeView<'_>, actor: &str) -> Result<Option<Self>, String> {
        let (Some(rows), Some(index)) = (node.rows(actor, LOG_PREFIX)?, node.rows(actor, DEDUP_PREFIX)?) else {
            return Ok(None);
        };
        let here = format!("{actor} on node {}", node.id());
        let commit = |(_, row): &(Vec<u8>, Vec<u8>)| {
            CommitRecord::from_row(row).map_err(|why| format!("{here}: a row of its log does not read: {why:?}"))
        };
        let entry = |(_, row): &(Vec<u8>, Vec<u8>)| {
            DedupEntry::from_row(row).map_err(|why| format!("{here}: a row of its index does not read: {why:?}"))
        };
        Ok(Some(Self {
            node: node.id(),
            actor: actor.to_owned(),
            commits: rows.iter().map(commit).collect::<Result<_, _>>()?,
            rows: rows.into_iter().map(|(_, row)| row).collect(),
            index: index.iter().map(entry).collect::<Result<_, _>>()?,
        }))
    }

    /// Where a failure is, to say so.
    pub fn at(&self, commit: &CommitRecord) -> String {
        format!(
            "{} on node {}, {} at position {}",
            self.actor,
            self.node,
            commit.action.as_str(),
            commit.position
        )
    }

    pub fn commit_at(&self, position: u64) -> Option<&CommitRecord> {
        self.commits.iter().find(|commit| commit.position == position)
    }

    /// The field as the last commit that wrote the account left it.
    pub fn field(&self, called: &str) -> Option<&Value> {
        let written = self.commits.iter().rev().flat_map(|commit| &commit.written);
        written.into_iter().find_map(|record| record.fields.get(&name(called)))
    }

    /// What a repeat of this key is answered from: its latest commit's entry, as folding the log gives it.
    pub fn entry(&self, key: &CommitKey) -> Option<&DedupEntry> {
        self.index.iter().rev().find(|entry| entry.key == *key)
    }

    /// Inside the window a key is in one commit of a log, however often it was sent.
    pub fn one_commit_per_key(&self) -> Result<(), String> {
        let mut first = BTreeMap::new();
        for commit in &self.commits {
            if let Some(earlier) = first.insert(&commit.key, commit.position) {
                return Err(format!(
                    "{}: its key {:?} is already in the commit at {earlier}",
                    self.at(commit),
                    commit.key
                ));
            }
        }
        Ok(())
    }
}

/// What each scenario holds, wherever it looks. An `Err` ends the run as a failure.
pub trait Rule {
    /// The rule, on a view that may have changed since it last looked.
    fn view(&mut self, _view: &LogView) -> Result<(), String> {
        Ok(())
    }
    /// Hears each event, before it looks at any view.
    fn heard(&mut self, _event: &Event) -> Result<(), String> {
        Ok(())
    }
    /// The next request of the seed's workload, once the script is done.
    fn next(&mut self, _rng: &mut Schedule) -> Option<Request> {
        None
    }
}

/// A scenario that holds a [`Rule`] on every node's view of every log, read again on each transition that
/// ends a run or a restore there.
#[derive(Debug)]
pub struct Views<R> {
    pub rule: R,
    unread: BTreeSet<(u64, String)>,
    /// The longest view read of each actor's log, the last of those if there are several, which an actor gone
    /// idle and unloaded leaves for a script to read.
    latest: BTreeMap<String, LogView>,
    asking: Vec<u8>,
    reply: Option<Vec<u8>>,
    not_answered: Option<String>,
}
impl<R: Rule> Scenario for Views<R> {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.rule.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        self.rule.heard(event)?;
        match event {
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            Event::Answered { body, reply, .. } if *body == self.asking => self.reply = Some(reply.clone()),
            Event::NotAnswered { body, error, .. } if *body == self.asking => self.not_answered = Some(error.clone()),
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if !self.unread.contains(&(node.id(), actor.clone())) {
                continue;
            }
            if let Some(view) = LogView::read(node, &actor)? {
                self.unread.remove(&(node.id(), actor.clone()));
                self.rule.view(&view)?;
                if self
                    .latest
                    .get(&actor)
                    .is_none_or(|held| held.commits.len() <= view.commits.len())
                {
                    self.latest.insert(actor, view);
                }
            }
        }
        Ok(())
    }
}

/// What a scenario runs on a [`Script`].
type ScriptOf<R> = fn(&mut Script<'_, R>) -> Result<(), Failure>;

/// A reply, or what a caller was told last.
type Answer = Result<MoveReply, String>;

/// A scenario's script: a run with no fault drawn, whose moves always get where they are going.
pub struct Script<'a, R> {
    pub sim: &'a mut Sim<AccountsMachine>,
    pub checks: &'a mut Views<R>,
    pub seed: u64,
    /// The seed's faults are over, so bringing a node back takes nothing from the run.
    faults_ended: bool,
}
impl<R: Rule> Script<'_, R> {
    /// A script stopped on this.
    pub fn failed(&self, message: String) -> Failure {
        Failure {
            seed: self.seed,
            transition: self.sim.world().transition(),
            message,
            trace: self.sim.trace_hash(),
        }
    }

    pub fn require(&self, holds: bool, message: impl FnOnce() -> String) -> Result<(), Failure> {
        if holds { Ok(()) } else { Err(self.failed(message())) }
    }

    fn nodes_up(&self) -> Vec<u64> {
        self.sim.world().nodes().iter().map(NodeView::id).collect()
    }

    /// Time passes on the nodes up until any lease of a node that is gone has run out.
    pub fn lease_runs_out(&mut self) -> Result<(), Failure> {
        let up = self.nodes_up();
        self.sim.pass(PAST_ANY_LEASE_MS, &up, self.checks)
    }

    /// This much time passes on every node up, with their timers run.
    pub fn time_passes(&mut self, ms: u64) -> Result<(), Failure> {
        let up = self.nodes_up();
        self.sim.pass(ms, &up, self.checks)
    }

    /// One request of the app's control actor, as a caller goes on asking until it hears.
    fn of_control(&mut self, request: &ControlRequest) -> Result<ControlReply, Failure> {
        let Ok(body) = request.to_bytes() else {
            return Err(self.failed("a control request has no form".to_owned()));
        };
        self.checks.asking = body.clone();
        for _ in 0..SENDS {
            self.checks.reply = None;
            self.checks.not_answered = None;
            let up = self.nodes_up();
            let from = up.first().copied().unwrap_or(1);
            self.sim.send(from, CONTROL_ACTOR, &body, self.checks)?;
            self.sim.drive(self.checks, |_| true, |_| false)?;
            if self.checks.reply.is_none() && self.checks.not_answered.is_none() {
                self.lease_runs_out()?;
            }
            if let Some(reply) = self.checks.reply.take() {
                return ControlReply::from_bytes(&reply)
                    .map_err(|why| self.failed(format!("a control actor's reply does not read: {why:?}")));
            }
            self.lease_runs_out()?;
        }
        Err(self.failed(format!("{request:?} was asked {SENDS} times and never answered")))
    }

    /// The deploy, through the app's control actor as far as its commit, and every node starts again. Its answer waits on a
    /// barrier across nodes, which this cluster of three doesn't have yet (`docs/NOT-WIRED.md`). The verdict is what
    /// admission's tools wrote of it, made beforehand and read as a store holds it.
    pub fn deploy(&mut self) -> Result<(), Failure> {
        let person = Principal::verified(
            CallerKind::Person,
            OpaqueId::new("the-deployer".to_owned()),
            Some(OpaqueId::new("the-deployer".to_owned())),
        );
        let versions = THIS_RELEASE;
        let propose = ControlRequest::Propose {
            bundle: BUNDLE_AFTER.to_owned(),
            parent: BUNDLE_BEFORE.to_owned(),
            principal: person.clone(),
            key: "propose-the-version-after".to_owned(),
        };
        let ControlReply::Proposed { position: proposal } = self.of_control(&propose)? else {
            return Err(self.failed("a proposal of the version after was not journaled".to_owned()));
        };
        let bundle = BUNDLE_AFTER;
        let verdict = format!(
            "temper-verdict\nbundle {bundle}\nkernel {}\nverifier {}\nproof-checker {}\nreviewer {}\nbudget {}\n\
         tool z3 4.13.0 0000000000000000000000000000000000000000000000000000000000000000\ntrusted-base rustc\nnot-yet-proven the-step\nend\n",
            versions.kernel, versions.verifier, versions.proof_checker, versions.reviewer, versions.calibration
        );
        let end = ControlRequest::EndAdmission { proposal, verdict };
        if !matches!(
            self.of_control(&end)?,
            ControlReply::Admission {
                outcome: AdmissionOutcome::Admitted
            }
        ) {
            return Err(
                self.failed("a verdict that admits the version after did not end its admission Admitted".to_owned())
            );
        }
        let deploy = ControlRequest::Deploy {
            proposal,
            principal: person,
            key: "deploy-the-version-after".to_owned(),
        };
        let ControlReply::Committed { .. } = self.of_control(&deploy)? else {
            return Err(self.failed("a deploy of an admitted version did not commit".to_owned()));
        };
        for node in self.nodes_up() {
            self.sim.apply(Step::Crash(node), self.checks)?;
        }
        self.sim.quiet(self.checks)
    }

    /// The deploy as [`Self::deploy`] makes it, but waited for as far as its answer before every node starts again, as
    /// it was before dd406550b: the barrier answers a deploy once each node serving the app has adopted it or lost its
    /// lease (S-EVOLVE-03). On a cluster of three it is not answered on some seeds, DST finding 166, so only a
    /// known-failing scenario asks for it.
    pub fn deploy_answered(&mut self) -> Result<(), Failure> {
        let person = Principal::verified(
            CallerKind::Person,
            OpaqueId::new("the-deployer".to_owned()),
            Some(OpaqueId::new("the-deployer".to_owned())),
        );
        let versions = THIS_RELEASE;
        let propose = ControlRequest::Propose {
            bundle: BUNDLE_AFTER.to_owned(),
            parent: BUNDLE_BEFORE.to_owned(),
            principal: person.clone(),
            key: "propose-the-version-after".to_owned(),
        };
        let ControlReply::Proposed { position: proposal } = self.of_control(&propose)? else {
            return Err(self.failed("a proposal of the version after was not journaled".to_owned()));
        };
        let bundle = BUNDLE_AFTER;
        let verdict = format!(
            "temper-verdict\nbundle {bundle}\nkernel {}\nverifier {}\nproof-checker {}\nreviewer {}\nbudget {}\n\
         tool z3 4.13.0 0000000000000000000000000000000000000000000000000000000000000000\ntrusted-base rustc\nnot-yet-proven the-step\nend\n",
            versions.kernel, versions.verifier, versions.proof_checker, versions.reviewer, versions.calibration
        );
        let end = ControlRequest::EndAdmission { proposal, verdict };
        if !matches!(
            self.of_control(&end)?,
            ControlReply::Admission {
                outcome: AdmissionOutcome::Admitted
            }
        ) {
            return Err(
                self.failed("a verdict that admits the version after did not end its admission Admitted".to_owned())
            );
        }
        let deploy = ControlRequest::Deploy {
            proposal,
            principal: person,
            key: "deploy-the-version-after".to_owned(),
        };
        let ControlReply::Committed { position } = self.of_control(&deploy)? else {
            return Err(self.failed("a deploy of an admitted version did not commit".to_owned()));
        };
        let mut answered = false;
        for _ in 0..DEPLOY_WAITS {
            match self.of_control(&ControlRequest::AnswerOf { deploy: position })? {
                ControlReply::Answered { .. } => {
                    answered = true;
                    break;
                }
                ControlReply::Waiting { .. } => self.time_passes(DEPLOY_WAIT_MS)?,
                other => return Err(self.failed(format!("a deploy's answer was asked for: {other:?}"))),
            }
        }
        if !answered {
            return Err(self.failed("the deploy of the version after was never answered".to_owned()));
        }
        for node in self.nodes_up() {
            self.sim.apply(Step::Crash(node), self.checks)?;
        }
        self.sim.quiet(self.checks)
    }

    /// The answer to this body, sent from this node, and sent again from others if no answer came, as any caller
    /// would. `Err` holds what it was told last.
    fn answer(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<Answer, Failure> {
        let mut said = "nothing".to_owned();
        self.checks.asking = body.to_vec();
        for ask in 0..SENDS {
            self.checks.reply = None;
            self.checks.not_answered = None;
            // A node on its way down answers nothing, so a caller goes on to another.
            let up = self.nodes_up();
            let others = up.iter().filter(|node| **node != from).cycle().nth(ask);
            let via = if ask == 0 {
                from
            } else {
                others.copied().unwrap_or(from)
            };
            self.sim.send(via, actor, body, self.checks)?;
            self.sim.drive(self.checks, |_| true, |_| false)?;
            if self.checks.reply.is_none() && self.checks.not_answered.is_none() {
                self.lease_runs_out()?;
            }
            if let Some(reply) = self.checks.reply.take() {
                let read = MoveReply::from_bytes(&reply);
                return read
                    .map(Ok)
                    .map_err(|why| self.failed(format!("{actor}'s reply does not read: {why:?}")));
            }
            said = self.checks.not_answered.take().unwrap_or(said);
            if self.faults_ended {
                self.sim.quiet(self.checks)?;
            } else {
                self.lease_runs_out()?;
            }
        }
        Ok(Err(said))
    }

    /// The answer to this body. A script's moves get where they are going, so no answer stops it.
    pub fn ask(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<MoveReply, Failure> {
        let answer = self.answer(from, actor, body)?;
        answer.map_err(|said| self.failed(format!("{actor} was asked from node {from} and said {said}")))
    }

    /// The answer to this body, if one comes. Whether an actor comes back after every fault is the host's fact
    /// (S-LOG-06), so what a last look holds is what an answer says.
    pub fn ask_if_it_answers(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<Option<MoveReply>, Failure> {
        Ok(self.answer(from, actor, body)?.ok())
    }

    /// The answer to this body must be this one.
    pub fn expect(
        &mut self,
        what: &str,
        (from, actor): (u64, &str),
        body: &[u8],
        wanted: &MoveReply,
    ) -> Result<(), Failure> {
        let reply = self.ask(from, actor, body)?;
        self.require(reply == *wanted, || {
            format!("{what}, from node {from}: {actor} answered {reply:?}, and must answer {wanted:?}")
        })
    }

    /// This body must apply at the next position after `after`, and that position comes back. Only the outcome of a
    /// message a commit up to `after` sent may come between, since it takes a position of its sender's log when it
    /// comes back (S-WORK-05). Any other commit there, a position skipped, or one message's outcome twice, is a move
    /// nobody made.
    pub fn applies_next(
        &mut self,
        what: &str,
        (from, actor): (u64, &str),
        body: &[u8],
        after: u64,
    ) -> Result<u64, Failure> {
        let reply = self.ask(from, actor, body)?;
        let MoveReply::Applied { position } = reply else {
            return Err(self.failed(format!(
                "{what}, from node {from}: {actor} answered {reply:?}, and must apply next after {after}"
            )));
        };
        let log = self.log(actor)?;
        let between: Vec<&CommitRecord> = log
            .commits
            .iter()
            .filter(|commit| commit.position > after && commit.position < position)
            .collect();
        let sent_up_to_after = |commit: &&CommitRecord| {
            commit.message_outcome.as_ref().is_some_and(|outcome| {
                outcome.sent_at <= after
                    && log.commit_at(outcome.sent_at).is_some_and(|sender| {
                        usize::try_from(outcome.step).is_ok_and(|step| step < sender.follow_ons.len())
                    })
            })
        };
        let outcomes = log.commits.iter().filter(|commit| commit.position < position);
        let outcomes: Vec<(u64, u64)> = outcomes
            .filter_map(|commit| commit.message_outcome.as_ref())
            .map(|outcome| (outcome.sent_at, outcome.step))
            .collect();
        let once_each = outcomes.iter().collect::<BTreeSet<_>>().len() == outcomes.len();
        let filled = |between: u64| between + 1 == position - after;
        let next = position > after && u64::try_from(between.len()).is_ok_and(filled);
        self.require(next && between.iter().all(sent_up_to_after) && once_each, || {
            format!(
                "{what}, from node {from}: {actor} applied it at {position}, and after {after} its log holds {:?}",
                between
                    .iter()
                    .map(|commit| (commit.position, commit.action.as_str(), &commit.message_outcome))
                    .collect::<Vec<_>>()
            )
        })?;
        Ok(position)
    }

    /// The log of this actor as its holder last left it.
    pub fn log(&self, actor: &str) -> Result<LogView, Failure> {
        let view = self.checks.latest.get(actor).cloned();
        view.ok_or_else(|| self.failed(format!("no node has shown a log of {actor}")))
    }

    /// Time passes until the log of this actor shows what a timer's fire should leave.
    pub fn log_once(&mut self, actor: &str, what: &str, shows: impl Fn(&LogView) -> bool) -> Result<LogView, Failure> {
        for _ in 0..WAITS {
            self.time_passes(WAIT_MS)?;
            if let Ok(log) = self.log(actor)
                && shows(&log)
            {
                return Ok(log);
            }
        }
        Err(self.failed(format!(
            "{what} never showed in the log of {actor}: {:?}",
            self.log(actor)
        )))
    }
}

/// Runs a seed's script, then the rule under the seed's faults for the rest of the run, then a last look with
/// the faults ended. A seed that cannot even boot its nodes is a crash of the simulator, and no failed assertion.
pub fn script_faults_last_look<R: Rule>(
    seed: u64,
    rule: R,
    script: ScriptOf<R>,
    last_look: Option<ScriptOf<R>>,
) -> Ending {
    holding_script_faults_last_look(seed, None, rule, script, last_look)
}

/// The same, on nodes that hold this of the app, as a run that deploys needs.
pub fn holding_script_faults_last_look<R: Rule>(
    seed: u64,
    bundle: Option<HeldBundle>,
    rule: R,
    script: ScriptOf<R>,
    last_look: Option<ScriptOf<R>>,
) -> Ending {
    let options = Options {
        steps: STEPS_UNDER_FAULTS,
        bundle,
        ..Options::default()
    };
    let mut checks = Views {
        rule,
        unread: BTreeSet::new(),
        latest: BTreeMap::new(),
        asking: vec![],
        reply: None,
        not_answered: None,
    };
    let mut sim = match Sim::<AccountsMachine>::start(seed, options, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => panic!("seed {seed} did not boot: {}", failure.message),
    };
    let mut scripted = Script {
        sim: &mut sim,
        checks: &mut checks,
        seed,
        faults_ended: false,
    };
    let went = script(&mut scripted).and_then(|()| {
        let Script { sim, checks, .. } = &mut scripted;
        sim.run(*checks)?;
        let Some(last_look) = last_look else { return Ok(()) };
        sim.quiet(*checks)?;
        scripted.faults_ended = true;
        last_look(&mut scripted)
    });
    ended(&sim, went.err())
}

/// What a run came to, for a machine `MachineFrom` makes, the failure in it if there was one.
fn ended<M: MakesMachine>(sim: &Sim<M>, failure: Option<Failure>) -> Ending {
    match failure {
        Some(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
        None => Ending::passed(sim.trace_hash()),
    }
}

/// A seed's script, then the rule under the seed's faults for the rest of the run.
pub fn script_then_faults<R: Rule>(seed: u64, rule: R, script: ScriptOf<R>) -> Ending {
    script_faults_last_look(seed, rule, script, None)
}

/// A seed's writes under faults: new ones, and repeats of what was sent, whatever became of it.
#[derive(Debug, Default)]
pub struct Writes {
    made: u64,
    pub sent: Vec<Request>,
}
impl Writes {
    /// A repeat one time in three, or else the write `make` makes of the next number.
    pub fn next(&mut self, rng: &mut Schedule, make: impl FnOnce(&mut Schedule, u64) -> Request) -> Request {
        if !self.sent.is_empty() && rng.choose(3) == 0 {
            return self.sent[rng.choose(self.sent.len())].clone();
        }
        self.made += 1;
        let request = make(rng, self.made);
        self.sent.push(request.clone());
        request
    }
}

pub fn request_of(request: &MoveRequest) -> Request {
    Request {
        actor: request.record.as_str().to_owned(),
        body: body_of(request),
    }
}

/// The receipt each key on each actor got first, held against every later answer to that key.
#[derive(Debug, Default)]
pub struct FirstReceipts {
    pub first: BTreeMap<(String, String), u64>,
}
impl FirstReceipts {
    pub fn heard(&mut self, event: &Event) -> Result<(), String> {
        let Event::Answered { actor, body, reply, .. } = event else {
            return Ok(());
        };
        let Some(asked) = asked_write(body) else {
            return Ok(());
        };
        let reply = MoveReply::from_bytes(reply).map_err(|why| format!("{actor}'s reply does not read: {why:?}"))?;
        let at = (actor.clone(), asked.key.clone());
        let position = match (reply, self.first.get(&at)) {
            (MoveReply::Refused { reason }, Some(first)) => {
                return Err(format!(
                    "a repeat of {:?} on {actor}, first committed at {first}, was refused: {reason:?}",
                    asked.key
                ));
            }
            (MoveReply::Refused { .. }, None) => return Ok(()),
            (MoveReply::Applied { position } | MoveReply::Replayed { position }, _) => position,
        };
        match self.first.get(&at) {
            Some(first) if *first != position => Err(format!(
                "a repeat of {:?} on {actor} got position {position}, and its first receipt names {first}",
                asked.key
            )),
            Some(_) => Ok(()),
            None => {
                self.first.insert(at, position);
                Ok(())
            }
        }
    }
}
