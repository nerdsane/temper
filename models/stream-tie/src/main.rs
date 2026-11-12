//! `stream-tie walk [rule ...]`: seeded walks of the stream model's history steps (S-READ-05), each asked of the real code too: a
//! record's actor and its app's control actor, each on the one machine a host makes (`ServedMachine`, handed the real Cedar doors as
//! `temper_host` hands them), over rows in memory, and the node's following of that app's grants (`FollowedGrants`). At each step the
//! two must agree on what was written and landed, whether the caller still holds its grant in the log and on the node, and on each
//! page: refused or not, the position it reflects and the moves it holds. Then each rule named, or else each `walks.txt` names for
//! this tie, is taken out of the model in turn, and the walks must find the two apart, so a rule named is one these walks hold the
//! code to. `README.md` says what this reaches and what it doesn't.
#[path = "../../kernel/stateright/stream/src/model.rs"]
mod model;
#[path = "../../kernel/stateright/stream/src/props.rs"]
mod props;

use model::{State, Step, Stream};
use small::Small;
use stateright::Model;
use std::collections::{BTreeMap, VecDeque};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::task::Waker;
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, AppChange, Decision, Grantable, GroupRef, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Name, OpaqueId, Type, Value};
use temper_kernel::claims::name_at_the_door;
use temper_kernel::commit::{MoveReply, MoveRequest, Serving};
use temper_kernel::control::{CONTROL_ACTOR, ControlReply, ControlRequest, GrantAsked};
use temper_kernel::grants::{AdoptedGrants, FollowedGrants, HeldGrants};
use temper_kernel::history::{HistoryCursor, HistoryOutcome, HistoryPage, HistoryRequest, history_outcome};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::CallEnded;
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::served::{HeldBundle, NodeBundles, ServedMachine};
use temper_kernel::{ActorMachine, MachineError, NodeRow, OnNode, Row, Txn};
use temper_policy::CedarDoors;

const WALKS: u64 = 300;
const LONGEST_WALK: usize = 40;
/// The model's size for pages, and a longer one, so a walk reads on past a page that reached the end of what had landed. A grant
/// is taken early in most walks, and then every page is refused, so the third is the model's size that takes no grant, with pages.
const SIZES: [(&str, &[(&str, u32)]); 3] =
    [("pages", &[]), ("pages", &[("COMMITS", 4), ("PAGES", 4)]), ("reconnect", &[("COMMITS", 4), ("PAGES", 6)])];
const TENANT: u128 = 7;
const APP: u128 = 1;
const ORDER: &str = "Order";
const THE_ORDER: &str = "order-1";
const OPEN: &str = "Open";
const RENAME: &str = "Rename";
const TITLE: &str = "title";
const LIVE: &str = "Live";
const READERS: &str = "readers";
/// Makes every move. Reads nothing.
const WRITER: &str = "writer";
/// Reads the order while it holds the readers' grant, which is all the model's one caller is.
const READER: &str = "reader";
/// The app's owner, who gives and takes the grant.
const OWNER: &str = "owner";

/// The transaction, at the seam: the rows a holder has, at the epoch it holds, and the scope its name mints. It's what the
/// runtime gives a handler, in memory.
#[derive(Clone)]
struct Rows {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    epoch: u64,
    running: Option<RunningScope>,
}

/// One bundle for good, so no actor here follows a pointer, and the node's rows hold nothing this walks.
impl OnNode for Rows {
    fn running(&self) -> Option<&RunningScope> {
        self.running.as_ref()
    }
    fn on_node(&self, _row: NodeRow) -> Option<Vec<u8>> {
        None
    }
    fn tell_node(&mut self, _row: NodeRow, _value: &[u8]) {}
}

impl Txn for Rows {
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
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) {}
    fn set_timer(&mut self, _name: &str, _deadline_ms: u64, _payload: &[u8], _retries: u32) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _name: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

impl Rows {
    fn of(actor: &str) -> Self {
        Self { rows: BTreeMap::new(), epoch: 1, running: mint_running(&runtime_name(actor)).ok() }
    }

    fn same_rows(&self, other: &Self) -> bool {
        self.rows == other.rows
    }

    fn commits(&self) -> usize {
        self.rows.keys().filter(|key| key.starts_with(LOG_PREFIX)).count()
    }
}

/// Where this node keeps what it has adopted of the app's grants, as a node's program keeps it (`temper-serve`'s `GrantsHere`): a
/// core crate holds no lock, so the place is the program's, and all it does is hold what it is told, and wake each start
/// that waits once it adopts any, as `temper_host::grants` does.
#[derive(Clone, Debug, Default)]
struct GrantsHere(Arc<Mutex<(Option<AdoptedGrants>, bool, Vec<(String, Waker)>)>>);

impl HeldGrants for GrantsHere {
    fn again(&self) -> Box<dyn HeldGrants> {
        Box::new(self.clone())
    }
    fn adopted(&self) -> Option<AdoptedGrants> {
        self.0.lock().ok()?.0.clone()
    }
    fn adopt(&self, grants: AdoptedGrants) {
        let starts = match self.0.lock() {
            Ok(mut held) => {
                held.0 = Some(grants);
                std::mem::take(&mut held.2)
            }
            Err(_) => Vec::new(),
        };
        starts.into_iter().for_each(|(_, waker)| waker.wake());
    }
    fn need(&self) {
        if let Ok(mut held) = self.0.lock() {
            held.1 = true;
        }
    }
    fn needed(&self) -> bool {
        self.0.lock().is_ok_and(|held| held.1)
    }
    fn wake_when_adopted(&self, start: &str, waker: &Waker) -> bool {
        let Ok(mut held) = self.0.lock() else {
            return false;
        };
        match held.2.iter_mut().find(|(one, _)| one == start) {
            Some((_, kept)) => {
                kept.clone_from(waker);
                false
            }
            None => {
                held.2.push((start.to_owned(), waker.clone()));
                true
            }
        }
    }
    fn stop_waking(&self, start: &str) {
        if let Ok(mut held) = self.0.lock() {
            held.2.retain(|(one, _)| one != start);
        }
    }
}

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name here is a name")
}

fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

fn person(called: &str) -> Principal {
    Principal::verified(CallerKind::Person, id(called), Some(id(called)))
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

fn set(called: &str, value: Expr) -> Effect {
    Effect::Set { on: Target::This, field: name(called), value }
}

fn action(called: &str, sources: Sources, effects: Vec<Effect>) -> Action {
    Action {
        name: name(called),
        record: name(ORDER),
        sources,
        input: InputSchema { keys: vec![InputKey { name: name(TITLE), ty: Type::Text, source: InputSource::Caller }] },
        guard: vec![],
        effects,
        follow_ons: vec![],
        published: false,
        sentence: None,
    }
}

/// One order, made and renamed by any person, and read whole only by one who holds the readers' grant. So taking that grant is
/// the model's revocation, and the policy reads a grant, so a node follows the app's.
fn app() -> App {
    let live = Expr::Variant { name: name(LIVE), payload: None };
    let title = Expr::Input(name(TITLE));
    let actions = vec![
        action(OPEN, Sources::Absent, vec![set("status", live), set(TITLE, title.clone())]),
        action(RENAME, Sources::Statuses(vec![name(LIVE)]), vec![set(TITLE, title)]),
    ];
    let statements = vec![
        Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Moves { record: RecordRef(name(ORDER)), actions: vec![ActionRef(name(OPEN)), ActionRef(name(RENAME))] },
            condition: None,
        },
        Statement {
            decision: Decision::Permit,
            who: Who::Group(GroupRef(name(READERS))),
            what: What::Reads { record: RecordRef(name(ORDER)), fields: ReadFields::All },
            condition: None,
        },
        // Who gives and takes the readers' grant is the app's policy (S-POLICY-09, decision 191 (l)): a person may, as the
        // one person who gave it did when that took an owner.
        Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::ChangesOfApp(AppChange::GiveGrant),
            condition: None,
        },
        Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::ChangesOfApp(AppChange::TakeGrant),
            condition: None,
        },
    ];
    App {
        records: vec![Record {
            name: name(ORDER),
            fields: vec![field("status", Type::Sum([(name(LIVE), None)].into_iter().collect())), field(TITLE, Type::Text)],
            status: name("status"),
            status_sentences: Default::default(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        actions,
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy { groups: vec![name(READERS)], roles: vec![], statements },
        limits: vec![],
    }
}

/// The order's actor, as the door names it for its type and id (decision 135, DST findings 171): what a real request to
/// the order reaches, and the one name the kernel takes for the actor that holds it.
fn order_actor() -> String {
    name_at_the_door(&name(ORDER), THE_ORDER)
}

fn runtime_name(actor: &str) -> String {
    format!("t{TENANT:032x}-a{APP:032x}-{actor}")
}

fn the_grant() -> GrantAsked {
    GrantAsked::of(id(READER), Grantable::Group(GroupRef(name(READERS))))
}

fn holds_the_grant(gives: &Grantable, holder: &OpaqueId) -> bool {
    *gives == Grantable::Group(GroupRef(name(READERS))) && holder.as_str() == READER
}

/// A machine as a host makes one and starts it (`temper_host`'s `activate`): in the scope its name mints, told what its node holds
/// of its app, handed the node's doors, and started on what its restore holds. One bundle for good has no pointer to follow.
fn started(given: &NodeBundles, rows: &Rows) -> Result<ServedMachine, MachineError> {
    let Some(RunningScope::Actor(actor)) = &rows.running else {
        return Err(MachineError("an actor's name is no actor's".into()));
    };
    let running = RunningScope::Actor(actor.clone());
    let mut machine = ServedMachine::default();
    machine.runs_in(Ok(running.clone()))?;
    machine.serves(given, actor);
    if !machine.can_serve(&mut rows.clone()) {
        return Err(MachineError("the machine waits for a pointer, and no node row holds one".into()));
    }
    machine.answers_through(&CedarDoors, &running);
    machine.recovered(Some(&running), &mut rows.clone()).map_err(|why| MachineError(format!("{why:?}")))?;
    Ok(machine)
}

/// What a handler of this machine answers, as a host asks it: what it answers from its node as well as its log first.
fn answer(machine: &mut ServedMachine, given: &NodeBundles, request: &[u8], txn: &mut Rows) -> Result<Vec<u8>, MachineError> {
    match machine.handle_on_node(request, given, &CedarDoors, txn) {
        Some(replied) => replied,
        None => machine.handle(request, txn),
    }
}

/// The real record actor and control actor on one node, and the node's following of the app's grants.
struct Real {
    /// What the node was started with: the app's one bundle, deciding under the grants it follows.
    given: NodeBundles,
    order: ServedMachine,
    /// What has landed of the order's actor, durable: what a page that leaves now was read from.
    landed: Rows,
    /// What its holder has, the writes on their way among it, which its next move's handler sees (section 0).
    holder: Rows,
    /// Each move's write not landed yet, oldest first, as the rows it set.
    on_the_way: VecDeque<Vec<(Vec<u8>, Vec<u8>)>>,
    control: ServedMachine,
    control_rows: Rows,
    followed: FollowedGrants,
    held: GrantsHere,
    /// The last move a page gave the reader, which a client asks the next page after.
    cursor: Option<u64>,
    keys: u64,
}

impl Real {
    fn new() -> Result<Self, String> {
        let failed = |why: MachineError| format!("the machines could not start: {why:?}");
        let held = GrantsHere::default();
        let serving = Serving { bundle: format!("{:064x}", 1), control_position: 0 };
        let bundle = HeldBundle::of(app(), serving).deciding_under(Box::new(held.clone()));
        let control_rows = Rows::of(CONTROL_ACTOR);
        let Some(RunningScope::Actor(actor)) = &control_rows.running else {
            return Err("the control actor's name is no actor's".into());
        };
        let mut given = NodeBundles::default();
        given.hold(&actor.app(), bundle);
        let control = started(&given, &control_rows).map_err(failed)?;
        let rows = Rows::of(&order_actor());
        let order = started(&given, &rows).map_err(failed)?;
        let followed = FollowedGrants::of(runtime_name(CONTROL_ACTOR), held.again());
        let mut real = Self {
            given,
            order,
            landed: rows.clone(),
            holder: rows,
            on_the_way: VecDeque::new(),
            control,
            control_rows,
            followed,
            held,
            cursor: None,
            keys: 0,
        };
        // The model starts with its caller holding the grant, on the log and on the node: the platform records an owner, who gives it.
        let owner = ControlRequest::maker(0, id(OWNER)).map_err(failed)?;
        let give = ControlRequest::Give { grant: the_grant(), principal: person(OWNER), key: "give".into() };
        for asked in [owner, give] {
            match real.ask_control(&asked).map_err(failed)? {
                (ControlReply::Committed { .. }, true) => {}
                other => return Err(format!("the control actor said {other:?} to {asked:?}")),
            }
        }
        real.adopt().map_err(failed)?;
        Ok(real)
    }

    fn key(&mut self, of: &str) -> String {
        self.keys += 1;
        format!("{of}-{}", self.keys)
    }

    /// Asks the control actor as a handler would, and lands what it wrote: the model's control steps are each one commit.
    fn ask_control(&mut self, request: &ControlRequest) -> Result<(ControlReply, bool), MachineError> {
        let mut after = self.control_rows.clone();
        let reply = ControlReply::from_bytes(&answer(&mut self.control, &self.given, &request.to_bytes()?, &mut after)?)?;
        let wrote = !after.same_rows(&self.control_rows);
        self.control_rows = after;
        Ok((reply, wrote))
    }

    /// The node asks the control actor what its log holds of the grants, and adopts the answer, as its program does.
    fn adopt(&mut self) -> Result<(), MachineError> {
        let asked = self.followed.ask().ok_or_else(|| MachineError("no ask of the grants".into()))?;
        let mut seen = self.control_rows.clone();
        let reply = answer(&mut self.control, &self.given, &asked, &mut seen)?;
        self.followed.heard(Some(&reply));
        Ok(())
    }

    /// A move of the writer's, on its holder: it sees the writes on their way, and its own goes on its way behind them.
    fn commit(&mut self, number: u8) -> Result<MoveReply, MachineError> {
        let request = MoveRequest {
            // Open and Rename are the order's own moves (S-IR-05).
            set: name(ORDER),
            action: name(if number == 0 { OPEN } else { RENAME }),
            record: id(THE_ORDER),
            input: vec![(TITLE.to_owned(), Value::Text(format!("title {number}").into()))],
            principal: person(WRITER),
            key: self.key("move"),
            trace_context: vec![],
            platform_positions: vec![],
        };
        let mut after = self.holder.clone();
        let reply = MoveReply::from_bytes(&answer(&mut self.order, &self.given, &request.to_bytes()?, &mut after)?)?;
        let changed = after.rows.iter().filter(|(key, value)| self.holder.rows.get(*key) != Some(*value));
        let set: Vec<(Vec<u8>, Vec<u8>)> = changed.map(|(key, value)| (key.clone(), value.clone())).collect();
        if !set.is_empty() {
            self.on_the_way.push_back(set);
        }
        self.holder = after;
        Ok(reply)
    }

    /// The oldest write on its way lands.
    fn confirm(&mut self) -> bool {
        let Some(set) = self.on_the_way.pop_front() else {
            return false;
        };
        self.landed.rows.extend(set);
        true
    }

    /// The reader's next page, one move at most, as the model's page is, of what has landed. It leaves nothing behind.
    fn page(&mut self) -> Result<HistoryOutcome, MachineError> {
        let request = HistoryRequest {
            record: name(ORDER),
            id: id(THE_ORDER),
            principal: person(READER),
            after: self.cursor.map(|after| HistoryCursor { after }),
            most: 1,
        };
        let mut seen = self.landed.clone();
        let reply = answer(&mut self.order, &self.given, &request.to_bytes()?, &mut seen)?;
        if !seen.same_rows(&self.landed) {
            return Err(MachineError("a page wrote a row".into()));
        }
        Ok(history_outcome(&runtime_name(&order_actor()), CallEnded::Replied(&reply)))
    }

    /// Does the control actor's log still give the reader its grant?
    fn the_log_gives_it(&mut self) -> Result<bool, MachineError> {
        match self.ask_control(&ControlRequest::Grants)? {
            (ControlReply::Grants { grants, .. }, false) => Ok(grants.iter().any(|one| holds_the_grant(&one.gives, &one.holder))),
            other => Err(MachineError(format!("a read of the grants said {other:?}"))),
        }
    }

    /// Has the node adopted grants that still give it?
    fn the_node_gives_it(&self) -> bool {
        self.held.adopted().is_some_and(|adopted| adopted.grants.iter().any(|one| holds_the_grant(&one.gives, &one.holder)))
    }
}

/// What a walk reached, so that walks that never got there can't pass for ones that agreed.
#[derive(Default)]
struct Reached {
    steps: usize,
    commits: usize,
    landed: usize,
    /// Pages that held a move, those asked with a cursor among them.
    pages: usize,
    after_a_cursor: usize,
    /// Pages refused, those with a cursor and those after the revocation was answered among them.
    refused: usize,
    refused_with_a_cursor: usize,
    refused_after_the_answer: usize,
    /// Pages with no move: none had landed past the cursor, or the record had none.
    empty: usize,
    absent: usize,
    /// Pages a move had been written past and not landed when they were read.
    with_a_write_on_its_way: usize,
    takes: usize,
    takes_refused: usize,
}

/// Would the model's door let a page go now? Asked of the model's own step, on this state with a page's room and a move landed to
/// read, so nothing but the door can stop it.
fn the_model_lets_a_page_go(m: &Stream, s: &State) -> bool {
    let mut probe = s.clone();
    probe.pages.clear();
    probe.page_cursor = 0;
    let landed = probe.confirmed[0].max(1);
    probe.confirmed[0] = landed;
    probe.commits[0] = probe.commits[0].max(landed);
    m.next_state(&probe, Step::NextPage).is_some()
}

/// What any page says of itself, whatever the model: no move past the position it reflects, and no cursor past it either.
fn keeps_to_itself(page: &HistoryPage) -> Result<(), String> {
    let reflects = page.reflects.position;
    let past = |position: u64| reflects.is_none_or(|at| position > at);
    if let Some(one) = page.moves.iter().find(|one| past(one.position)) {
        return Err(format!("a page reflecting {reflects:?} holds the move at {}", one.position));
    }
    if let Some(next) = page.next.filter(|next| past(next.after)) {
        return Err(format!("a page reflecting {reflects:?} leaves a cursor after {}", next.after));
    }
    Ok(())
}

/// The page both gave, or neither: refused where the model's door refuses, and otherwise the move at the model's cursor, at the
/// position the model decided it at. The model counts positions from 1 and the machine from 0.
fn pages_agree(m: &Stream, s: &State, next: &Option<State>, real: &mut Real, reached: &mut Reached) -> Result<(), String> {
    let outcome = real.page().map_err(|why| format!("the machine could not serve a page: {why:?}"))?;
    let asked_after = real.cursor;
    let landed = s.confirmed[0];
    let decided = |at: u8| u64::from(at).checked_sub(1);
    match (next, outcome) {
        (Some(t), HistoryOutcome::Page(page)) => {
            keeps_to_itself(&page)?;
            let Some(&(cursor, at)) = t.pages.last() else {
                return Err("the model's page went nowhere".into());
            };
            let held: Vec<u64> = page.moves.iter().map(|one| one.position).collect();
            if held != [u64::from(cursor)] || page.reflects.position != decided(at) {
                return Err(format!(
                    "the model's page holds the move at {cursor}, decided at {:?}, and the machine's holds {held:?}, decided at {:?}",
                    decided(at),
                    page.reflects.position
                ));
            }
            let last = page.moves.last().map(|one| one.position);
            if page.next.is_some_and(|next| Some(next.after) != last) {
                return Err(format!("a page holding {held:?} leaves a cursor after {:?}", page.next));
            }
            real.cursor = last;
            reached.pages += 1;
            reached.after_a_cursor += usize::from(asked_after.is_some());
            reached.with_a_write_on_its_way += usize::from(s.commits[0] > s.confirmed[0]);
        }
        (Some(t), other) => {
            return Err(format!("the model's page holds the move at {:?}, and the machine said {other:?}", t.pages.last()));
        }
        (None, HistoryOutcome::Refused { .. }) if !the_model_lets_a_page_go(m, s) => {
            reached.refused += 1;
            reached.refused_with_a_cursor += usize::from(asked_after.is_some());
            reached.refused_after_the_answer += usize::from(s.answered);
        }
        (None, HistoryOutcome::Absent { .. }) if the_model_lets_a_page_go(m, s) && landed == 0 => reached.absent += 1,
        (None, HistoryOutcome::Page(page)) if the_model_lets_a_page_go(m, s) && page.moves.is_empty() => {
            keeps_to_itself(&page)?;
            if page.reflects.position != decided(landed) {
                return Err(format!("an empty page reflects {:?}, and {landed} moves have landed", page.reflects.position));
            }
            reached.empty += 1;
            reached.with_a_write_on_its_way += usize::from(s.commits[0] > s.confirmed[0]);
        }
        (None, other) => {
            let door = if the_model_lets_a_page_go(m, s) { "lets one go" } else { "refuses it" };
            return Err(format!("the model gives no page, its door {door}, with the cursor at {}, and the machine said {other:?}", s.page_cursor));
        }
    }
    Ok(())
}

/// What the model says this step did, and what the code did.
fn step_both(m: &Stream, s: &State, step: Step, real: &mut Real, reached: &mut Reached) -> Result<Option<State>, String> {
    let next = m.next_state(s, step);
    let failed = |why: MachineError| format!("the machine could not run: {why:?}");
    match step {
        Step::Commit(_) if next.is_some() => match real.commit(s.commits[0]).map_err(failed)? {
            MoveReply::Applied { position } if position == u64::from(s.commits[0]) => reached.commits += 1,
            other => return Err(format!("the model's move {} committed, and the machine said {other:?}", s.commits[0])),
        },
        Step::Confirm(_) => {
            let landed = real.confirm();
            if landed != next.is_some() {
                return Err(format!("the model {} a write, and the machine {}", if next.is_some() { "landed" } else { "had no" }, if landed { "landed one" } else { "had none" }));
            }
            reached.landed += usize::from(landed);
        }
        Step::TakeGrant => {
            let asked = ControlRequest::Take { grant: the_grant(), principal: person(OWNER), key: real.key("take") };
            let (reply, wrote) = real.ask_control(&asked).map_err(failed)?;
            match (&next, &reply, wrote) {
                (Some(_), ControlReply::Committed { .. }, true) => reached.takes += 1,
                (None, ControlReply::Refused { .. }, false) => reached.takes_refused += 1,
                _ => return Err(format!("the model {} the grant, and the control actor said {reply:?}, wrote {wrote}", if next.is_some() { "took" } else { "had no" })),
            }
        }
        // An ask of the node's that finds nothing new adopts what it has, as a node's program does on its period.
        Step::Adopt => real.adopt().map_err(failed)?,
        Step::NextPage if s.pages.len() < m.size.pages as usize => pages_agree(m, s, &next, real, reached)?,
        // The barrier's answer is not on main: nothing of the code is asked here.
        _ => {}
    }
    Ok(next)
}

/// With the step taken, the two hold the same: as many moves landed and written, the grant in the log and on the node.
fn agree(s: &State, real: &mut Real) -> Result<(), String> {
    let (landed, written) = (real.landed.commits(), real.holder.commits());
    if landed != usize::from(s.confirmed[0]) || written != usize::from(s.commits[0]) {
        return Err(format!(
            "the model has {} moves written and {} landed, and the machine {written} and {landed}",
            s.commits[0], s.confirmed[0]
        ));
    }
    let in_the_log = real.the_log_gives_it().map_err(|why| format!("the control actor could not read: {why:?}"))?;
    if in_the_log == s.grant_taken {
        return Err(format!("the model's grant is {}, and the control actor's log {} it", if s.grant_taken { "taken" } else { "held" }, if in_the_log { "gives" } else { "doesn't give" }));
    }
    if real.the_node_gives_it() == s.adopted {
        return Err(format!("the model's node has {} the taking, and the real node {} the grant", if s.adopted { "adopted" } else { "not adopted" }, if s.adopted { "still holds" } else { "doesn't hold" }));
    }
    Ok(())
}

fn walk(m: &Stream, seed: u64, reached: &mut Reached) -> Result<(), String> {
    let mut s = m.init_states().remove(0);
    let mut real = Real::new()?;
    let mut random = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut taken = vec![];
    let mut draw = |range: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random % range as u64) as usize
    };
    agree(&s, &mut real)?;
    for _ in 0..LONGEST_WALK {
        let mut steps = vec![];
        m.actions(&s, &mut steps);
        // The stream, its feeds and the wait have no code on main to ask.
        steps.retain(|step| matches!(step, Step::Commit(_) | Step::Confirm(_) | Step::TakeGrant | Step::Adopt | Step::Answer | Step::NextPage));
        // Mostly what can go on, so a walk gets somewhere, and sometimes anything, so a refusal is asked for too.
        let can_go: Vec<Step> = steps.iter().copied().filter(|step| m.next_state(&s, *step).is_some_and(|t| t != s)).collect();
        let among = if can_go.is_empty() || draw(4) == 0 { &steps } else { &can_go };
        let step = among[draw(among.len())];
        taken.push(step);
        let next = step_both(m, &s, step, &mut real, reached).map_err(|why| format!("{why}\n  after {taken:?}"))?;
        if let Some(next) = next {
            s = next;
        }
        reached.steps += 1;
        agree(&s, &mut real).map_err(|why| format!("{why}\n  after {taken:?}"))?;
    }
    Ok(())
}

/// Every walk at every size, on the model with this rule out or none.
fn walks(without: Option<&'static str>) -> Result<Reached, String> {
    let mut reached = Reached::default();
    for (size, sets) in SIZES {
        let sets: Vec<(String, u32)> = sets.iter().map(|(name, number)| ((*name).to_owned(), *number)).collect();
        let m = Stream::at(size, &sets, without).ok_or("no such size")?;
        for seed in 1..=WALKS {
            walk(&m, seed, &mut reached).map_err(|why| format!("{} seed {seed}: {why}", m.size.name))?;
        }
    }
    Ok(reached)
}

/// The rules `checks/models-of-the-rest/walks.txt` names for this tie, which that check holds to be the model's.
fn named_in_walks() -> Result<Vec<String>, String> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../checks/models-of-the-rest/walks.txt");
    let text = std::fs::read_to_string(path).map_err(|why| format!("{path}: {why}"))?;
    let row = text.lines().filter(|line| !line.starts_with('#')).find(|line| line.split('|').next().is_some_and(|tie| tie.trim() == "stream-tie"));
    let rules = row.and_then(|row| row.split('|').nth(2)).ok_or_else(|| format!("{path} has no row for stream-tie"))?;
    Ok(rules.split_whitespace().map(str::to_owned).collect())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("walk") {
        eprintln!("usage: stream-tie walk [rule ...]");
        return ExitCode::from(2);
    }
    let named = if args.len() > 1 { Ok(args[1..].to_vec()) } else { named_in_walks() };
    let named = match named {
        Ok(named) => named,
        Err(why) => {
            println!("stream-tie: {why}");
            return ExitCode::from(2);
        }
    };
    let reached = match walks(None) {
        Ok(reached) => reached,
        Err(why) => {
            println!("stream-tie: {why}");
            return ExitCode::from(1);
        }
    };
    let Reached {
        steps,
        commits,
        landed,
        pages,
        after_a_cursor,
        refused,
        refused_with_a_cursor,
        refused_after_the_answer,
        empty,
        absent,
        with_a_write_on_its_way,
        takes,
        takes_refused,
    } = reached;
    let said = format!(
        "{steps} steps, {commits} moves written and {landed} landed, {pages} pages that held a move ({after_a_cursor} after a cursor), \
         {refused} pages refused ({refused_with_a_cursor} with a cursor, {refused_after_the_answer} after the answer), {empty} empty pages, \
         {absent} of a record not there, {with_a_write_on_its_way} read with a write on its way, {takes} grants taken and {takes_refused} \
         takes refused"
    );
    // Walks that never got there would agree with anything.
    if pages < 700
        || after_a_cursor < 500
        || refused_with_a_cursor < 300
        || refused_after_the_answer < 1000
        || empty < 1000
        || absent < 100
        || with_a_write_on_its_way < 300
        || takes < 300
        || takes_refused < 1000
    {
        println!("stream-tie: {said} say too little");
        return ExitCode::from(1);
    }
    println!("stream-tie: {WALKS} walks at each of {} sizes, {said}, the model and the machine at one on each", SIZES.len());
    let mut failed = false;
    for named in &named {
        let Some(rule) = model::RULES.iter().find(|rule| rule.name == named.as_str()) else {
            println!("stream-tie: {named} is no rule of the model");
            return ExitCode::from(1);
        };
        match walks(Some(rule.name)) {
            Ok(_) => {
                println!("stream-tie: without {named}, the walks found the model and the machine at one: they don't hold the code to it");
                failed = true;
            }
            Err(why) => println!("stream-tie: without {named}: {}", why.lines().next().unwrap_or_default()),
        }
    }
    if failed { ExitCode::from(1) } else { ExitCode::SUCCESS }
}
