//! `grants-tie walk`: seeded walks of the grants model's steps, each asked of the real code too: the control actor on the one
//! machine a host makes (`ServedMachine`), over rows in memory, and each node's following of its grants (`FollowedGrants`), as a
//! node's program runs it. At each step the two must agree on whether a change was written or refused, who the owners are, which
//! grants count, which decisions wait, and what each node has heard and decides under. Then each rule `walks.txt` says this
//! holds is taken out of the model in turn, and some walk must find the machine still keeping it. `README.md` says what this
//! reaches and what it doesn't.
#[path = "../../kernel/stateright/grants/src/model.rs"]
mod model;
#[path = "../../kernel/stateright/grants/src/props.rs"]
mod props;

use model::{Asked, Authority, Entry, Grants, State, Step, Who, entries, fold};
use small::Small;
use stateright::Model;
use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::Waker;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{AppPart, Decision, Grantable, Policy, RoleRef, Statement, What};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::values::{Int, Name, OpaqueId, Time};
use temper_kernel::commit::{CommitRecord, Serving};
use temper_kernel::control::{CONTROL_ACTOR, ControlReply, ControlRequest, GrantAsked, grants_in, owners_in, pending_decisions};
use temper_kernel::grants::{AdoptedGrants, FollowedGrants, HeldGrants};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::refusal;
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::served::{HeldBundle, NodeBundles, ServedMachine};
use temper_kernel::{ActorMachine, MachineError, NodeRow, OnNode, Row, Txn};
use temper_policy::CedarDoors;

/// Each size's door or nodes, and how many walks of it. A door's walk ends once its log is full, after a few steps, so it takes
/// many to try each caller's refusals; a node's goes on reading and hearing.
const SIZES: [(&str, u64); 4] = [("default", 3_000), ("long", 3_000), ("lost-tail", 400), ("adoption", 400)];
const LONGEST_WALK: usize = 40;
const TENANT: u128 = 7;
const APP: u128 = 1;
/// The role the app declares, by the name an app might give it, which gives no owner's powers (S-POLICY-09). The model's one role.
const ROLE: &str = "owner";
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
        Who::FirstOwner => "first-owner",
        Who::SecondPerson => "second-person",
        Who::Member => "member",
        Who::AgentForFirstOwner => "agent-of-first-owner",
        Who::TimerOfFirstOwner => "timer-of-first-owner",
        Who::Approver => "approver",
        Who::Guest => "guest",
        Who::TheApp => "the-app",
        Who::Platform => "platform",
    }
}

fn id(who: Who) -> OpaqueId {
    OpaqueId::new(id_of(who).to_owned())
}

/// Who each of the model's callers is to the door. A guest is a person (S-POLICY-11's default), and on `main` holds no link.
/// The approver and a timer armed by an owner reach the control actor by no route on `main`, so they are none.
fn principal(who: Who) -> Option<Principal> {
    Some(match who {
        Who::FirstOwner | Who::SecondPerson | Who::Member | Who::Guest => Principal::verified(CallerKind::Person, id(who), Some(id(who))),
        Who::AgentForFirstOwner => Principal::verified_agent(id(who), id(Who::FirstOwner), None),
        Who::TheApp => Principal::verified(CallerKind::App, id(who), None),
        Who::Platform => Principal::verified(CallerKind::Platform, id(who), None),
        Who::TimerOfFirstOwner | Who::Approver => return None,
    })
}

/// The request a caller sends for this entry, if `main` has one, under a key of its own.
fn request(entry: Entry, key: u64) -> Option<ControlRequest> {
    let role = || Grantable::Role(RoleRef(name(ROLE)));
    let key_of = |what: &str| format!("{what}-{key}");
    Some(match entry {
        // The platform's one move for an owner: what a create-app commit asks, or a tenant once the last owner is erased.
        Entry::GiveOwner { by: Who::Platform, to } => {
            ControlRequest::RecordOwner { owner: id(to), principal: principal(Who::Platform)?, key: format!("platform/{key}") }
        }
        Entry::GiveOwner { by, to } => ControlRequest::Give { grant: GrantAsked::of(id(to), Grantable::Ownership), principal: principal(by)?, key: key_of("give") },
        Entry::TakeOwner { by, from } => ControlRequest::Take { grant: GrantAsked::of(id(from), Grantable::Ownership), principal: principal(by)?, key: key_of("take") },
        Entry::GiveRole { by, to } if to != Who::Guest => ControlRequest::Give { grant: GrantAsked::of(id(to), role()), principal: principal(by)?, key: key_of("give") },
        Entry::TakeRole { by, from } => ControlRequest::Take { grant: GrantAsked::of(id(from), role()), principal: principal(by)?, key: key_of("take") },
        Entry::Ask(Asked::Role(who)) if who != Who::Approver => {
            ControlRequest::AskDecision { asked: refusal::Asked::Move { action: name("Join") }, record: OpaqueId::new(CONTROL_ACTOR.to_owned()), principal: principal(who)? }
        }
        Entry::Ask(Asked::Ownership(who)) => {
            ControlRequest::AskDecision { asked: refusal::Asked::Move { action: name("Own") }, record: OpaqueId::new(CONTROL_ACTOR.to_owned()), principal: principal(who)? }
        }
        _ => return None,
    })
}

/// A giving of what its holder already holds, by an owner or the agent acting for one: the model's door has it as no change,
/// and the code writes a second row, which `owners_in` and `grants_in` read as the one holder. SPEC says neither, so it's left
/// out, and the README says so.
fn gives_what_is_held(held: &Authority, entry: Entry) -> bool {
    let by_an_owner = |by: Who| by.holds_the_grants_of().is_some_and(|person| held.is_owner(person));
    match entry {
        Entry::GiveOwner { by, to } if by != Who::Platform => held.owners.contains(&to) && by_an_owner(by),
        Entry::GiveRole { by, to } => held.roles.contains(&to) && by_an_owner(by),
        _ => false,
    }
}

/// An app that declares one role and reads it, so a node's program follows its grants. Only its control actor runs here.
fn held() -> HeldBundle {
    let reads = Statement { decision: Decision::Permit, who: temper_ir::kinds::policy::Who::Role(RoleRef(name(ROLE))), what: What::ReadsOfApp(AppPart::Grants), condition: None };
    let app = App {
        records: vec![],
        actions: vec![],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy { groups: vec![], roles: vec![name(ROLE)], statements: vec![reads] },
        limits: vec![],
    };
    HeldBundle::of(app, Serving { bundle: format!("{:064x}", 1), control_position: 0 })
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
    /// The app as a create-app commit leaves it: its first owner recorded by the platform (S-POLICY-09), which the model has
    /// before its log's first entry.
    fn new(nodes: u8) -> Result<Self, String> {
        if !held().reads_grants() {
            return Err("the app reads no grant, so no node would follow them".into());
        }
        let running = mint_running(&control_name()).map_err(|why| format!("{why:?}"))?;
        let RunningScope::Actor(actor) = &running else {
            return Err("a control actor's name is no actor's".into());
        };
        let mut given = NodeBundles::default();
        given.hold(&actor.app(), held());
        let rows = Rows { rows: BTreeMap::new(), epoch: 1, running: Some(running) };
        let machine = Self::started(&rows, &given).map_err(|why| format!("{why:?}"))?;
        let nodes = (0..nodes)
            .map(|_| {
                let here = GrantsHere::default();
                Node { following: FollowedGrants::of(control_name(), here.again()), here, reads: [None, None] }
            })
            .collect();
        let mut real = Self { machine, given, rows, tail: None, nodes, key: 0 };
        let first = ControlRequest::first_owner(0, id(Who::FirstOwner)).map_err(|why| format!("{why:?}"))?;
        let (reply, wrote) = real.ask(&first).map_err(|why| format!("{why:?}"))?;
        if !wrote {
            return Err(format!("the platform's record of the first owner wrote nothing: {reply:?}"));
        }
        real.rows = real.tail.take().unwrap_or_default();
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

/// The model's position on a node, from what the machine's reply says: the machine's log holds the first owner's grant at its
/// position 0, which the model has before its first entry, so its positions are one ahead.
fn model_position(real: u64) -> u64 {
    real.saturating_sub(1)
}

/// Who holds ownership and who holds the role, by what each grant gives.
fn holders<'a>(grants: impl Iterator<Item = (&'a OpaqueId, &'a Grantable)>) -> (BTreeSet<String>, BTreeSet<String>) {
    let (mut owners, mut roles) = (BTreeSet::new(), BTreeSet::new());
    for (holder, gives) in grants {
        match gives {
            Grantable::Ownership => owners.insert(holder.as_str().to_owned()),
            Grantable::Role(RoleRef(role)) if role.as_str() == ROLE => roles.insert(holder.as_str().to_owned()),
            other => return (BTreeSet::from([format!("a grant of {other:?}")]), roles),
        };
    }
    (owners, roles)
}

/// The same, as the model's projection of its log says.
fn model_holders(held: &Authority) -> (BTreeSet<String>, BTreeSet<String>) {
    let owners = held.owners.iter().filter(|who| held.is_owner(**who)).map(|who| id_of(*who).to_owned()).collect();
    let roles = held.roles.iter().map(|who| id_of(*who).to_owned()).collect();
    (owners, roles)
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
            let at = s.log.len() as u64 + 1;
            // An ask that already waits hears of the one that waits, as the model's log has it.
            let waits = s.log.iter().position(|one| *one == entry && matches!(one, Entry::Ask(_))).map(|at| at as u64 + 1);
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

/// With the step taken, the two read the same: who the owners are, which grants count, which decisions wait, what the control
/// actor tells a node, and on each node what it has heard and what it decides under.
fn agree(s: &State, real: &mut Real) -> Result<(), String> {
    let failed = |why: MachineError| format!("the machine could not read: {why:?}");
    let commits = real.commits().map_err(failed)?;
    let held = fold(&s.log);
    let (owners, roles) = model_holders(&held);
    let machine_owners: BTreeSet<String> = owners_in(&commits).iter().map(|one| one.as_str().to_owned()).collect();
    if machine_owners != owners {
        return Err(format!("the model's owners are {owners:?} and owners_in says {machine_owners:?}"));
    }
    let counted = grants_in(&commits);
    let counted = holders(counted.iter().map(|one| (&one.holder, &one.gives)));
    if counted != (owners.clone(), roles.clone()) {
        return Err(format!("the model's owners and role holders are {:?} and grants_in says {counted:?}", (&owners, &roles)));
    }
    let waiting: BTreeSet<(String, String)> = s
        .log
        .iter()
        .filter_map(|entry| match entry {
            Entry::Ask(Asked::Role(who)) => Some((id_of(*who).to_owned(), "Join".to_owned())),
            Entry::Ask(Asked::Ownership(who)) => Some((id_of(*who).to_owned(), "Own".to_owned())),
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
                Some(Ok(ControlReply::Grants { position, .. })) => Some(model_position(position)),
                Some(other) => return Err(format!("node {number}'s read {slot} came back as {other:?}")),
            };
            if real_read != view.reads[slot].map(u64::from) {
                return Err(format!("node {number}'s read {slot} saw {:?} in the model and {real_read:?} of the machine, numbered as the model's", view.reads[slot]));
            }
        }
        let adopted = node.here.adopted();
        let position = adopted.as_ref().map_or(0, |one| model_position(one.position));
        if position != u64::from(view.position) {
            return Err(format!("node {number} is at {} in the model and has adopted {position} of the machine's, numbered as the model's", view.position));
        }
        // A node that has heard nothing decides nothing in the code, and asks again.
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
    owners_changed: usize,
    roles_given: usize,
    last_owner_kept: usize,
    platform_refused: usize,
    role_holder_refused: usize,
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
                match entry {
                    Entry::TakeOwner { by, from } if by.holds_the_grants_of().is_some_and(|person| held.is_owner(person)) && held.live_owners() == 1 && held.is_owner(from) => self.last_owner_kept += 1,
                    Entry::GiveOwner { by: Who::Platform, to } if !held.owners.contains(&to) => self.platform_refused += 1,
                    Entry::GiveOwner { by, .. } | Entry::TakeOwner { by, .. } | Entry::GiveRole { by, .. } | Entry::TakeRole { by, .. }
                        if held.roles.contains(&by) && !held.is_owner(by) =>
                    {
                        self.role_holder_refused += 1;
                    }
                    _ => {}
                }
            }
            (Step::Land, Some(next)) => {
                self.landed += 1;
                match next.log.last() {
                    Some(Entry::GiveOwner { .. } | Entry::TakeOwner { .. }) => self.owners_changed += 1,
                    Some(Entry::GiveRole { .. }) => self.roles_given += 1,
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
    let mut real = Real::new(m.size.nodes)?;
    let mut random = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut taken = vec![];
    let mut draw = |range: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random % range as u64) as usize
    };
    let plain = [Entry::GiveRole { by: Who::FirstOwner, to: Who::Member }, Entry::TakeRole { by: Who::FirstOwner, from: Who::Member }];
    for _ in 0..LONGEST_WALK {
        let mut steps = vec![];
        m.actions(&s, &mut steps);
        steps.retain(|step| matches!(step, Step::Land | Step::LoseTheTail | Step::Read(_) | Step::Hear(..)));
        // The door: every move a caller of this size could try that `main` has a request for, not only those the model lets
        // through, so a refusal is asked for too.
        if s.tail.is_none() && s.log.len() < m.size.entries as usize {
            let tried = if m.size.plain_changes { plain.to_vec() } else { entries(&m.size, &s) };
            let held = fold(&s.log);
            steps.extend(tried.into_iter().filter(|entry| request(*entry, 0).is_some() && !gives_what_is_held(&held, *entry)).map(Step::Do));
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
        return Err(format!("walks.txt names {rule}, which is no rule of the grants model"));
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
    let Reached { steps, landed, refused, owners_changed, roles_given, last_owner_kept, platform_refused, role_holder_refused, lost, older_heard, decided_under } = reached;
    let said = format!(
        "{steps} steps, {landed} rows landed, {refused} refusals, {owners_changed} changes of owners, {roles_given} roles given, {last_owner_kept} last owners kept, \
         {platform_refused} platform records refused, {role_holder_refused} refusals of a role called owner, {lost} tails lost, {older_heard} older answers heard, \
         {decided_under} answers decided under"
    );
    // Walks that never got there would agree with anything. The seeds are fixed, so the walks reach the same on each run, and
    // each floor is about half of what they reached when this was written.
    let floors = [
        (refused, 4_000),
        (owners_changed, 2_000),
        (roles_given, 3_000),
        (last_owner_kept, 40),
        (platform_refused, 90),
        (role_holder_refused, 150),
        (lost, 150),
        (older_heard, 130),
        (decided_under, 5_000),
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
