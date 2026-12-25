//! `policy-first-tie walk [rule ...]`: seeded walks of the policy-first model, each step asked of the production machine a node
//! makes for an app's actor too (`MachineFrom`, so `PlatformMachine` over `ServedMachine` over `MoveMachine`), under its Cedar
//! authorizer (`temper_policy::CedarAuthorizer`), over rows in memory. At each step the two must agree on what each caller hears of a write,
//! an ask and a read, and on what was written. Then each rule named is taken out of the model in turn, and the walks must find
//! the two apart, so a rule named is one these walks hold the code to. `README.md` says what this reaches and what it doesn't.
#[path = "../../kernel/stateright/policy-first/src/model.rs"]
mod model;
#[path = "../../kernel/stateright/policy-first/src/props.rs"]
mod props;

use model::{Act, Answer, CALLERS, Caller, Input, PolicyFirst, ReadAnswer, Request, State, Step, requests};
use small::Small;
use stateright::Model;
use std::collections::BTreeMap;
use std::process::ExitCode;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr, UnaryOp};
use temper_ir::kinds::policy::{ActionRef, Decision, Grantable, GroupRef, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::App;
use temper_ir::limits::Count;
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::asked::{AskedAnswer, AskedMove};
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::{Conditional, MachineFrom, MoveReply, MoveRequest, MoveTable, RefusedFor, Serving};
use temper_kernel::outcome::{CallEnded, FailureCode, ReadOutcome, ReadRequest, WriteOutcome, read_outcome, write_outcome};
use temper_kernel::policy::{Authority, HeldGrant, Authorizer};
use temper_kernel::scope::mint_running;
use temper_kernel::{ActorMachine, MachineError, MakesMachine, Row, Txn};
use temper_policy::CedarAuthorizer;
use temper_step::TransitionTable;

const WALKS: u64 = 40;
const LONGEST_WALK: usize = 30;
/// Requests asked of both on every state a walk reaches, drawn from all the model sends.
const PROBES: usize = 16;
/// The model's default size, and a longer one, so a walk goes on past a repeat whose record moved twice.
const SIZES: [(&str, &[(&str, u32)]); 2] = [("default", &[]), ("long", &[("MAX_LOG", 6), ("MAX_GRANT_CHANGES", 4)])];
const RECORD: &str = "Rec";
const ID: &str = "rec-1";
const TENANT: u128 = 7;
const APP: u128 = 1;
/// What one evaluation may spend here. A plain request spends tens, and `Input::Deep` carries `DEEP` values, past it.
const BUDGET: u64 = 400;
const DEEP: usize = 600;
/// What the walks must reach at the least: commits, commits a task asked first, receipts, key conflicts, stale pins, policy
/// refusals, engine errors and records not there. About a third of what they reached when this was written, on these seeds.
const FLOOR: [usize; 8] = [80, 5, 230, 990, 22, 2900, 2180, 54];

/// The transaction, at the seam: the rows a holder has, at the epoch it holds. It's what the runtime gives a handler, in memory.
#[derive(Clone, Default, PartialEq)]
struct Rows {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    epoch: u64,
}

impl Txn for Rows {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        1_000
    }
    fn epoch(&self) -> u64 {
        self.epoch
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
        let under = self.rows.iter().filter(|(key, _)| key.starts_with(prefix) && key.as_slice() >= start);
        Ok(under.take(most).map(|(key, value)| (key.clone(), value.clone())).collect())
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(&mut self, _name: &str, _deadline_ms: u64, _payload: &[u8], _retries: u32) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _name: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name here is a name")
}

fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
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

fn status(variant: &str) -> Expr {
    Expr::Variant { name: name(variant), payload: None }
}

fn set(called: &str, value: Expr) -> Effect {
    Effect::Set { on: Target::This, field: name(called), value }
}

fn optional(of: Type) -> Type {
    Type::Sum([(name("None"), None), (name("Some"), Some(of))].into_iter().collect())
}

fn key(called: &str, ty: Type) -> InputKey {
    InputKey { name: name(called), ty, source: InputSource::Caller }
}

fn action(called: &str, sources: Sources, keys: Vec<InputKey>, effects: Vec<Effect>) -> Action {
    Action {
        name: name(called),
        record: name(RECORD),
        sources,
        input: InputSchema { keys },
        guard: vec![],
        effects,
        follow_ons: vec![],
        published: false,
        sentence: None,
    }
}

/// The record's owner field is the caller's person.
fn the_owner_is_them() -> Expr {
    let own = Expr::Field { of: Box::new(Expr::This), record: name(RECORD), field: name("owner") };
    let theirs = Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::Context(Context::Principal)));
    Expr::Binary(BinaryOp::Equal, Box::new(own), Box::new(theirs))
}

fn moves(who: Who, actions: &[&str], condition: Option<Expr>) -> Statement {
    Statement {
        decision: Decision::Permit,
        who,
        what: What::Moves { record: RecordRef(name(RECORD)), actions: actions.iter().map(|one| ActionRef(name(one))).collect() },
        condition,
    }
}

fn reads(who: Who, condition: Option<Expr>) -> Statement {
    Statement { decision: Decision::Permit, who, what: What::Reads { record: RecordRef(name(RECORD)), fields: ReadFields::All }, condition }
}

/// The model's bundle as an app: `props.rs`'s `policy_says` and `may_read`, as statements. The member's group can go; the owner
/// opens only what would be its own, by a group that stays, and closes what is its own by the record's owner field; a caller
/// with no person may close what its owner field names, which nothing ever does; `Undeclared` is no action here.
fn app() -> App {
    let statuses = Type::Sum([(name("Open"), None), (name("Closed"), None)].into_iter().collect());
    let pad = || key("pad", optional(Type::List(Box::new(Type::Int))));
    let from = |one: &str| Sources::Statuses(vec![name(one)]);
    let opened = vec![set("status", status("Open")), set("owner", Expr::Input(name("owner")))];
    App {
        records: vec![Record {
            name: name(RECORD),
            fields: vec![field("status", statuses), field("owner", Type::User)],
            status: name("status"),
            status_sentences: Default::default(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        actions: vec![
            action("Open", Sources::Absent, vec![key("owner", Type::User), pad()], opened),
            action("Close", from("Open"), vec![pad()], vec![set("status", status("Closed"))]),
            action("Reopen", from("Closed"), vec![pad()], vec![set("status", status("Open"))]),
        ],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy {
            groups: vec![name("members"), name("openers")],
            roles: vec![],
            statements: vec![
                moves(Who::Group(GroupRef(name("members"))), &["Open", "Close", "Reopen"], None),
                moves(Who::Group(GroupRef(name("openers"))), &["Open"], Some(the_owner_is_them())),
                moves(Who::Caller(CallerKind::Person), &["Close"], Some(the_owner_is_them())),
                moves(Who::Caller(CallerKind::Anonymous), &["Close"], Some(the_owner_is_them())),
                reads(Who::Group(GroupRef(name("members"))), None),
                reads(Who::Caller(CallerKind::Person), Some(the_owner_is_them())),
            ],
        },
        limits: vec![],
    }
}

fn person_of(caller: Caller) -> &'static str {
    match caller {
        Caller::Member => "member",
        Caller::Owner => "owner",
        Caller::Stranger => "stranger",
        Caller::NoPerson => "nobody",
    }
}

fn principal(caller: Caller) -> Principal {
    let who = id(person_of(caller));
    match caller {
        Caller::NoPerson => Principal::verified(CallerKind::Anonymous, who, None),
        _ => Principal::verified(CallerKind::Person, who.clone(), Some(who)),
    }
}

fn authority(member_holds: bool) -> Authority {
    let held = |holder: Caller, group: &str| HeldGrant { holder: id(person_of(holder)), gives: Grantable::Group(GroupRef(name(group))) };
    let mut grants = vec![held(Caller::Owner, "openers")];
    if member_holds {
        grants.push(held(Caller::Member, "members"));
    }
    Authority::of(grants)
}

fn serving() -> Serving {
    Serving { bundle: format!("{:064x}", 1), control_position: 1 }
}

/// The app as a node makes its machine while the member's grant holds.
struct Held;
/// The same, once it has gone.
struct Gone;

impl MoveTable for Held {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        serving()
    }
    fn policy() -> Option<(Box<dyn Authorizer>, Authority)> {
        Some((Box::new(CedarAuthorizer::new(&app(), Count(BUDGET))), authority(true)))
    }
}

impl MoveTable for Gone {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        serving()
    }
    fn policy() -> Option<(Box<dyn Authorizer>, Authority)> {
        Some((Box::new(CedarAuthorizer::new(&app(), Count(BUDGET))), authority(false)))
    }
}

/// What a model request is as a caller sends it.
fn sent(r: &Request) -> MoveRequest {
    let user = |caller: Caller| Value::User(id(person_of(caller)));
    let deep = Value::Sum { variant: name("Some"), payload: Some(Box::new(Value::List(vec![Value::Int(Int::from_i128(0)); DEEP]))) };
    let input: Vec<(&str, Value)> = match (r.act, r.input) {
        (_, Input::Plain) => vec![],
        (_, Input::Bad) => vec![("bad", Value::Int(Int::from_i128(1)))],
        (Act::Open, Input::Deep) => vec![("owner", user(Caller::Member)), ("pad", deep)],
        (_, Input::Deep) => vec![("pad", deep)],
        (_, Input::ForMember) => vec![("owner", user(Caller::Member))],
        (_, Input::ForOwner) => vec![("owner", user(Caller::Owner))],
    };
    let action = match r.act {
        Act::Open => "Open",
        Act::Close => "Close",
        Act::Reopen => "Reopen",
        Act::Undeclared => "Undeclared",
    };
    MoveRequest {
        // Every move of the tie's app is its one record type's (S-IR-05).
        set: name(RECORD),
        action: name(action),
        record: id(ID),
        input: input.into_iter().map(|(key, value)| (key.to_owned(), value)).collect(),
        principal: principal(r.caller),
        key: r.key.map_or_else(String::new, |key| format!("key-{key}")),
        trace_context: vec![],
        platform_positions: vec![],
        stored_bytes: None,
        // A plain move by a verified person: no role cap, nothing asked beyond its input.
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    }
}

/// A write's body: a pinned one is conditional.
fn write_body(r: &Request) -> Result<Vec<u8>, MachineError> {
    match r.if_match {
        Some(pin) => Conditional { request: sent(r), if_match: Some(u64::from(pin)), pinned: None, under: 0 }.to_bytes(),
        None => sent(r).to_bytes(),
    }
}

/// The last position of a log of this many commits, as the machine numbers it from 0.
fn last(at: u8) -> Option<u64> {
    at.checked_sub(1).map(u64::from)
}

/// Who may read the record now, by `props.rs`'s reading of the bundle.
fn may_read(s: &State, caller: Caller) -> bool {
    caller == Caller::Member && s.member_holds || s.record.is_some_and(|record| record.owner == caller)
}

/// An answer the model gives no position: the machine may say how far the log is only to who the policy lets make this move or
/// may read the record now (Sesh, decision 99), and then it must be where the log is.
fn told_only_to_who_may(s: &State, r: &Request, told: Option<u64>) -> Result<(), String> {
    let at = s.log.len() as u8;
    match told {
        None => Ok(()),
        Some(_) if props::policy_says(s, r) != Some(true) && !may_read(s, r.caller) => {
            Err(format!(": it told {:?}, whom the policy refuses and who may not read the record, the log's position", r.caller))
        }
        Some(position) if Some(position) != last(at) => Err(format!(": it told position {position} of a log of {at}")),
        Some(_) => Ok(()),
    }
}

/// What the model says this request hears against what the machine did, and the position its caller heard.
fn hears(s: &State, r: &Request, answer: Answer, (reply, told): (MoveReply, Option<u64>)) -> Result<(), String> {
    let refused = |reason: &RefusedFor| match &reply {
        MoveReply::Refused { reason: got } => std::mem::discriminant(got) == std::mem::discriminant(reason),
        _ => false,
    };
    let at_most = |at: u8| told == last(at);
    let same = match answer {
        Answer::NoKey => return if refused(&RefusedFor::NoKey) { told_only_to_who_may(s, r, told) } else { Err(String::new()) },
        Answer::Undeclared => {
            return if refused(&RefusedFor::UndeclaredAction) { told_only_to_who_may(s, r, told) } else { Err(String::new()) };
        }
        Answer::BadInput => {
            return if refused(&RefusedFor::BadInput { why: String::new() }) { told_only_to_who_may(s, r, told) } else { Err(String::new()) };
        }
        Answer::PolicyRefused { at } => refused(&RefusedFor::PolicyRefused) && told == at.and_then(last),
        Answer::EngineError => refused(&RefusedFor::EngineError { why: String::new() }) && told.is_none(),
        Answer::NotFound { at } => refused(&RefusedFor::NoSuchRecord) && at_most(at),
        Answer::Exists { at } => refused(&RefusedFor::RecordExists) && at_most(at),
        Answer::Guard { at, .. } => refused(&RefusedFor::WrongStatus) && at_most(at),
        Answer::KeyConflict { at } => refused(&RefusedFor::KeyConflict) && at_most(at),
        Answer::IfMatch { at } => refused(&RefusedFor::RecordMoved) && at_most(at),
        Answer::Committed { position } => reply == MoveReply::Applied { position: u64::from(position) },
        Answer::FirstReceipt { position, .. } => reply == MoveReply::Replayed { position: u64::from(position) },
    };
    if same { Ok(()) } else { Err(String::new()) }
}

/// A write's reply: what the machine did, and the position its caller hears, as `write_outcome` gives it to a caller. The reply
/// itself keeps the position for what checks a node, and a caller the policy stopped hears none of it.
fn heard(reply: &[u8]) -> Result<(MoveReply, Option<u64>), String> {
    let (did, _) = MoveReply::reflecting(reply).map_err(|why| format!("{why:?}"))?;
    let told = match write_outcome("", temper_kernel::asks::Asks::UnderItsKey, CallEnded::Replied(reply)) {
        WriteOutcome::Committed { receipt } => Some(receipt.position),
        WriteOutcome::Refused { reflects, .. } | WriteOutcome::Failed { reflects, .. } | WriteOutcome::Unknown { reflects } => reflects.position,
    };
    Ok((did, told))
}

/// The production machine as a node starts it for this actor, on its rows, under the grants the model says hold.
fn started(member_holds: bool, rows: &Rows) -> Result<Box<dyn Asks>, MachineError> {
    fn start<T: MoveTable>(rows: &Rows) -> Result<Box<dyn Asks>, MachineError> {
        let name = format!("t{TENANT:032x}-a{APP:032x}-{RECORD}-{ID}");
        let mut machine = MachineFrom::<T>::machine();
        machine.runs_in(mint_running(&name))?;
        let running = mint_running(&name).ok();
        machine.recovered(running.as_ref(), &mut rows.clone()).map_err(|why| MachineError(format!("{why:?}")))?;
        Ok(Box::new(machine))
    }
    if member_holds { start::<Held>(rows) } else { start::<Gone>(rows) }
}

/// What the walk asks of a machine: a body, and its reply.
trait Asks {
    fn ask(&mut self, body: &[u8], rows: &mut Rows) -> Result<Vec<u8>, MachineError>;
}

impl<M: ActorMachine> Asks for M {
    fn ask(&mut self, body: &[u8], rows: &mut Rows) -> Result<Vec<u8>, MachineError> {
        self.handle(body, rows)
    }
}

/// The production machine and the rows it has landed.
struct Real {
    machine: Box<dyn Asks>,
    rows: Rows,
    member_holds: bool,
}

impl Real {
    fn new() -> Result<Self, String> {
        let rows = Rows { rows: BTreeMap::new(), epoch: 1 };
        let machine = started(true, &rows).map_err(|why| format!("the machine would not start: {why:?}"))?;
        Ok(Self { machine, rows, member_holds: true })
    }

    /// A write, landed if it writes.
    fn write(&mut self, r: &Request) -> Result<(MoveReply, Option<u64>), String> {
        let body = write_body(r).map_err(|why| format!("{why:?}"))?;
        let before = self.rows.clone();
        let reply = self.machine.ask(&body, &mut self.rows).map_err(|why| format!("the machine could not run {r:?}: {why:?}"))?;
        let heard = heard(&reply)?;
        if !matches!(heard.0, MoveReply::Applied { .. }) && self.rows != before {
            return Err(format!("{r:?} was answered {heard:?} and the machine wrote rows"));
        }
        Ok(heard)
    }

    /// The same on a copy of the rows, which it leaves as they were.
    fn try_write(&mut self, r: &Request) -> Result<(MoveReply, Option<u64>), String> {
        let mut rows = self.rows.clone();
        let body = write_body(r).map_err(|why| format!("{why:?}"))?;
        let reply = self.machine.ask(&body, &mut rows).map_err(|why| format!("the machine could not run {r:?}: {why:?}"))?;
        heard(&reply)
    }

    fn asked(&mut self, r: &Request) -> Result<AskedAnswer, String> {
        let body = AskedMove { requests: vec![sent(r)], repeat_only: false, under: 0 }.to_bytes().map_err(|why| format!("{why:?}"))?;
        let mut rows = self.rows.clone();
        let reply = self.machine.ask(&body, &mut rows).map_err(|why| format!("the machine could not ask {r:?}: {why:?}"))?;
        if rows != self.rows {
            return Err(format!("an ask of {r:?} wrote rows"));
        }
        AskedAnswer::only_from_bytes(&reply).map_err(|why| format!("{why:?}"))
    }

    fn read(&mut self, caller: Caller) -> Result<ReadOutcome, String> {
        let body = ReadRequest { record: name(RECORD), id: id(ID), principal: principal(caller), under: 0 }.to_bytes().map_err(|why| format!("{why:?}"))?;
        let mut rows = self.rows.clone();
        let reply = self.machine.ask(&body, &mut rows).map_err(|why| format!("the machine could not read for {caller:?}: {why:?}"))?;
        Ok(read_outcome("", CallEnded::Replied(&reply)))
    }

    fn grant(&mut self, member_holds: bool) -> Result<(), String> {
        self.member_holds = member_holds;
        self.machine = started(member_holds, &self.rows).map_err(|why| format!("the machine would not start: {why:?}"))?;
        Ok(())
    }
}

/// What a walk reached, so that walks that never got there can't pass for ones that agreed.
#[derive(Default)]
struct Reached {
    steps: usize,
    commits: usize,
    asked: usize,
    receipts: usize,
    conflicts: usize,
    pins: usize,
    refused: usize,
    engine: usize,
    nothing_there: usize,
    reads: usize,
}

impl Reached {
    fn heard(&mut self, answer: Answer) {
        match answer {
            Answer::FirstReceipt { .. } => self.receipts += 1,
            Answer::KeyConflict { .. } => self.conflicts += 1,
            Answer::IfMatch { .. } => self.pins += 1,
            Answer::PolicyRefused { .. } => self.refused += 1,
            Answer::EngineError => self.engine += 1,
            Answer::NotFound { .. } => self.nothing_there += 1,
            _ => {}
        }
    }
}

/// One request asked of both on this state: what the caller hears.
fn probe(m: &PolicyFirst, s: &State, r: &Request, real: &mut Real, reached: &mut Reached) -> Result<(), String> {
    let answer = m.authorizer(s, r);
    let got = real.try_write(r)?;
    reached.heard(answer);
    hears(s, r, answer, got.clone()).map_err(|why| format!("{r:?}: the model says {answer:?} and the machine {got:?}{why}"))
}

/// Each caller's read of the record on this state.
fn reads_agree(m: &PolicyFirst, s: &State, real: &mut Real, reached: &mut Reached) -> Result<(), String> {
    for caller in CALLERS {
        let wanted = m.authorized_read(s, caller);
        let got = real.read(caller)?;
        reached.reads += 1;
        let same = match (wanted, &got) {
            (ReadAnswer::Refused { at: None }, ReadOutcome::Failed { code: FailureCode::ReadRefused, reflects }) => reflects.position.is_none(),
            (ReadAnswer::Absent { at }, ReadOutcome::Absent { reflects }) => reflects.position == last(at),
            (ReadAnswer::Found { at }, ReadOutcome::Found { reflects, .. }) => reflects.position == last(at),
            _ => false,
        };
        if !same {
            return Err(format!("a read for {caller:?}: the model says {wanted:?} and the machine {got:?}"));
        }
    }
    Ok(())
}

/// An ask, as a task asks before it commits. What only a write is asked, its key and its pin, the ask isn't, so an answer
/// about those says nothing here.
fn ask_agrees(m: &PolicyFirst, s: &State, r: &Request, real: &mut Real) -> Result<(), String> {
    let answer = m.authorizer(s, r);
    if matches!(answer, Answer::NoKey | Answer::KeyConflict { .. } | Answer::FirstReceipt { .. } | Answer::IfMatch { .. }) {
        return Ok(());
    }
    let got = real.asked(r)?;
    let same = match (answer, &got) {
        (Answer::Committed { .. }, AskedAnswer::Allowed { position }) => *position == last(s.log.len() as u8),
        (Answer::Committed { .. }, _) | (_, AskedAnswer::Allowed { .. }) => false,
        (_, AskedAnswer::Refused { reason, position }) => {
            hears(s, r, answer, (MoveReply::Refused { reason: reason.clone() }, *position)).is_ok()
        }
        _ => false,
    };
    if same { Ok(()) } else { Err(format!("an ask of {r:?}: the model says {answer:?} and the machine {got:?}")) }
}

/// The step taken by both. What the model wrote, the machine must have written, at the same position.
fn step_both(m: &PolicyFirst, s: &State, step: Step, real: &mut Real, reached: &mut Reached) -> Result<Option<State>, String> {
    let next = m.next_state(s, step);
    let grew = next.as_ref().is_some_and(|t| t.log.len() > s.log.len());
    let landed = |heard: &(MoveReply, Option<u64>)| matches!(heard.0, MoveReply::Applied { .. });
    match step {
        Step::Try(r) => {
            let answer = m.authorizer(s, &r);
            // The model's bound, not a refusal: nothing is sent.
            if matches!(answer, Answer::Committed { .. }) && next.is_none() {
                return Ok(next);
            }
            let heard = real.write(&r)?;
            reached.heard(answer);
            hears(s, &r, answer, heard.clone()).map_err(|why| format!("{step:?}: the model says {answer:?} and the machine {heard:?}{why}"))?;
            if grew != landed(&heard) {
                return Err(format!("{step:?}: the model {} a row and the machine answered {heard:?}", if grew { "wrote" } else { "wrote no" }));
            }
            reached.commits += usize::from(grew);
        }
        Step::Ask(r) => ask_agrees(m, s, &r, real)?,
        Step::CommitAsked(i) => {
            let r = s.asked[usize::from(i)];
            if s.log.len() < usize::from(m.size.max_log) {
                let heard = real.write(&r)?;
                if grew != landed(&heard) {
                    return Err(format!("{step:?} of {r:?}: the model {} it and the machine answered {heard:?}", if grew { "committed" } else { "dropped" }));
                }
                reached.asked += usize::from(grew);
                reached.commits += usize::from(grew);
            }
        }
        Step::ChangeGrant => real.grant(!s.member_holds)?,
        Step::DropAsked(_) | Step::AskDecision(..) => {}
    }
    Ok(next)
}

fn walk(m: &PolicyFirst, seed: u64, reached: &mut Reached) -> Result<(), String> {
    let mut s = m.init_states().remove(0);
    let mut real = Real::new()?;
    let all = requests();
    let mut random = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut draw = |range: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random % range as u64) as usize
    };
    let mut taken = vec![];
    for _ in 0..LONGEST_WALK {
        for _ in 0..PROBES {
            let r = all[draw(all.len())];
            probe(m, &s, &r, &mut real, reached).map_err(|why| format!("{why}\n  after {taken:?}"))?;
        }
        reads_agree(m, &s, &mut real, reached).map_err(|why| format!("{why}\n  after {taken:?}"))?;
        let mut steps = vec![];
        m.actions(&s, &mut steps);
        // A pending decision is the control actor's, which this doesn't walk.
        steps.retain(|step| !matches!(step, Step::AskDecision(..)));
        // Mostly what moves the state, so a walk gets somewhere, and sometimes anything, so a refusal is sent too. A task's ask,
        // its commit and a grant change are few among all a caller can send, so a quarter of the time one of those goes.
        let moving: Vec<Step> = steps.iter().copied().filter(|step| m.next_state(&s, *step).is_some_and(|t| t != s)).collect();
        let racing: Vec<Step> =
            moving.iter().copied().filter(|step| matches!(step, Step::Ask(_) | Step::CommitAsked(_) | Step::ChangeGrant)).collect();
        let among = match draw(4) {
            0 => &steps,
            1 if !racing.is_empty() => &racing,
            _ if !moving.is_empty() => &moving,
            _ => &steps,
        };
        let step = among[draw(among.len())];
        taken.push(step);
        let next = step_both(m, &s, step, &mut real, reached).map_err(|why| format!("{why}\n  after {taken:?}"))?;
        reached.steps += 1;
        if let Some(next) = next {
            s = next;
        }
    }
    Ok(())
}

/// Every walk at every size, on the model with this rule out or none.
fn walks(without: Option<&'static str>) -> Result<Reached, String> {
    let mut reached = Reached::default();
    for (size, sets) in SIZES {
        let sets: Vec<(String, u32)> = sets.iter().map(|(name, number)| ((*name).to_owned(), *number)).collect();
        let m = PolicyFirst::at(size, &sets, without).ok_or("no such size")?;
        for seed in 1..=WALKS {
            walk(&m, seed, &mut reached).map_err(|why| format!("{size} seed {seed}: {why}"))?;
        }
    }
    Ok(reached)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("walk") {
        eprintln!("usage: policy-first-tie walk [rule ...]");
        return ExitCode::from(2);
    }
    let reached = match walks(None) {
        Ok(reached) => reached,
        Err(why) => {
            println!("policy-first-tie: {why}");
            return ExitCode::from(1);
        }
    };
    let Reached { steps, commits, asked, receipts, conflicts, pins, refused, engine, nothing_there, reads } = reached;
    // Walks that never got there would agree with anything.
    if commits < FLOOR[0] || asked < FLOOR[1] || receipts < FLOOR[2] || conflicts < FLOOR[3] || pins < FLOOR[4] || refused < FLOOR[5] || engine < FLOOR[6] || nothing_there < FLOOR[7] {
        println!(
            "policy-first-tie: {commits} commits, {asked} asked first, {receipts} receipts, {conflicts} key conflicts, {pins} pins, {refused} policy refusals, {engine} engine errors and {nothing_there} records not there in {steps} steps say too little"
        );
        return ExitCode::from(1);
    }
    println!(
        "policy-first-tie: {WALKS} walks at each of {} sizes, {steps} steps, {commits} commits ({asked} asked first), and on the states reached {receipts} receipts, {conflicts} key conflicts, {pins} stale pins, {refused} policy refusals, {engine} engine errors, {nothing_there} records not there and {reads} reads, the model and the machine at one on each",
        SIZES.len()
    );
    let mut failed = false;
    for named in &args[1..] {
        let Some(rule) = model::RULES.iter().find(|rule| rule.name == named.as_str()) else {
            println!("policy-first-tie: {named} is no rule of the model");
            return ExitCode::from(1);
        };
        match walks(Some(rule.name)) {
            Ok(_) => {
                println!("policy-first-tie: without {named}, the walks found the model and the machine at one: they don't hold the code to it");
                failed = true;
            }
            Err(why) => println!("policy-first-tie: without {named}: {}", why.lines().next().unwrap_or_default()),
        }
    }
    if failed { ExitCode::from(1) } else { ExitCode::SUCCESS }
}
