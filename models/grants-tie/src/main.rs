//! `grants-tie walk`: seeded walks of the grants-held model's steps, each asked of the real code too: the control actor on the
//! one machine a host makes (`ServedMachine`), over rows in memory, and each node's following of its grants (`FollowedGrants`),
//! as a node's program runs it. At each step the two must agree on whether a change was written or refused, which grants
//! count, which decisions wait, and what each node has heard and decides under. Then each rule `walks.txt` says this holds is
//! taken out of the model in turn, and some walk must find the machine still keeping it. `README.md` says what this reaches
//! and what it doesn't.
//!
//! Since decision 191 (l) the app has no owners: who may give or take a role is what the policy of the version the pointer
//! names permits (S-POLICY-09). The app here serves one version from the start: at most sizes the model's content 1, as
//! UniKon's ports say it, where the role `owner` may make every change; at `second` the model's content 2, where the role
//! `editor` may and the role `owner` may do nothing. At both the platform, as UniKon's control plane calls, may give and take
//! roles.
#[path = "../../kernel/stateright/grants-held/src/model.rs"]
mod model;
#[path = "../../kernel/stateright/grants-held/src/props.rs"]
mod props;

use model::{Asked, Authority, Change, Entry, Grants, Role, ROLES, State, Step, Who, entries, fold, permitted};
use small::Small;
use stateright::Model;
use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::Waker;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{AppChange, AppPart, Decision, Grantable, Policy, RoleRef, Statement, What};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::values::{Int, Name, OpaqueId, Time};
use temper_kernel::commit::{CommitRecord, Serving};
use temper_kernel::control::{CONTROL_ACTOR, ControlReply, ControlRequest, GrantAsked, grants_in, pending_decisions};
use temper_kernel::grants::{AdoptedGrants, FollowedGrants, HeldGrants};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::refusal;
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::served::{HeldBundle, NodeBundles, ServedMachine};
use temper_kernel::{ActorMachine, MachineError, NodeRow, OnNode, Row, Txn};
use temper_policy::CedarDoors;

/// Each size's door or nodes, and how many walks of it. A door's walk ends once its log is full, after a few steps, so it takes
/// many to try each caller's refusals; a node's goes on reading and hearing. Each serves content 1 only: a deploy is three
/// commits on the machine (propose, end admission, deploy) and one entry in the model, so `two-versions` isn't walked, and
/// `board-tie` walks the pointer.
const SIZES: [(&str, u64); 5] = [("default", 3_000), ("long", 3_000), ("second", 3_000), ("lost-tail", 400), ("adoption", 400)];
const LONGEST_WALK: usize = 40;
const TENANT: u128 = 7;
const APP: u128 = 1;
/// The rules `checks/models-of-the-rest/walks.txt` names for this tie, as it was when this was built.
const WALKS_TXT: &str = include_str!("../../../checks/models-of-the-rest/walks.txt");

/// The transaction, at the seam: the rows a holder has, at the epoch it holds. It's what the runtime gives a handler, in memory.
#[derive(Clone, Default)]
struct Rows {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    epoch: u64,
    running: Option<RunningScope>,
}

/// No node's board stands under these rows: the app has one bundle, so its control actor tells its node nothing of a pointer.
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

/// Where one life of a node keeps what it has adopted, as a node's program keeps it: `temper-serve` and the simulator each have one.
/// It wakes each start that waits once it adopts any, as `temper_host::grants` does.
#[derive(Clone, Debug, Default)]
struct GrantsHere {
    adopted: Arc<Mutex<Option<AdoptedGrants>>>,
    needed: Arc<AtomicBool>,
    starts: Arc<Mutex<Vec<(String, Waker)>>>,
}

impl HeldGrants for GrantsHere {
    fn again(&self) -> Box<dyn HeldGrants> {
        Box::new(self.clone())
    }
    fn adopted(&self) -> Option<AdoptedGrants> {
        self.adopted.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
    fn adopt(&self, grants: AdoptedGrants) {
        *self.adopted.lock().unwrap_or_else(PoisonError::into_inner) = Some(grants);
        let starts = std::mem::take(&mut *self.starts.lock().unwrap_or_else(PoisonError::into_inner));
        starts.into_iter().for_each(|(_, waker)| waker.wake());
    }
    fn need(&self) {
        self.needed.store(true, Ordering::Relaxed);
    }
    fn needed(&self) -> bool {
        self.needed.load(Ordering::Relaxed)
    }
    fn wake_when_adopted(&self, start: &str, waker: &Waker) -> bool {
        let mut starts = self.starts.lock().unwrap_or_else(PoisonError::into_inner);
        match starts.iter_mut().find(|(one, _)| one == start) {
            Some((_, kept)) => {
                kept.clone_from(waker);
                false
            }
            None => {
                starts.push((start.to_owned(), waker.clone()));
                true
            }
        }
    }
    fn stop_waking(&self, start: &str) {
        self.starts.lock().unwrap_or_else(PoisonError::into_inner).retain(|(one, _)| one != start);
    }
}

fn name(text: &str) -> Name {
    Name::parse(text).unwrap_or_else(|_| unreachable!("{text} is a name"))
}

fn id_of(who: Who) -> &'static str {
    match who {
        Who::Maker => "maker",
        Who::SecondPerson => "second-person",
        Who::Member => "member",
        Who::AgentForMaker => "agent-of-maker",
        Who::TimerOfMaker => "timer-of-maker",
        Who::Approver => "approver",
        Who::Guest => "guest",
        Who::TheApp => "the-app",
        Who::Platform => "platform",
    }
}

fn id(who: Who) -> OpaqueId {
    OpaqueId::new(id_of(who).to_owned())
}

/// The role's name as the bundle declares it. No kernel rule reads either (S-POLICY-09).
fn role_name(role: Role) -> &'static str {
    match role {
        Role::Owner => "owner",
        Role::Editor => "editor",
    }
}

fn role(role: Role) -> Grantable {
    Grantable::Role(RoleRef(name(role_name(role))))
}

/// What a person's ask for a role names, as a pending decision holds it.
fn asked_for(role: Role) -> &'static str {
    match role {
        Role::Owner => "Own",
        Role::Editor => "Edit",
    }
}

/// Who each of the model's callers is to the door. A guest is a person (S-POLICY-11's default), and on `main` holds no link.
/// The approver and a timer reach the control actor by no route on `main`, so they are none.
fn principal(who: Who) -> Option<Principal> {
    Some(match who {
        Who::Maker | Who::SecondPerson | Who::Member | Who::Guest => Principal::verified(CallerKind::Person, id(who), Some(id(who))),
        Who::AgentForMaker => Principal::verified_agent(id(who), id(Who::Maker), None),
        Who::TheApp => Principal::verified(CallerKind::App, id(who), None),
        Who::Platform => Principal::verified(CallerKind::Platform, id(who), None),
        Who::TimerOfMaker | Who::Approver => return None,
    })
}

/// The request a caller sends for this entry, if `main` has one, under a key of its own.
fn request(entry: Entry, key: u64) -> Option<ControlRequest> {
    let key_of = |what: &str| format!("{what}-{key}");
    Some(match entry {
        Entry::GiveRole { by, to, role: r } if to != Who::Guest => {
            ControlRequest::Give { grant: GrantAsked::of(id(to), role(r)), principal: principal(by)?, key: key_of("give") }
        }
        Entry::TakeRole { by, from, role: r } => {
            ControlRequest::Take { grant: GrantAsked::of(id(from), role(r)), principal: principal(by)?, key: key_of("take") }
        }
        Entry::Ask(Asked::Role(who, r)) if who != Who::Approver => ControlRequest::AskDecision {
            asked: refusal::Asked::Move { action: name(asked_for(r)) },
            record: OpaqueId::new(CONTROL_ACTOR.to_owned()),
            principal: principal(who)?,
        },
        _ => return None,
    })
}

/// A giving of what its holder already holds, by a caller the version permits: the model's door has it as no change, and the
/// code writes a second row, which `grants_in` reads as the one holder. SPEC says neither, so it's left out, and the README
/// says so.
fn gives_what_is_held(held: &Authority, entry: Entry) -> bool {
    match entry {
        Entry::GiveRole { by, to, role } => held.roles.contains(&(role, to)) && permitted(held, by, Change::Give(role), true),
        _ => false,
    }
}

/// The app's one version, the model's content `first`. At content 1, as UniKon's ports say it, the role owner may give and
/// take any role and read the grants. At content 2 the role editor may, the role owner may nothing, and the platform may
/// take no role. At both the platform, as UniKon's control plane calls, may give and take roles: here by the app's own
/// statements, which the library's built-ins now say too (S-POLICY-09, decision 192 (d)), and content 2's forbid overrides
/// both.
fn held(first: u8) -> HeldBundle {
    let statement = |who, what| Statement { decision: Decision::Permit, who, what, condition: None };
    let forbid = |who, what| Statement { decision: Decision::Forbid, who, what, condition: None };
    let changes = if first == 1 { Role::Owner } else { Role::Editor };
    let role = || temper_ir::kinds::policy::Who::Role(RoleRef(name(role_name(changes))));
    let platform = || temper_ir::kinds::policy::Who::Caller(CallerKind::Platform);
    let statements = vec![
        statement(role(), What::ChangesOfApp(AppChange::GiveGrant)),
        statement(role(), What::ChangesOfApp(AppChange::TakeGrant)),
        statement(role(), What::ReadsOfApp(AppPart::Grants)),
        statement(platform(), What::ChangesOfApp(AppChange::GiveGrant)),
        statement(platform(), What::ChangesOfApp(AppChange::TakeGrant)),
    ];
    let statements = if first == 2 {
        statements.into_iter().chain([forbid(platform(), What::ChangesOfApp(AppChange::TakeGrant))]).collect()
    } else {
        statements
    };
    let app = App {
        records: vec![],
        actions: vec![],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy { groups: vec![], roles: ROLES.iter().map(|r| name(role_name(*r))).collect(), statements },
        limits: vec![],
    };
    HeldBundle::of(app, Serving { bundle: format!("{:064x}", first), control_position: 0 })
}


fn control_name() -> String {
    format!("t{TENANT:032x}-a{APP:032x}-{CONTROL_ACTOR}")
}

/// One node of the model's: its following of the app's grants, where it keeps what it adopted, and each read on its way back.
struct Node {
    following: FollowedGrants,
    here: GrantsHere,
    reads: [Option<Vec<u8>>; 2],
}

/// The real control actor on one holder, what the model's steps have done with its rows, and the nodes that follow it.
struct Real {
    machine: ServedMachine,
    /// What the node holds, which a control request reads through.
    given: NodeBundles,
    /// What has landed, which a handler runs on.
    rows: Rows,
    /// A handler's write, not landed.
    tail: Option<Rows>,
    nodes: Vec<Node>,
    /// The next key a caller sends.
    key: u64,
}

impl Real {
    /// The app as UniKon's install leaves it, the model's `INSTALL`: the platform records its maker from its create-app commit
    /// (position 0, where the model has the maker's first deploy, which the machine serves from the start), and gives the maker
    /// the role owner (position 1). Each node has adopted both, as the model's nodes start.
    fn new(m: &Grants) -> Result<Self, String> {
        let (nodes, install) = (m.size.nodes, m.install());
        let first = match install.first() {
            Some(Entry::Deploy { content, .. }) => *content,
            _ => return Err("the model's install deploys nothing".into()),
        };
        if !held(first).reads_grants() {
            return Err("the app reads no grant, so no node would follow them".into());
        }
        let running = mint_running(&control_name()).map_err(|why| format!("{why:?}"))?;
        let RunningScope::Actor(actor) = &running else {
            return Err("a control actor's name is no actor's".into());
        };
        let mut given = NodeBundles::default();
        given.hold(&actor.app(), held(first));
        let rows = Rows { rows: BTreeMap::new(), epoch: 1, running: Some(running) };
        let machine = Self::started(&rows, &given).map_err(|why| format!("{why:?}"))?;
        let nodes = (0..nodes)
            .map(|_| {
                let here = GrantsHere::default();
                Node { following: FollowedGrants::of(control_name(), here.again()), here, reads: [None, None] }
            })
            .collect();
        let mut real = Self { machine, given, rows, tail: None, nodes, key: 0 };
        let maker = ControlRequest::maker(0, id(Who::Maker)).map_err(|why| format!("{why:?}"))?;
        let Some(&Entry::GiveRole { by, to, role: r }) = install.get(1) else {
            return Err("the model's install gives no role".into());
        };
        let give = ControlRequest::Give { grant: GrantAsked::of(id(to), role(r)), principal: principal(by).ok_or("no platform")?, key: "install".into() };
        for (what, asked) in [("the platform's record of the maker", maker), ("the platform's giving of owner", give)] {
            let (reply, wrote) = real.ask(&asked).map_err(|why| format!("{why:?}"))?;
            if !wrote {
                return Err(format!("{what} wrote nothing: {reply:?}"));
            }
            real.rows = real.tail.take().unwrap_or_default();
        }
        for node in 0..real.nodes.len() {
            let asked = real.nodes[node].following.ask().ok_or("a node's ask has no bytes")?;
            let answer = real.answer(&asked).map_err(|why| format!("{why:?}"))?;
            real.nodes[node].following.heard(Some(&answer));
        }
        Ok(real)
    }

    /// A holder's machine, as a host makes one and starts it: on what its restore holds.
    fn started(rows: &Rows, given: &NodeBundles) -> Result<ServedMachine, MachineError> {
        let mut machine = ServedMachine::default();
        if let Some(RunningScope::Actor(actor)) = &rows.running {
            machine.serves(given, actor);
        }
        machine.recovered(rows.running.as_ref(), &mut rows.clone()).map_err(|why| MachineError(format!("{why:?}")))?;
        Ok(machine)
    }

    /// What the control actor answers this, as a handler has it answered on these rows.
    fn handled(&mut self, asked: &[u8], on: &mut Rows) -> Result<Vec<u8>, MachineError> {
        // The door of the version the pointer names, as a host makes it (S-POLICY-09).
        let answered = self.machine.handle_on_node(asked, &self.given, &CedarDoors, on);
        answered.ok_or_else(|| MachineError(String::from("the control actor did not take this")))?
    }

    /// Asks the actor as a handler would. `Ok` says whether it wrote, and keeps what it wrote as a tail.
    fn ask(&mut self, request: &ControlRequest) -> Result<(ControlReply, bool), MachineError> {
        let mut after = self.rows.clone();
        let reply = ControlReply::from_bytes(&self.handled(&request.to_bytes()?, &mut after)?)?;
        let wrote = after.rows != self.rows.rows;
        if wrote {
            self.tail = Some(after);
        }
        Ok((reply, wrote))
    }

    /// What a node's ask gets back, with nothing left behind: it reads what has landed.
    fn answer(&mut self, asked: &[u8]) -> Result<Vec<u8>, MachineError> {
        let mut seen = self.rows.clone();
        let reply = self.handled(asked, &mut seen)?;
        if seen.rows != self.rows.rows {
            return Err(MachineError("a read of the grants wrote a row".into()));
        }
        Ok(reply)
    }

    /// The control actor's log as its rows hold it.
    fn commits(&self) -> Result<Vec<CommitRecord>, MachineError> {
        let rows = self.rows.rows.iter().filter(|(key, _)| key.starts_with(LOG_PREFIX));
        rows.map(|(_, row)| CommitRecord::from_row(row)).collect()
    }
}

/// Who holds which role, by what each grant gives.
fn holders<'a>(grants: impl Iterator<Item = (&'a OpaqueId, &'a Grantable)>) -> BTreeSet<(String, String)> {
    let mut held = BTreeSet::new();
    for (holder, gives) in grants {
        match gives {
            Grantable::Role(RoleRef(r)) => held.insert((r.as_str().to_owned(), holder.as_str().to_owned())),
            other => held.insert((format!("a grant of {other:?}"), holder.as_str().to_owned())),
        };
    }
    held
}

/// The same, as the model's projection of its log says.
fn model_holders(held: &Authority) -> BTreeSet<(String, String)> {
    held.roles.iter().map(|(r, who)| (role_name(*r).to_owned(), id_of(*who).to_owned())).collect()
}

/// What the model says this step did, and what the machine says it did: a change the model's door lets through is one the
/// machine writes, at the same position, and one it refuses the machine refuses.
fn step_both(m: &Grants, s: &State, step: Step, real: &mut Real) -> Result<Option<State>, String> {
    let failed = |why: MachineError| format!("{step:?}: the machine could not run: {why:?}");
    match step {
        Step::Do(entry) => {
            let refused = m.refuses(s, entry);
            real.key += 1;
            let request = request(entry, real.key).ok_or_else(|| format!("{entry:?} has no request"))?;
            let (reply, wrote) = real.ask(&request).map_err(failed)?;
            if refused == wrote {
                let model = if refused { "refuses it" } else { "lets it through" };
                let machine = if wrote { "wrote a row" } else { "wrote none" };
                return Err(format!("{entry:?}: the model's door {model} and the machine {machine}, answering {reply:?}"));
            }
            let at = s.log.len() as u64;
            // An ask that already waits hears of the one that waits, as the model's log has it.
            let waits = s.log.iter().position(|one| *one == entry && matches!(one, Entry::Ask(_))).map(|at| at as u64);
            let answered = match reply {
                ControlReply::Committed { position } => wrote && position == at,
                ControlReply::DecisionWaits { decision } => if wrote { decision == at } else { waits == Some(decision) },
                ControlReply::Refused { .. } => !wrote,
                _ => false,
            };
            if !answered {
                return Err(format!("{entry:?}: the machine {} and answered {reply:?}, with the model's next position {at}", if wrote { "wrote" } else { "wrote nothing" }));
            }
            Ok(if refused { None } else { m.next_state(s, step) })
        }
        Step::Land => {
            let next = m.next_state(s, step);
            if next.is_some() {
                real.rows = real.tail.take().ok_or("Land: the model has a tail and the machine none")?;
            }
            Ok(next)
        }
        // The holder is gone with its write: the next one starts on what landed, at a new epoch.
        Step::LoseTheTail => {
            let next = m.next_state(s, step);
            if next.is_some() {
                real.tail.take().ok_or("LoseTheTail: the model has a tail and the machine none")?;
                real.rows.epoch += 1;
                real.machine = Real::started(&real.rows, &real.given).map_err(failed)?;
            }
            Ok(next)
        }
        // The node's program asks the control actor what its log says, and the answer is on its way back.
        Step::Read(node) => {
            let slot = s.nodes[node as usize].reads.iter().position(Option::is_none);
            let next = m.next_state(s, step);
            if let (Some(_), Some(slot)) = (&next, slot) {
                let asked = real.nodes[node as usize].following.ask().ok_or("a node's ask has no bytes")?;
                let answer = real.answer(&asked).map_err(failed)?;
                real.nodes[node as usize].reads[slot] = Some(answer);
            }
            Ok(next)
        }
        // That answer arrives, and the node's program hands it to its following.
        Step::Hear(node, read) => {
            let next = m.next_state(s, step);
            if next.is_some() {
                let node = &mut real.nodes[node as usize];
                let answer = node.reads[read as usize].take().ok_or("Hear: the model has a read on its way and the machine none")?;
                node.following.heard(Some(&answer));
            }
            Ok(next)
        }
        _ => Ok(None),
    }
}

/// With the step taken, the two read the same: which grants count, which decisions wait, what the control actor tells a node,
/// and on each node what it has heard and what it decides under.
fn agree(s: &State, real: &mut Real) -> Result<(), String> {
    let failed = |why: MachineError| format!("the machine could not read: {why:?}");
    let commits = real.commits().map_err(failed)?;
    let model = model_holders(&fold(&s.log));
    let counted = grants_in(&commits);
    let counted = holders(counted.iter().map(|one| (&one.holder, &one.gives)));
    if counted != model {
        return Err(format!("the model's role holders are {model:?} and grants_in says {counted:?}"));
    }
    let waiting: BTreeSet<(String, String)> = s
        .log
        .iter()
        .filter_map(|entry| match entry {
            Entry::Ask(Asked::Role(who, r)) => Some((id_of(*who).to_owned(), asked_for(*r).to_owned())),
            _ => None,
        })
        .collect();
    let pending: BTreeSet<(String, String)> = pending_decisions(&commits)
        .into_iter()
        .map(|one| {
            let action = match one.asked {
                refusal::Asked::Move { action } => action.as_str().to_owned(),
                refusal::Asked::Read { record } => format!("a read of {}", record.as_str()),
            };
            (one.caller.id().as_str().to_owned(), action)
        })
        .collect();
    if pending != waiting {
        return Err(format!("the model's log asks {waiting:?} and the machine's pending decisions are {pending:?}"));
    }
    let now = Time(Int::from_i128(1_000));
    for (number, node) in real.nodes.iter().enumerate() {
        let view = &s.nodes[number];
        for (slot, read) in node.reads.iter().enumerate() {
            let real_read = match read.as_deref().map(ControlReply::from_bytes) {
                None => None,
                Some(Ok(ControlReply::Grants { position, .. })) => Some(position),
                Some(other) => return Err(format!("node {number}'s read {slot} came back as {other:?}")),
            };
            if real_read != view.reads[slot].map(u64::from) {
                return Err(format!("node {number}'s read {slot} saw {:?} in the model and {real_read:?} of the machine", view.reads[slot]));
            }
        }
        let adopted = node.here.adopted();
        let position = adopted.as_ref().map_or(0, |one| one.position);
        if position != u64::from(view.position) {
            return Err(format!("node {number} is at {} in the model and has adopted {position} of the machine's", view.position));
        }
        if let Some(adopted) = adopted {
            let under = adopted.authority_at(&now);
            let decides = holders(under.grants.iter().map(|one| (&one.holder, &one.gives)));
            let model = model_holders(&fold(&s.log[..(view.position as usize).min(s.log.len())]));
            if decides != model {
                return Err(format!("node {number} decides under {model:?} in the model and {decides:?} on the machine"));
            }
        }
    }
    Ok(())
}

/// What the walks reached, so that walks that never got there can't pass for ones that agreed.
#[derive(Default)]
struct Reached {
    steps: usize,
    landed: usize,
    refused: usize,
    roles_given: usize,
    roles_taken: usize,
    owner_passed_on: usize,
    platform_gave: usize,
    refused_by_the_version: usize,
    named_owner_refused: usize,
    lost: usize,
    older_heard: usize,
    decided_under: usize,
}

impl Reached {
    fn count(&mut self, s: &State, step: Step, next: Option<&State>) {
        self.steps += 1;
        let held = fold(&s.log);
        match (step, next) {
            (Step::Do(_), Some(_)) => {}
            (Step::Do(entry), None) => {
                self.refused += 1;
                let change = match entry {
                    Entry::GiveRole { by, role, .. } => Some((by, Change::Give(role))),
                    Entry::TakeRole { by, role, .. } => Some((by, Change::Take(role))),
                    _ => None,
                };
                if change.is_some_and(|(by, change)| !permitted(&held, by, change, true)) {
                    self.refused_by_the_version += 1;
                    let holds_owner = change.and_then(|(by, _)| by.holds_the_grants_of()).is_some_and(|p| held.holds(p, Role::Owner));
                    self.named_owner_refused += usize::from(held.content == 2 && holds_owner);
                }
            }
            (Step::Land, Some(next)) => {
                self.landed += 1;
                match next.log.last() {
                    Some(Entry::GiveRole { by: Who::Platform, .. }) => {
                        self.roles_given += 1;
                        self.platform_gave += 1;
                    }
                    Some(Entry::GiveRole { to, role: Role::Owner, .. }) if *to != Who::Maker => {
                        self.roles_given += 1;
                        self.owner_passed_on += 1;
                    }
                    Some(Entry::GiveRole { .. }) => self.roles_given += 1,
                    Some(Entry::TakeRole { .. }) => self.roles_taken += 1,
                    _ => {}
                }
            }
            (Step::LoseTheTail, Some(_)) => self.lost += 1,
            (Step::Hear(node, read), Some(next)) => {
                let heard = s.nodes[node as usize].reads[read as usize];
                if heard.is_some_and(|heard| heard < s.nodes[node as usize].position) {
                    self.older_heard += 1;
                }
                self.decided_under += usize::from(next.nodes[node as usize].position > 0);
            }
            _ => {}
        }
    }
}

fn walk(size: &str, seed: u64, without: Option<&'static str>, reached: &mut Reached) -> Result<(), String> {
    let m = Grants::at(size, &[], without).ok_or("no such size")?;
    let mut s = m.init_states().remove(0);
    let mut real = Real::new(&m)?;
    let mut random = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut taken = vec![];
    let mut draw = |range: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random % range as u64) as usize
    };
    let plain = [
        Entry::GiveRole { by: Who::Maker, to: Who::Member, role: Role::Editor },
        Entry::TakeRole { by: Who::Maker, from: Who::Member, role: Role::Editor },
    ];
    let most = (m.start() + m.size.entries) as usize;
    for _ in 0..LONGEST_WALK {
        let mut steps = vec![];
        m.actions(&s, &mut steps);
        steps.retain(|step| matches!(step, Step::Land | Step::LoseTheTail | Step::Read(_) | Step::Hear(..)));
        // The door: every move a caller of this size could try that `main` has a request for, not only those the model lets
        // through, so a refusal is asked for too.
        if s.tail.is_none() && s.log.len() < most {
            let tried = if m.size.plain_changes { plain.to_vec() } else { entries(&m.size, &s) };
            let held = fold(&s.log);
            let asked = |entry: &Entry| request(*entry, 0).is_some() && !gives_what_is_held(&held, *entry);
            steps.extend(tried.into_iter().filter(asked).map(Step::Do));
        }
        if steps.is_empty() {
            break;
        }
        // Mostly what can go on, so a walk gets somewhere, and sometimes anything.
        let goes = |step: &Step| match step {
            Step::Do(entry) => !m.refuses(&s, *entry),
            other => m.next_state(&s, *other).is_some_and(|t| t != s),
        };
        let can_go: Vec<Step> = steps.iter().copied().filter(goes).collect();
        let among = if can_go.is_empty() || draw(3) == 0 { &steps } else { &can_go };
        let step = among[draw(among.len())];
        taken.push(step);
        let next = step_both(&m, &s, step, &mut real).map_err(|why| format!("{size} seed {seed}: {why}\n  after {taken:?}"))?;
        reached.count(&s, step, next.as_ref());
        if let Some(next) = next {
            s = next;
        }
        agree(&s, &mut real).map_err(|why| format!("{size} seed {seed}: {why}\n  after {taken:?}"))?;
    }
    Ok(())
}

/// Each rule `walks.txt` says this walk holds the code to.
fn rules_walked() -> Result<Vec<&'static str>, String> {
    let row = WALKS_TXT
        .lines()
        .filter(|line| !line.starts_with('#'))
        .find(|line| line.split('|').next().map(str::trim) == Some("grants-tie"))
        .ok_or("checks/models-of-the-rest/walks.txt has no row for grants-tie")?;
    let rules: Vec<&'static str> = row.split('|').nth(2).unwrap_or_default().split_whitespace().collect();
    if let Some(rule) = rules.iter().find(|rule| !model::RULES.iter().any(|one| one.name == **rule)) {
        return Err(format!("walks.txt names {rule}, which is no rule of the grants-held model"));
    }
    if rules.is_empty() {
        return Err("walks.txt names no rule for grants-tie".into());
    }
    Ok(rules)
}

fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() != Some("walk") {
        eprintln!("usage: grants-tie walk");
        return ExitCode::from(2);
    }
    let rules = match rules_walked() {
        Ok(rules) => rules,
        Err(why) => {
            println!("grants-tie: {why}");
            return ExitCode::from(2);
        }
    };
    let mut reached = Reached::default();
    for (size, walks) in SIZES {
        for seed in 1..=walks {
            if let Err(why) = walk(size, seed, None, &mut reached) {
                println!("grants-tie: {why}");
                return ExitCode::from(1);
            }
        }
    }
    let Reached { steps, landed, refused, roles_given, roles_taken, owner_passed_on, platform_gave, refused_by_the_version, named_owner_refused, lost, older_heard, decided_under } =
        reached;
    let said = format!(
        "{steps} steps, {landed} rows landed, {refused} refusals, {roles_given} roles given, {roles_taken} roles taken, {owner_passed_on} owners given to another, \
         {platform_gave} roles the platform gave, {refused_by_the_version} refusals of what the version doesn't permit, \
         {named_owner_refused} refusals of a holder of the role called owner where the version gives it nothing, {lost} tails lost, {older_heard} older answers heard, \
         {decided_under} answers decided under"
    );
    // Walks that never got there would agree with anything. The seeds are fixed, so the walks reach the same on each run, and
    // each floor is about half of what they reached when this was written, but for roles taken: content 2's forbid on the
    // platform's takes brought those down to 5,359, and the floor stays at 2,900, where it was before.
    let floors = [
        (refused, 5_400),
        (roles_given, 8_200),
        (roles_taken, 2_900),
        (owner_passed_on, 1_400),
        (platform_gave, 4_000),
        (refused_by_the_version, 4_500),
        (named_owner_refused, 570),
        (lost, 150),
        (older_heard, 130),
        (decided_under, 6_000),
    ];
    if floors.iter().any(|(reached, floor)| reached < floor) {
        println!("grants-tie: {said} say too little");
        return ExitCode::from(1);
    }
    // Each rule taken out of the model: a walk must then find the machine keeping what the model no longer does. Seeds go
    // round the sizes, so a rule of the nodes is found as soon as one of the door's.
    for rule in &rules {
        let mut found = None;
        let most = SIZES.iter().map(|(_, walks)| *walks).max().unwrap_or(0);
        'seeds: for seed in 1..=most {
            for (size, walks) in SIZES {
                if seed > walks {
                    continue;
                }
                if let Err(why) = walk(size, seed, Some(rule), &mut Reached::default()) {
                    found = Some(why);
                    break 'seeds;
                }
            }
        }
        match found {
            Some(why) => eprintln!("grants-tie: without {rule}: {why}"),
            None => {
                println!("grants-tie: with {rule} taken out of the model, every walk still agrees with the machine, so the walk doesn't hold the code to it");
                return ExitCode::from(1);
            }
        }
    }
    println!(
        "grants-tie: walks at {SIZES:?}, {said}, the model and the machine at one on each, and with each of the {} rules taken out of the model a walk finds the machine keeping it",
        rules.len()
    );
    ExitCode::SUCCESS
}
