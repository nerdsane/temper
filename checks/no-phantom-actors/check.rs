//! `checks/49-no-phantom-actors` (S-CLUSTER-02, S-READ-04): a read of a record no one made leaves nothing behind, and an
//! actor with no commit costs an index's passes one ask, not one every pass.
//!
//! The ingress: on a node that has yet to adopt its app's pointer, a read of an id no actor holds is answered at the ingress
//! under the pointer the app's control actor gives, and nothing hands it to the actor, whose take-up would store its first
//! files (a production app, 10 December: each node life's first reads of missing ids left actors with files). A control
//! actor that gives no pointer still leaves the read to the actor, as before, and so does a first move.
//!
//! The index: a pass that took up an actor with no commit holds it caught up at its take-up's first snapshot, so the next
//! pass, listing that snapshot, asks it nothing, and a later file of it is asked again (a production app: such actors were
//! taken up by every pass, 5 minutes apart). An answer that refuses, as the empty actor's did, leaves it behind.
//!
//! Exit 1 means one of these broke; exit 2 means the check could not run.

use std::collections::BTreeMap;
use std::future::Future;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use temper_api::shell::AskEnded;
use temper_host::grants::NodeGrants;
use temper_host::intercept::handle_request;
use temper_host::node_io::{Going, InterceptIo, NodeIo};
use temper_host::told::WakeTimes;
use temper_host::{BundleStore, Given};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::limits::{POLICY_WORK, STORE_FIRST_TXID};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Name, OpaqueId, Type, Value};
use temper_ir::views::View;
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::actor_name;
use temper_kernel::commit::index::{INDEX_ACTOR, StoredAt, behind_ask, behind_of, pass_feed_of, rows_ask};
use temper_kernel::commit::{MoveRequest, Serving};
use temper_kernel::control::{CONTROL_ACTOR, ControlReply};
use temper_kernel::outcome::{ReadOutcome, ReadRequest, read_outcome};
use temper_kernel::platform::PlatformMachine;
use temper_kernel::policy::Authority;
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::served::{HeldBundle, NodeBundles};
use temper_kernel::{ActorMachine, MachineError, Row, Txn};
use temper_policy::machine_for;

const PREFIX: &str = "t00000000000000000000000000000001-a00000000000000000000000000000002-";
const POST: &str = "Post";
const ADD: &str = "add";
const POSTED: &str = "Posted";
const HEARD: &str = "Heard";
const BUNDLE: &str = "b1";

type Done<T> = Result<T, String>;

fn main() -> ExitCode {
    let mut broken = Vec::new();
    let runs: [(&str, fn(&mut Vec<String>) -> Done<()>); 2] = [("intercept", intercept), ("index", index)];
    for (what, run) in runs {
        if let Err(why) = run(&mut broken) {
            eprintln!("no-phantom-actors: the {what} part could not run: {why}");
            return ExitCode::from(2);
        }
    }
    if broken.is_empty() {
        println!("no-phantom-actors: ok");
        return ExitCode::SUCCESS;
    }
    for one in &broken {
        eprintln!("no-phantom-actors: {one}");
    }
    ExitCode::from(1)
}

// ---- Request interception ----

/// A node's interception layer as the check sees it: no actor has files, the board holds what it is given, and every ask handed on is
/// kept by its actor's name; the control actor answers with `pointer`, and any other actor with nothing a read takes.
#[derive(Clone)]
struct Node {
    board: Arc<Mutex<BTreeMap<Vec<u8>, Vec<u8>>>>,
    handed: Arc<Mutex<Vec<String>>>,
    pointer: Option<Vec<u8>>,
}

impl NodeIo for Node {
    fn now_ms(&self) -> u64 {
        1_000
    }
    fn mono_ms(&self) -> u64 {
        1_000
    }
    fn sleep(&self, _ms: u64) -> Going<()> {
        Box::pin(async {})
    }
    fn ask(&self, _actor: &str, _body: Vec<u8>) -> Going<AskEnded> {
        Box::pin(async { AskEnded::NeverRan })
    }
    fn beside<T: Send + 'static>(&self, work: Going<T>) -> Going<T> {
        work
    }
    fn tell(&self, _view: &View<'_>) {}
}

impl InterceptIo for Node {
    fn has_files(&self, _actor: &str) -> Going<Option<bool>> {
        Box::pin(async { Some(false) })
    }
    fn knows_files(&self, _actor: &str) -> bool {
        false
    }
    fn board_get(&self, key: &[u8]) -> Option<Vec<u8>> {
        self.board.lock().ok()?.get(key).cloned()
    }
    fn hand_on(&self, actor: &str, _body: Vec<u8>) -> Going<AskEnded> {
        if let Ok(mut handed) = self.handed.lock() {
            handed.push(actor.to_owned());
        }
        let reply = if actor.ends_with(CONTROL_ACTOR) {
            self.pointer.clone().map_or(AskEnded::NeverRan, AskEnded::Replied)
        } else {
            AskEnded::NeverRan
        };
        Box::pin(async move { reply })
    }
    fn woke(&self, _actor: &str, _within: (u64, u64)) -> Option<WakeTimes> {
        None
    }
}

/// Every future here is ready at its first poll, as nothing it awaits waits.
fn now<T>(going: impl Future<Output = T>) -> Done<T> {
    let mut going = std::pin::pin!(going);
    match going.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => Ok(done),
        Poll::Pending => Err(String::from(
            "an intercepted ask waited, which nothing here makes it do",
        )),
    }
}

/// What came of one ask at a fresh node, whose control actor gives `pointer`: its end, and who it was handed to.
fn at_a_fresh_node(pointer: Option<Vec<u8>>, body: &[u8]) -> Done<(AskEnded, Vec<String>)> {
    let actor = format!("{PREFIX}{}", actor_name(&name(POST), "ghost"));
    let running = mint_running(&actor).map_err(|why| format!("actor scope: {why:?}"))?;
    let RunningScope::Actor(held) = &running else {
        return Err(String::from("the ghost's name is no actor's"));
    };
    let mut bundles = NodeBundles::default();
    let serving = Serving {
        bundle: BUNDLE.to_owned(),
        control_position: 1,
    };
    bundles.hold(&held.app(), HeldBundle::of(post_app(), serving));
    // A node with a store follows its apps' pointers, as every production node does.
    let store = BundleStore {
        at: String::new(),
        read: |_, _, _| None,
    };
    let given = Given::from(bundles).finding_others_in(store);
    let grants = NodeGrants::new();
    let node = Node {
        board: Arc::default(),
        handed: Arc::default(),
        pointer,
    };
    let ended = now(handle_request::<PlatformMachine, _>(
        &node,
        (&given, &grants),
        (&actor, Ok(running.clone())),
        (body, None),
    ))?;
    let handed = node.handed.lock().map_err(|_| String::from("poisoned"))?.clone();
    Ok((ended, handed))
}

fn intercept(broken: &mut Vec<String>) -> Done<()> {
    let pointer = ControlReply::Pointer {
        bundle: BUNDLE.to_owned(),
        position: 1,
    }
    .to_bytes()
    .map_err(|why| why.0)?;
    let read = ReadRequest {
        record: name(POST),
        id: id("ghost"),
        principal: caller(),
        under: 0,
    }
    .to_bytes()
    .map_err(|why| format!("{why:?}"))?;
    let control = format!("{PREFIX}{CONTROL_ACTOR}");

    // A read of a missing id on a fresh node: absent, and asked of the control actor alone.
    let (ended, handed) = at_a_fresh_node(Some(pointer.clone()), &read)?;
    let told = read_outcome("ghost", ended.ended());
    if !matches!(told, ReadOutcome::Absent { .. }) {
        broken.push(format!(
            "a read of a missing id on a fresh node was told {told:?}, not absent"
        ));
    }
    if handed != [control.clone()] {
        broken.push(format!(
            "a read of a missing id on a fresh node was handed to {handed:?}, where only its app's control actor is asked: \
             a take-up of the actor stores its first files"
        ));
    }

    // A control actor that gives no pointer leaves the read to the actor, as before: this is what the check above tells
    // apart from the fix.
    let (_, handed) = at_a_fresh_node(None, &read)?;
    if !handed.iter().any(|one| !one.ends_with(CONTROL_ACTOR)) {
        broken.push(format!(
            "with no pointer to be had, a read of a missing id was handed to {handed:?} and never to its actor"
        ));
    }

    // A first move leaves a record, so it goes to the actor, which claims as ever.
    let first = MoveRequest {
        set: name(POST),
        action: name(ADD),
        record: id("ghost"),
        input: Vec::new(),
        principal: caller(),
        key: String::from("k-1"),
        trace_context: Vec::new(),
        platform_positions: Vec::new(),
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayNot,
        asked: None,
    }
    .to_bytes()
    .map_err(|why| format!("{why:?}"))?;
    let (_, handed) = at_a_fresh_node(Some(pointer), &first)?;
    if !handed.iter().any(|one| !one.ends_with(CONTROL_ACTOR)) {
        broken.push(format!(
            "a first move on a fresh node was handed to {handed:?} and never to its actor"
        ));
    }
    Ok(())
}

// ---- The index ----

#[derive(Clone, Default)]
struct MemTxn {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    now_ms: u64,
    epoch: u64,
}

impl Txn for MemTxn {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        self.now_ms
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
        Ok(self
            .rows
            .iter()
            .filter(|(key, _)| key.starts_with(prefix) && key.as_slice() >= start)
            .take(most)
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect())
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(
        &mut self,
        _name: &str,
        _deadline_ms: u64,
        _payload: &[u8],
        _retries: u32,
    ) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _name: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

/// An actor of the app with no commit, as a pass's take-up holds it in `epoch`.
fn empty_actor(record_id: &str, epoch: u64) -> Done<(String, impl ActorMachine, MemTxn)> {
    let actor = format!("{PREFIX}{POST}-{record_id}");
    let scope = mint_running(&actor).map_err(|why| format!("actor scope: {why:?}"))?;
    let mut txn = MemTxn {
        now_ms: 2_000,
        epoch,
        ..MemTxn::default()
    };
    let mut machine = machine_for(post_app(), Authority::default(), POLICY_WORK.value());
    machine
        .recovered(Some(&scope), &mut txn)
        .map_err(|why| format!("actor recover: {why:?}"))?;
    Ok((format!("{POST}-{record_id}"), machine, txn))
}

/// Which of these listed actors the index says it is behind on.
fn behind(index: &mut impl ActorMachine, txn: &mut MemTxn, listed: &[(String, StoredAt)]) -> Done<Vec<String>> {
    let ask = behind_ask(listed).map_err(|why| format!("{why:?}"))?;
    let reply = index.handle(&ask, txn).map_err(|why| format!("behind ask: {why:?}"))?;
    behind_of(&reply).ok_or_else(|| format!("a behind ask was told {reply:?}"))
}

fn index(broken: &mut Vec<String>) -> Done<()> {
    let first = STORE_FIRST_TXID.value().0;
    let index_scope = mint_running(&format!("{PREFIX}{INDEX_ACTOR}")).map_err(|why| format!("index scope: {why:?}"))?;
    let mut index_txn = MemTxn {
        now_ms: 1_000,
        epoch: 1,
        ..MemTxn::default()
    };
    let mut index = machine_for(post_app(), Authority::default(), POLICY_WORK.value());
    index
        .recovered(Some(&index_scope), &mut index_txn)
        .map_err(|why| format!("index recover: {why:?}"))?;

    // The ghost's newest file is its take-up of epoch 4, and a pass takes it up again in epoch 5.
    let (ghost, mut machine, mut ghost_txn) = empty_actor("ghost", 5)?;
    let listed = StoredAt::of(4, first);
    if behind(&mut index, &mut index_txn, &[(ghost.clone(), listed)])? != [ghost.clone()] {
        broken.push(String::from(
            "an index that never heard of an actor with files held it caught up",
        ));
    }
    let answer = machine
        .handle(&rows_ask(), &mut ghost_txn)
        .map_err(|why| format!("ghost rows: {why:?}"))?;
    // The control: an actor that refuses its rows, as one with no commit did, is left behind.
    let stray = format!("{POST}-stray");
    let feed = pass_feed_of(&[(ghost.clone(), listed, answer), (stray.clone(), listed, vec![b'X'])])
        .ok_or_else(|| String::from("the pass's feed took no answer"))?;
    index_txn.now_ms += 1;
    index
        .handle(&feed, &mut index_txn)
        .map_err(|why| format!("pass feed: {why:?}"))?;

    // The next pass lists each one's take-up of epoch 5: the ghost is caught up, and the refused one is not.
    let next = StoredAt::of(5, first);
    let asked = behind(
        &mut index,
        &mut index_txn,
        &[(ghost.clone(), next), (stray.clone(), next)],
    )?;
    if asked.contains(&ghost) {
        broken.push(format!(
            "the pass after an actor with no commit was fed asks it again ({asked:?}): every pass takes it up and stores \
             a newer first snapshot, so it is behind forever"
        ));
    }
    if !asked.contains(&stray) {
        broken.push(format!(
            "an actor whose answer was refused was held caught up ({asked:?})"
        ));
    }

    // A later file of the ghost, such as its first commit's, is asked again: what the pass missed is still repaired.
    let later = behind(
        &mut index,
        &mut index_txn,
        &[(ghost.clone(), StoredAt::of(5, first.saturating_add(1)))],
    )?;
    if later != [ghost.clone()] {
        broken.push(format!(
            "an actor with a file newer than its place was not asked ({later:?})"
        ));
    }
    Ok(())
}

// ---- The app ----

fn name(text: &str) -> Name {
    Name::parse(text).expect("valid fixture name")
}

fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

fn caller() -> Principal {
    Principal::verified(CallerKind::Person, id("rita"), Some(id("rita")))
}

fn field(field_name: &str, ty: Type, index: bool, initial: Option<Value>) -> Field {
    Field {
        name: name(field_name),
        ty,
        index,
        server_derived: false,
        personal_to: None,
        initial,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    }
}

fn post_app() -> App {
    let statuses: BTreeMap<Name, Option<Type>> = [(name(POSTED), None), (name(HEARD), None)].into();
    let post = Record {
        name: name(POST),
        fields: vec![
            field("status", Type::Sum(statuses.into()), true, None),
            field("text", Type::Text, false, Some(Value::Text("hello".to_owned().into()))),
        ],
        status: name("status"),
        status_sentences: BTreeMap::new().into(),
        superstates: Vec::new(),
        alternate_ids: Vec::new(),
        parent: None,
    };
    let add = Action {
        name: name(ADD),
        record: name(POST),
        sources: Sources::Absent,
        input: InputSchema { keys: Vec::new() },
        guard: Vec::new(),
        effects: vec![Effect::Set {
            on: Target::This,
            field: name("status"),
            value: Expr::Literal(Value::Sum {
                variant: name(HEARD),
                payload: None,
            }),
        }],
        follow_ons: Vec::new(),
        published: false,
        sentence: None,
    };
    let permit = |what| Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Person),
        what,
        condition: None,
    };
    App {
        records: vec![post],
        actions: vec![add],
        rules: Vec::new(),
        timers: Vec::new(),
        imports: Vec::new(),
        integrations: Vec::new(),
        module_contracts: Vec::new(),
        converters: Vec::new(),
        policy: Policy {
            groups: Vec::new(),
            roles: Vec::new(),
            statements: vec![
                permit(What::Moves {
                    record: RecordRef(name(POST)),
                    actions: vec![ActionRef(name(ADD))],
                }),
                permit(What::Reads {
                    record: RecordRef(name(POST)),
                    fields: ReadFields::All,
                }),
            ],
        },
        limits: Vec::new(),
    }
}
