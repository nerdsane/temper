//! `board-tie walk`: seeded walks of the board model's control steps, each asked of the production control actor too, on the one machine
//! a host makes (`ServedMachine`), over rows in memory. The model and the machine must agree at each step on whether it wrote a row, what
//! the pointer names and how each admission stands. `README.md` says what this reaches and what it doesn't.
#[path = "../../kernel/stateright/board-held/src/model.rs"]
mod model;
#[path = "../../kernel/stateright/board-held/src/props.rs"]
mod props;

use model::{Board, Entry, State, Step};
use small::Small;
use stateright::Model;
use std::collections::BTreeMap;
use std::process::ExitCode;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{AppChange, Decision, Policy, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::values::OpaqueId;
use temper_ir::verdict_record::THIS_RELEASE;
use temper_kernel::commit::Serving;
use temper_kernel::control::{AdmissionOutcome, CONTROL_ACTOR, ControlReply, ControlRequest};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::served::{HeldBundle, NodeBundles, ServedMachine};
use temper_kernel::{ActorMachine, MachineError, NodeRow, OnNode, Row, Txn};
use temper_policy::CedarAuthorizers;

/// Long enough to go through both proposals with a restart among them, and short enough that there are many.
const WALKS: u64 = 300;
const LONGEST_WALK: usize = 60;
const SIZES: [&str; 3] = ["default", "two-from-one-base", "restart"];
const TENANT: u128 = 7;
const APP: u128 = 1;

/// The transaction, at the seam: the rows a holder has, at the epoch it holds. It's what the runtime gives a handler, in memory.
#[derive(Clone, Default)]
struct Rows {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    epoch: u64,
    running: Option<RunningScope>,
}

/// No node stands under these rows: the row, the drain and the barrier are `temper_host::pointers`, which this doesn't walk.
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

/// A bundle's hash, by the model's number for it: a control actor takes nothing else as a bundle.
fn bundle(number: u8) -> String {
    format!("{:064x}", u64::from(number) + 1)
}

/// Who may propose and deploy is the policy's, of the version the pointer names (S-POLICY-09, decision 191 (l)): each
/// version here lets a person do both, as the app before owners went let its one person through. The kernel still takes
/// a proposal and a deploy only from a person or an agent for one (S-EVOLVE-01).
fn a_person_proposes_and_deploys() -> Vec<Statement> {
    [AppChange::Propose, AppChange::Deploy]
        .into_iter()
        .map(|change| Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::ChangesOfApp(change),
            condition: None,
        })
        .collect()
}

/// An app with nothing in it but that policy: only its control actor runs here.
fn held() -> HeldBundle {
    let app = App {
        records: vec![],
        actions: vec![],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy { groups: vec![], roles: vec![], statements: a_person_proposes_and_deploys() },
        limits: vec![],
    };
    let serving = Serving { bundle: bundle(0), control_position: 0 };
    HeldBundle::of(app.clone(), serving).also_holds(&bundle(1), app.clone()).also_holds(&bundle(2), app)
}

fn a_person() -> Principal {
    let id = OpaqueId::new("person-1".to_owned());
    Principal::verified(CallerKind::Person, id.clone(), Some(id))
}

/// What admission's tools write, read here as the store holds it.
fn verdict(of: &str, admits: bool) -> String {
    let versions = THIS_RELEASE;
    let refused = if admits { "" } else { "refused-at rules a rule is false\n" };
    format!(
        "temper-verdict\nbundle {of}\nkernel {}\nverifier {}\nproof-checker {}\nreviewer {}\nbudget {}\n{refused}\
         tool z3 4.13.0 0000000000000000000000000000000000000000000000000000000000000000\ntrusted-base rustc\nnot-yet-proven the-step\nend\n",
        versions.kernel, versions.verifier, versions.proof_checker, versions.reviewer, versions.calibration
    )
}

/// The production control actor on one holder, and what the model's commit steps have done with its rows.
struct Real {
    machine: ServedMachine,
    /// What the node holds, which a control request reads through.
    given: NodeBundles,
    /// What has landed, which a handler runs on.
    rows: Rows,
    /// A handler's write, not landed.
    tail: Option<Rows>,
    /// What dead holders left on the wire, oldest first, as board-held keeps a late write for each older life.
    late: Vec<Rows>,
    /// The position each proposal's move got, by the model's number.
    proposals: BTreeMap<u8, u64>,
}

impl Real {
    fn new() -> Result<Self, MachineError> {
        let name = format!("t{TENANT:032x}-a{APP:032x}-{CONTROL_ACTOR}");
        let running = mint_running(&name).map_err(|why| MachineError(format!("{why:?}")))?;
        let RunningScope::Actor(actor) = &running else {
            return Err(MachineError(String::from("a control actor's name is no actor's")));
        };
        let mut given = NodeBundles::default();
        given.hold(&actor.app(), held());
        let rows = Rows { rows: BTreeMap::new(), epoch: 1, running: Some(running) };
        let machine = Self::started(&rows, &given)?;
        Ok(Self { machine, given, rows, tail: None, late: Vec::new(), proposals: BTreeMap::new() })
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

    /// What the control actor says to this, as a handler has it answered.
    fn answer(&mut self, request: &ControlRequest, on: &mut Rows) -> Result<ControlReply, MachineError> {
        let asked = request.to_bytes()?;
        let answered = self.machine.handle_on_node(&asked, &self.given, &CedarAuthorizers, on);
        ControlReply::from_bytes(&answered.ok_or_else(|| MachineError(String::from("the control actor did not take this")))??)
    }

    /// Asks the actor as a handler would. `Ok` says whether it wrote, and keeps what it wrote as a tail.
    fn ask(&mut self, request: &ControlRequest) -> Result<(ControlReply, bool), MachineError> {
        let mut after = self.rows.clone();
        let reply = self.answer(request, &mut after)?;
        let wrote = after.rows.keys().filter(|key| !self.rows.rows.contains_key(*key)).count() > 0;
        if wrote {
            self.tail = Some(after);
        }
        Ok((reply, wrote))
    }

    /// A read that leaves nothing behind.
    fn read(&mut self, request: &ControlRequest) -> Result<ControlReply, MachineError> {
        let mut seen = self.rows.clone();
        self.answer(request, &mut seen)
    }
}

/// What the model says this step did to the control actor's log, and what the machine says it did: both must have written or both not.
fn step_both(m: &Board, s: &State, step: Step, real: &mut Real) -> Result<Option<State>, String> {
    let next = m.next_state(s, step);
    let serves = s.control.snapshot && s.control.tail.is_none();
    let sides = |wrote_real: bool, next: &Option<State>| -> Result<(), String> {
        let wrote_model = next.as_ref().is_some_and(|t| t.control.tail.is_some());
        if wrote_model == wrote_real {
            return Ok(());
        }
        Err(format!("{step:?}: the model {} a row and the machine {}", if wrote_model { "wrote" } else { "wrote no" }, if wrote_real { "wrote one" } else { "wrote none" }))
    };
    let failed = |why: MachineError| format!("{step:?}: the machine could not run: {why:?}");
    match step {
        Step::Propose(proposal) if serves => {
            let parent = m.size.proposals[proposal as usize];
            let request = ControlRequest::Propose {
                bundle: bundle(proposal + 1),
                parent: bundle(parent),
                principal: a_person(),
                key: format!("propose-{proposal}"),
                source: None,
            };
            let (reply, wrote) = real.ask(&request).map_err(failed)?;
            sides(wrote, &next)?;
            if let ControlReply::Proposed { position } = reply {
                real.proposals.insert(proposal, position);
            }
        }
        Step::EndAdmission(proposal, admits) if serves => {
            if let Some(&position) = real.proposals.get(&proposal) {
                let text = verdict(&bundle(proposal + 1), admits);
                let (_, wrote) = real.ask(&ControlRequest::EndAdmission { proposal: position, verdict: text }).map_err(failed)?;
                sides(wrote, &next)?;
            }
        }
        Step::Deploy(proposal) if serves => {
            if let Some(&position) = real.proposals.get(&proposal) {
                let request = ControlRequest::Deploy { proposal: position, principal: a_person(), key: format!("deploy-{proposal}") };
                let (_, wrote) = real.ask(&request).map_err(failed)?;
                sides(wrote, &next)?;
            }
        }
        Step::ControlLands if next.is_some() => {
            if let Some(tail) = real.tail.take() {
                real.rows = tail;
            }
        }
        Step::ControlLateLands if next.is_some() => {
            let landed = next.as_ref().is_some_and(|t| t.control.log.len() > s.control.log.len());
            let late = (!real.late.is_empty()).then(|| real.late.remove(0));
            if let (Some(late), true) = (late, landed) {
                let epoch = real.rows.epoch;
                real.rows = late;
                real.rows.epoch = epoch;
            }
        }
        Step::Restart if next.is_some() => {
            if let Some(tail) = real.tail.take() {
                real.late.push(tail);
            }
            real.rows.epoch += 1;
            real.machine = Real::started(&real.rows, &real.given).map_err(failed)?;
        }
        _ => {}
    }
    Ok(next)
}

/// With the step taken, the two read the same: what the pointer names, and how each admission stands.
fn agree(s: &State, real: &mut Real) -> Result<(), String> {
    let failed = |why: MachineError| format!("the machine could not read: {why:?}");
    let (position, named) = Board::head(&s.control.log, None);
    match real.read(&ControlRequest::Pointer).map_err(failed)? {
        ControlReply::Pointer { bundle: head, position: at } => {
            if head != bundle(named) {
                return Err(format!("the model's pointer names {} and the machine's {head}", bundle(named)));
            }
            if position != 0 && u64::from(position) != at + 1 {
                return Err(format!("the model's pointer moved at {position} and the machine's at {at}, numbered from 0"));
            }
        }
        other => return Err(format!("a read of the pointer said {other:?}")),
    }
    for (number, &at) in &real.proposals.clone() {
        let Some(life) = s.control.log.iter().find_map(|entry| match entry {
            Entry::Propose { proposal, life, .. } if proposal == number => Some(*life),
            _ => None,
        }) else {
            continue;
        };
        let ended = s.control.log.iter().find_map(|entry| match entry {
            Entry::End { proposal, admitted, .. } if proposal == number => Some(*admitted),
            _ => None,
        });
        let stands = match real.read(&ControlRequest::AdmissionOf { proposal: at }).map_err(failed)? {
            ControlReply::Admission { outcome, .. } => outcome,
            other => return Err(format!("a read of an admission said {other:?}")),
        };
        let same = match (ended, &stands) {
            (Some(true), AdmissionOutcome::Admitted) | (Some(false), AdmissionOutcome::Refused { .. }) => true,
            (None, AdmissionOutcome::Running) => life == s.node.life,
            (None, AdmissionOutcome::Unknown) => life != s.node.life,
            _ => false,
        };
        if !same {
            return Err(format!("proposal {number}: the model's end is {ended:?}, begun in life {life} of {}, and the machine says {stands:?}", s.node.life));
        }
    }
    Ok(())
}

/// What a walk reached, so that walks that never got there can't pass for ones that agreed.
#[derive(Default)]
struct Reached {
    steps: usize,
    landed: usize,
    deploys: usize,
    conflicts: usize,
    ended_unknown: usize,
}

fn walk(size: &str, seed: u64, without: Option<&'static str>, reached: &mut Reached) -> Result<(), String> {
    let m = Board::at(size, &[], without).ok_or("no such size")?;
    let mut s = m.init_states().remove(0);
    let mut real = Real::new().map_err(|why| format!("{why:?}"))?;
    let mut random = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut taken = vec![];
    let mut draw = |range: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random % range as u64) as usize
    };
    for _ in 0..LONGEST_WALK {
        let mut steps = vec![];
        m.actions(&s, &mut steps);
        steps.retain(|step| {
            matches!(
                step,
                Step::Propose(_) | Step::EndAdmission(..) | Step::Deploy(_) | Step::ControlLands | Step::ControlLateLands | Step::ClaimControl | Step::ControlSnapshot | Step::Restart
            )
        });
        // Mostly what can go on, so a walk gets somewhere, and sometimes anything, so a refusal is asked for too.
        let can_go: Vec<Step> = steps.iter().copied().filter(|step| m.next_state(&s, *step).is_some_and(|t| t != s)).collect();
        let among = if can_go.is_empty() || draw(4) == 0 { &steps } else { &can_go };
        let step = among[draw(among.len())];
        taken.push(step);
        let next = step_both(&m, &s, step, &mut real).map_err(|why| format!("{size} seed {seed}: {why}\n  after {taken:?}"))?;
        if let Some(next) = next {
            reached.landed += usize::from(next.control.log.len() > s.control.log.len());
            reached.deploys += usize::from(next.control.log.len() > s.control.log.len() && matches!(next.control.log.last(), Some(Entry::Deploy { .. })));
            reached.conflicts += usize::from(next.told_conflict && !s.told_conflict);
            reached.ended_unknown += usize::from(next.ended_unknown && !s.ended_unknown);
            s = next;
        }
        reached.steps += 1;
        agree(&s, &mut real).map_err(|why| format!("{size} seed {seed}: {why}\n  after {taken:?}"))?;
    }
    Ok(())
}

/// Every walk at every size, on the model with this rule out or none.
fn walks(without: Option<&'static str>) -> Result<Reached, String> {
    let mut reached = Reached::default();
    for size in SIZES {
        for seed in 1..=WALKS {
            walk(size, seed, without, &mut reached)?;
        }
    }
    Ok(reached)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("walk") {
        eprintln!("usage: board-tie walk [rule ...]");
        return ExitCode::from(2);
    }
    let reached = match walks(None) {
        Ok(reached) => reached,
        Err(why) => {
            println!("board-tie: {why}");
            return ExitCode::from(1);
        }
    };
    let Reached { steps, landed, deploys, conflicts, ended_unknown } = reached;
    // Walks that never got there would agree with anything.
    if deploys < 100 || conflicts < 10 || ended_unknown < 10 {
        println!("board-tie: {deploys} deploys, {conflicts} conflicts and {ended_unknown} ends of a holder gone in {steps} steps say too little");
        return ExitCode::from(1);
    }
    println!(
        "board-tie: {WALKS} walks at each of {SIZES:?}, {steps} steps, {landed} rows landed, {deploys} deploys, {conflicts} conflicts, {ended_unknown} ends of a holder gone, the model and the machine at one on each"
    );
    // Each rule named is taken out of the model in turn, and the walks must find the two apart, so a rule named is one they
    // hold the code to.
    let mut failed = false;
    for named in &args[1..] {
        let Some(rule) = model::RULES.iter().find(|rule| rule.name == named.as_str()) else {
            println!("board-tie: {named} is no rule of the model");
            return ExitCode::from(1);
        };
        match walks(Some(rule.name)) {
            Ok(_) => {
                println!("board-tie: without {named}, the walks found the model and the machine at one: they don't hold the code to it");
                failed = true;
            }
            Err(why) => println!("board-tie: without {named}: {}", why.lines().next().unwrap_or_default()),
        }
    }
    if failed { ExitCode::from(1) } else { ExitCode::SUCCESS }
}
