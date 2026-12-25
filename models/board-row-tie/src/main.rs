//! `board-row-tie walk [rule ...]`: seeded walks of the board model against production code: its node's steps asked of
//! `Pointers::turn` in `temper_host::pointers`, its handlers' starts of the start hook, and its control steps of the control
//! actor, with the node's board between them as rows in memory. No node is in memory: a turn is a function of the board and
//! of what `NodeFacts` says, and what it says here is the model's own state. At each step the two must agree on what the row
//! names, what is drained, what each handler serves under, when a deploy is answered, and when the wait for an older life
//! ends: the model's clock is the code's, a tick a third of the code's window at the model's WINDOW and FLIGHT of 1.
//! `README.md` says what this reaches and what it doesn't.
#[path = "../../kernel/stateright/board-fence-held/src/model.rs"]
mod model;
#[path = "../../kernel/stateright/board-fence-held/src/props.rs"]
mod props;

use model::{Board, Entry, Position, State, Step};
use small::Small;
use stateright::Model;
use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;
use temper_host::pointers::{Asked, BoardApp, NodeFacts, NodeWork, OpenWork, Pointers, barrier_key, board_key, told_key};
use temper_ir::kinds::App;
use temper_ir::limits::older_life_uploads_land_within_ms;
use temper_ir::kinds::policy::{AppChange, Decision, Policy, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::values::OpaqueId;
use temper_ir::verdict_record::THIS_RELEASE;
use temper_kernel::commit::Serving;
use temper_kernel::control::{CONTROL_ACTOR, ControlReply, ControlRequest, position_on_board};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::served::{HeldBundle, NodeBundles, ServedMachine};
use temper_kernel::{ActorMachine, MachineError, NodeRow, OnNode, Row, Txn};
use temper_policy::CedarAuthorizers;

/// Long enough to deploy, drain and answer with a restart among them, and short enough that there are many.
const WALKS: u64 = 300;
const LONGEST_WALK: usize = 100;
/// Each size of the model's the walks take, with what each sets: two actors an older life names, and two restarts, so that a
/// clean end and a fence carried over one are walked too.
const SIZES: [(&str, &[(&str, u32)]); 5] =
    [("default", &[]), ("restart", &[]), ("two-asks", &[]), ("restart", &[("ACTORS", 2)]), ("two-restarts", &[])];
const TENANT: u128 = 7;
const APP: u128 = 1;
/// What the clock moves by before a turn with room for another ask, at a size with two asks out: past any wait of the code's
/// for an ask out to come back, which is how the simulator's driver has two out. No such size restarts, so no jump comes
/// while a fence is ahead.
const LONG_AFTER_MS: u64 = 3_600_000;
/// The code's clock at the walk's first life's first turn.
const FIRST_MS: u64 = 1_000;
/// How many turns one of the model's may take to take up the listings of the store it asked, each one turn on, with room
/// to spare. A turn still asking past them never ends its reads.
const READ_TURNS: usize = 8;

/// What a turn reads of the node, for it and for the turns that take up its reads of the store, which come at the same
/// instant, before the turn's work is done. Once the turn has moved a row of the board, only a look at the execution asked
/// after that row is on the board says what is open (`open_work_is_read_after_the_row_moves`), so a look those turns ask
/// is not answered yet, and the drain waits for a later turn. Otherwise they look at the execution as the turn did.
struct SameInstant<'a, F> {
    facts: &'a F,
    /// The turn moved a row of the board, which its work has yet to put there.
    moved: core::cell::Cell<bool>,
}

impl<'a, F: NodeFacts> SameInstant<'a, F> {
    fn new(facts: &'a F) -> Self {
        Self { facts, moved: false.into() }
    }
}

impl<F: NodeFacts> NodeFacts for SameInstant<'_, F> {
    fn now_ms(&self) -> u64 {
        self.facts.now_ms()
    }
    fn open_under(&self, prefix: &str, issued_after: u64) -> (u64, Option<BTreeMap<String, OpenWork>>) {
        if self.moved.get() {
            return (issued_after, None);
        }
        self.facts.open_under(prefix, issued_after)
    }
    fn held_under(&self, prefix: &str) -> Vec<String> {
        self.facts.held_under(prefix)
    }
    fn stored_under(&self, prefix: &str) -> Option<Vec<String>> {
        self.facts.stored_under(prefix)
    }
}

/// A run's own told rows, by kind.
type Told = Vec<(NodeRow, Vec<u8>)>;

/// The transaction, at the seam: the rows a holder has, at the epoch it holds. It's what the runtime gives a handler, in memory.
#[derive(Clone, Default)]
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

/// A run as a host gives it: its transaction, and the node's board beside it, keyed by `board_key` as the host keys it. What
/// the run tells its node is kept for the walk to put on the board, since only a turn of the node reads it.
struct OnBoard<'a> {
    rows: &'a mut Rows,
    board: &'a BTreeMap<Vec<u8>, Vec<u8>>,
    running: &'a RunningScope,
    told: Told,
}

impl OnNode for OnBoard<'_> {
    fn running(&self) -> Option<&RunningScope> {
        Some(self.running)
    }
    fn on_node(&self, row: NodeRow) -> Option<Vec<u8>> {
        self.board.get(&board_key(self.running, row)?).cloned()
    }
    fn tell_node(&mut self, row: NodeRow, value: &[u8]) {
        self.told.push((row, value.to_vec()));
    }
}

impl Txn for OnBoard<'_> {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        self.rows.now()
    }
    fn epoch(&self) -> u64 {
        self.rows.epoch()
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        self.rows.get(key)
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.rows.put(key, value)
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.rows.delete(key)
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        self.rows.list(prefix, start, most)
    }
    fn send(&mut self, to: &str, id: u64, body: Vec<u8>) -> Result<(), MachineError> {
        self.rows.send(to, id, body)
    }
    fn set_timer(&mut self, name: &str, deadline_ms: u64, payload: &[u8], retries: u32) -> Result<(), MachineError> {
        self.rows.set_timer(name, deadline_ms, payload, retries)
    }
    fn cancel_timer(&mut self, name: &str) -> Result<(), MachineError> {
        self.rows.cancel_timer(name)
    }
}

/// A bundle's hash, by the model's number for it: a control actor takes nothing else as a bundle.
fn bundle(number: u8) -> String {
    format!("{:064x}", u64::from(number) + 1)
}

/// The model's number for a bundle's hash.
fn bundle_number(hash: &str) -> Result<u8, String> {
    let number = u64::from_str_radix(hash, 16).ok().and_then(|number| number.checked_sub(1));
    number.and_then(|number| u8::try_from(number).ok()).ok_or_else(|| format!("{hash} is no bundle of the walk's"))
}

/// The model's numbering of a control log's positions: 0 is before anything in the model, and the machine's first row is at
/// 0, where no deploy can be.
fn model_position(at: u64) -> Result<Position, String> {
    let at = if at == 0 { 0 } else { at + 1 };
    Position::try_from(at).map_err(|_| format!("position {at} is past the model's"))
}

/// What a row of the board that names the pointer says, in the model's numbers.
fn row_of(value: &[u8]) -> Result<(Position, u8), String> {
    match ControlReply::from_bytes(value).map_err(|why| format!("a pointer row reads as {why:?}"))? {
        ControlReply::Pointer { bundle, position } => Ok((model_position(position)?, bundle_number(&bundle)?)),
        other => Err(format!("a pointer row says {other:?}")),
    }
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

/// An app with nothing in it but that policy: only its control actor's requests and its actors' start hooks run here.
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

/// What a turn reads of the node and its bucket: here, the model's own state, named as the runtime names it.
struct Facts<'a> {
    s: &'a State,
    control: &'a str,
    actors: &'a [String],
    now_ms: u64,
}

impl Facts<'_> {
    fn actor(&self, name: &str) -> Option<usize> {
        self.actors.iter().position(|one| one == name)
    }
}

impl NodeFacts for Facts<'_> {
    fn now_ms(&self) -> u64 {
        self.now_ms
    }
    /// Each handler running or held, a read until it replies, by its id, on each actor held: the model's execution
    /// answers every look at once.
    fn open_under(&self, prefix: &str, issued_after: u64) -> (u64, Option<BTreeMap<String, OpenWork>>) {
        let open = |at: usize| {
            let messages = self.s.open.iter().filter(|one| usize::from(one.actor) == at).map(|one| u64::from(one.id)).collect();
            OpenWork { messages, no_caller: false }
        };
        let held = self.held_under(prefix).into_iter().filter_map(|name| Some((self.actor(&name)?, name)));
        (issued_after + 1, Some(held.map(|(at, name)| (name, open(at))).collect()))
    }
    /// What this life has claimed.
    fn held_under(&self, prefix: &str) -> Vec<String> {
        let control = self.s.control.claimed.then(|| self.control.to_owned());
        let actors = self.actors.iter().enumerate().filter(|(at, _)| self.s.actors[*at].claimed).map(|(_, name)| name.clone());
        control.into_iter().chain(actors).filter(|name| name.starts_with(prefix)).collect()
    }
    /// What some life has stored a snapshot of: the actors the bucket holds files of (`facts::newest_under`). One claimed
    /// and never stored has none, and ran no handler (`STARTS_ON_ITS_FIRST_SNAPSHOT`).
    fn stored_under(&self, prefix: &str) -> Option<Vec<String>> {
        let control = self.s.control.stored_by.is_some().then(|| self.control.to_owned());
        let actors = self.actors.iter().enumerate().filter(|(at, _)| self.s.actors[*at].stored_by.is_some());
        Some(control.into_iter().chain(actors.map(|(_, name)| name.clone())).filter(|name| name.starts_with(prefix)).collect())
    }
}

/// What the code's turn keeps of the drain and the older life, read off its `Debug`, since nothing it writes shows them before
/// the barrier row moves.
struct Kept {
    unread: bool,
    drained: BTreeSet<u64>,
    /// When this life's wait for an older life ends, on the code's clock (`older_life_ends_ms`).
    ends_ms: Option<u64>,
}

fn kept(pointers: &Pointers) -> Result<Kept, String> {
    let text = format!("{pointers:?}");
    let ends = text.split("older_life_ends_ms: ").nth(1).ok_or_else(|| format!("the code's turn keeps no older_life_ends_ms: {text}"))?;
    let ends_ms = match ends.strip_prefix("Some(") {
        Some(rest) => Some(rest.split(')').next().and_then(|at| at.parse::<u64>().ok()).ok_or_else(|| format!("older_life_ends_ms reads as {ends}"))?),
        None => None,
    };
    if text.contains("apps: {}") {
        return Ok(Kept { unread: false, drained: BTreeSet::new(), ends_ms });
    }
    let flag = |name: &str| -> Result<bool, String> {
        let at = text.find(&format!("{name}: ")).ok_or_else(|| format!("the code's turn keeps no {name}: {text}"))?;
        Ok(text[at + name.len() + 2..].starts_with("true"))
    };
    let mut drained = BTreeSet::new();
    for (at, open) in text.match_indices("messages: {") {
        let rest = &text[at + open.len()..];
        let end = rest.find('}').ok_or_else(|| format!("the code's drain reads as {text}"))?;
        for id in rest[..end].split(", ").filter(|id| !id.is_empty()) {
            drained.insert(id.parse::<u64>().map_err(|_| format!("the code's drain reads as {text}"))?);
        }
    }
    Ok(Kept { unread: flag("drain_unread")?, drained, ends_ms })
}

/// The production code on one node: the control actor on its holder and what the model's commit steps have done with its
/// rows, the node's board, one life's `Pointers`, and each actor's start hook.
struct Real {
    machine: ServedMachine,
    /// What the node holds, which a control request reads through.
    given: NodeBundles,
    control: RunningScope,
    control_name: String,
    /// Each actor of the model's, by its runtime name and the machine whose start hook runs.
    actors: Vec<(RunningScope, ServedMachine)>,
    names: Vec<String>,
    app: BoardApp,
    /// What has landed, which a handler runs on.
    rows: Rows,
    /// A handler's write, not landed.
    tail: Option<Rows>,
    /// What dead holders left on the wire, oldest first, as board-held keeps a late write for each older life.
    late: Vec<Rows>,
    /// The position each proposal's move got, by the model's number.
    proposals: BTreeMap<u8, u64>,
    /// What this life of the node keeps, which handlers and turns read and write.
    board: BTreeMap<Vec<u8>, Vec<u8>>,
    pointers: Pointers,
    now_ms: u64,
    /// The code's clock is `offset_ms` plus the model's ticks, `tick_ms` each.
    offset_ms: u64,
    tick_ms: u64,
    /// An ask the node's last turn gave, which the model's node hasn't sent yet.
    unsent: Option<Asked>,
    /// Each ask sent and the reply the control actor gave it, in the order the model's node asked.
    out: Vec<(Asked, Vec<u8>)>,
    /// The row's move, which the model's node has adopted and not yet moved.
    held: Option<(Vec<u8>, Vec<u8>)>,
}

impl Real {
    fn new(actors: u8, tick_ms: u64) -> Result<Self, String> {
        let prefix = format!("t{TENANT:032x}-a{APP:032x}-");
        let mint = |name: &str| mint_running(name).map_err(|why| format!("{name}: {why:?}"));
        let control_name = format!("{prefix}{CONTROL_ACTOR}");
        let control = mint(&control_name)?;
        let RunningScope::Actor(handle) = &control else {
            return Err(String::from("a control actor's name is no actor's"));
        };
        let app = BoardApp::of(&handle.app());
        let mut given = NodeBundles::default();
        given.hold(&handle.app(), held());
        let (mut hooks, mut names) = (vec![], vec![]);
        for at in 0..actors {
            let name = format!("{prefix}member-{at}");
            let running = mint(&name)?;
            let mut machine = ServedMachine::default();
            if let RunningScope::Actor(actor) = &running {
                machine.serves(&given, actor);
            }
            hooks.push((running, machine));
            names.push(name);
        }
        let rows = Rows { rows: BTreeMap::new(), epoch: 1 };
        let machine = Self::started(&control, &rows, &given)?;
        Ok(Self {
            machine,
            given,
            control,
            control_name,
            actors: hooks,
            names,
            app,
            rows,
            tail: None,
            late: Vec::new(),
            proposals: BTreeMap::new(),
            board: BTreeMap::new(),
            pointers: Pointers::default(),
            now_ms: FIRST_MS,
            offset_ms: FIRST_MS,
            tick_ms,
            unsent: None,
            out: vec![],
            held: None,
        })
    }

    /// A holder's machine, as a host makes one and starts it: on what its restore holds.
    fn started(control: &RunningScope, rows: &Rows, given: &NodeBundles) -> Result<ServedMachine, String> {
        let mut machine = ServedMachine::default();
        if let RunningScope::Actor(actor) = control {
            machine.serves(given, actor);
        }
        machine.recovered(Some(control), &mut rows.clone()).map_err(|why| format!("the control actor would not start: {why:?}"))?;
        Ok(machine)
    }

    fn key(&self, row: NodeRow) -> Result<Vec<u8>, String> {
        board_key(&self.control, row).ok_or_else(|| String::from("the control actor has no board"))
    }

    /// What the control actor says to this, as a handler has it answered, and what it told its node.
    fn answer(&mut self, request: &ControlRequest, on: &mut Rows) -> Result<(ControlReply, Told), String> {
        let failed = |why: MachineError| format!("the control actor could not run: {why:?}");
        let asked = request.to_bytes().map_err(failed)?;
        let mut txn = OnBoard { rows: on, board: &self.board, running: &self.control, told: vec![] };
        let answered = self.machine.handle_on_node(&asked, &self.given, &CedarAuthorizers, &mut txn);
        let told = txn.told;
        let answered = answered.ok_or("the control actor did not take this")?.map_err(failed)?;
        Ok((ControlReply::from_bytes(&answered).map_err(failed)?, told))
    }

    /// Asks the actor as a handler would. It says whether it wrote, and keeps what it wrote as a tail.
    fn ask(&mut self, request: &ControlRequest) -> Result<(ControlReply, bool, Told), String> {
        let mut after = self.rows.clone();
        let (reply, told) = self.answer(request, &mut after)?;
        let wrote = after.rows.keys().any(|key| !self.rows.rows.contains_key(key));
        if wrote {
            self.tail = Some(after);
        }
        Ok((reply, wrote, told))
    }

    /// A read of the walk's own, which leaves nothing behind and tells the node nothing.
    fn read(&mut self, request: &ControlRequest) -> Result<ControlReply, String> {
        let mut seen = self.rows.clone();
        Ok(self.answer(request, &mut seen)?.0)
    }

    /// What a run told its node goes on the board, as a host puts it there, but for a position to adopt that the model's step
    /// tells nothing of: the model's node hears only what a deploy, an ask for an answer and a waiting start tell, and the code's
    /// control actor tells its node on every request it answers (finding F-4). The walk counts those it leaves off that are
    /// ahead of what the model's node knows.
    fn tell(&mut self, s: &State, t: &State, running: &RunningScope, told: Told, reached: &mut Reached) -> Result<(), String> {
        let tells = t.node.wants_row != s.node.wants_row;
        let known = t.node.wants.max(t.node.wants_row).max(t.node.adopted);
        let mut heard = false;
        for (row, value) in told {
            let key = told_key(running, row, &value).ok_or("a run with no board told its node")?;
            match row {
                NodeRow::Wants => {
                    let at = position_on_board(&value).map(model_position).transpose()?;
                    if !tells {
                        reached.told_ahead += usize::from(at > known);
                    } else if at == t.node.wants_row {
                        self.board.insert(key, value);
                        heard = true;
                    } else {
                        return Err(format!("the model's step tells its node {:?} and the code tells it {at:?}", t.node.wants_row));
                    }
                }
                NodeRow::Counts | NodeRow::Waiting | NodeRow::Pass => {
                    self.board.insert(key, value);
                }
                // The model's machines decide under no grants, so none waits for them.
                NodeRow::Pointer | NodeRow::Barrier | NodeRow::WaitsForGrants => {
                    return Err(format!("a run wrote its node's {row:?} row"));
                }
                // A hold or serve and its pass (S-EVOLVE-15, 702294064f): the board model has none, so a run that tells
                // one is a row the model never walks, and the tie stops on it rather than pass it by.
                NodeRow::Settle | NodeRow::Settled => {
                    return Err(format!("a run told its node a {row:?} row: row not modelled (the board model has no hold or serve)"));
                }
            }
        }
        if tells && !heard {
            return Err(format!("the model's step tells its node {:?} and the code tells it nothing", t.node.wants_row));
        }
        Ok(())
    }

    /// An actor's start hook, as a host runs it: whether it serves now, and what it told its node.
    fn start_hook(&mut self, actor: u8) -> Result<(bool, Told), String> {
        let (running, machine) = self.actors.get_mut(usize::from(actor)).ok_or("no such actor")?;
        let mut rows = Rows::default();
        let mut txn = OnBoard { rows: &mut rows, board: &self.board, running, told: vec![] };
        let serves = machine.can_serve(&mut txn);
        Ok((serves, txn.told))
    }

    fn running_of(&self, actor: u8) -> Result<RunningScope, String> {
        Ok(self.actors.get(usize::from(actor)).ok_or("no such actor")?.0.clone())
    }

    /// The code's clock at the model's tick.
    fn clock(&self, s: &State) -> u64 {
        self.offset_ms + u64::from(s.now) * self.tick_ms
    }

    /// A life of the node begins: whatever drives it takes its first turn as the node starts, on an empty board
    /// (`PointerTurns::begin`), and its wait for an older life is counted from there.
    fn begin_life(&mut self, s: &State) -> Result<(), String> {
        self.now_ms = self.clock(s);
        let facts = Facts { s, control: &self.control_name, actors: &self.names, now_ms: self.now_ms };
        let work = self.pointers.turn(&[], vec![], &facts).map_err(|why| format!("the node's first turn could not run: {why:?}"))?;
        if !work.is_empty() {
            return Err(format!("the node's first turn, on an empty board, does {work:?}"));
        }
        Ok(())
    }

    /// Whether the code's wait for an older life has ended, on its clock now.
    fn older_life_ended(&self) -> Result<bool, String> {
        Ok(kept(&self.pointers)?.ends_ms.is_some_and(|ends| self.now_ms >= ends))
    }

    /// What the row on the board names, in the model's numbers.
    fn row(&self) -> Result<Option<(Position, u8)>, String> {
        self.board.get(&self.key(NodeRow::Pointer)?).map(|value| row_of(value)).transpose()
    }
}

/// The model's node would ask for the pointer, with room for one more ask than are out and given.
fn would_ask(m: &Board, s: &State, given: bool) -> bool {
    let behind = s.node.wants > s.node.adopted || (s.node.wants.is_some() && s.node.adopted.is_none());
    behind && !given && s.node.asking.len() < usize::from(m.size.asks_out)
}

/// What a walk reached, so that walks that never got there can't pass for ones that agreed.
#[derive(Default)]
struct Reached {
    steps: usize,
    turns: usize,
    swaps: usize,
    /// Swaps with a handler open, whose answer waited for the drain.
    drains: usize,
    /// Handlers that began between a turn that moved the row and the row's move, under the old row.
    between: usize,
    passes: usize,
    answers: usize,
    waits: usize,
    /// Turns where both held a deploy's answer back for the older life's fence alone: adopted, drained, the fence ahead.
    fenced: usize,
    /// Barrier passes in a life after a restart or a clean end, once its fence had passed.
    later_passes: usize,
    /// Positions the code's control actor told its node, ahead of what the model's node knows (finding F-4).
    told_ahead: usize,
    /// Turns where the model's fence had passed and the code's wait, counted from its life's start, had not (finding F-3).
    waited_longer: usize,
}

/// One turn of the node's, and the model's steps it comes to, in the order the code takes them: the reply heard, what was on
/// the board, the ask, and the answer.
fn turn(m: &Board, s: &State, hear: Option<u8>, real: &mut Real, reached: &mut Reached, draw: &mut impl FnMut(usize) -> usize) -> Result<State, String> {
    let failed = |why: MachineError| format!("the node's turn could not run: {why:?}");
    reached.turns += 1;
    let out_after = s.node.asking.len() - usize::from(hear.is_some());
    if m.size.asks_out > 1 && real.unsent.is_none() && out_after < usize::from(m.size.asks_out) {
        if m.size.restarts > 0 {
            return Err(String::from("a size with two asks out and a restart: the clock's jump for an ask would cross a fence"));
        }
        real.offset_ms += LONG_AFTER_MS;
    }
    real.now_ms = real.clock(s);
    let replies = match hear {
        Some(at) => {
            let (asked, reply) = real.out.remove(usize::from(at));
            vec![(asked, Some(reply))]
        }
        None => vec![],
    };
    let pointer_key = real.key(NodeRow::Pointer)?;
    let barrier = barrier_key(&real.app);
    let had_row = real.board.contains_key(&pointer_key);
    let wants_kind = real.key(NodeRow::Wants)?;
    let took_wants = real.board.keys().any(|key| key.starts_with(&wants_kind));
    let board: Vec<Row> = real.board.iter().map(|(key, value)| (key.clone(), value.clone())).collect();
    let facts = Facts { s, control: &real.control_name, actors: &real.names, now_ms: real.now_ms };
    let instant = SameInstant::new(&facts);
    let mut work = real.pointers.turn(&board, replies, &instant).map_err(failed)?;
    instant.moved.set(work.iter().any(|one| matches!(one, NodeWork::Put { .. })));
    // The reads of the store the turn asked (445637bcc7) are made off the turn by whoever drives the node, and a later turn
    // takes them up. Here they come back at once, and the turns that take them up, on no new rows and no reply, are this
    // one's: the model's pass lists its app in one step.
    for _ in 0..READ_TURNS {
        let reads = real.pointers.store_reads();
        if reads.is_empty() {
            break;
        }
        for read in reads {
            real.pointers.store_read(read.made(&instant));
        }
        work.extend(real.pointers.turn(&[], vec![], &instant).map_err(failed)?);
    }
    if !real.pointers.store_reads().is_empty() {
        return Err(format!("the turn still asks reads of the store after {READ_TURNS} turns that took up the last"));
    }
    let (mut moved, mut passed, mut asked, mut removed) = (None, None, None, vec![]);
    for one in work {
        match one {
            NodeWork::Put { key, value } if key == pointer_key => moved = Some(value),
            NodeWork::Put { key, value } if key == barrier => passed = Some(value),
            NodeWork::Put { key, .. } => return Err(format!("the turn put {}", String::from_utf8_lossy(&key))),
            NodeWork::Remove { key } => removed.push(key),
            NodeWork::Ask { asked: one, actor, body } => {
                if actor != real.control_name || body != ControlRequest::Pointer.to_bytes().map_err(failed)? {
                    return Err(format!("the turn asks {actor} for something other than the pointer"));
                }
                if asked.replace(one).is_some() {
                    return Err(String::from("the turn asks for the pointer twice"));
                }
            }
        }
    }
    let swapped = moved.is_some() && had_row;
    let mut t = s.clone();
    // F-1's window: the turn has moved the row, and before whatever drives the node has put it on the board, a handler can
    // start. It reads the old row, so in the model it started before the reply was heard.
    if swapped && hear.is_some() {
        for _ in 0..draw(4) {
            let actor = u8::try_from(draw(usize::from(m.size.actors))).map_err(|_| "no such actor")?;
            let step = Step::Start { actor, is_move: draw(3) != 0 };
            let Some(next) = m.next_state(&t, step).filter(|next| next.open.len() > t.open.len()) else {
                continue;
            };
            let (serves, told) = real.start_hook(actor)?;
            if !serves || real.row()? != t.node.row || !told.is_empty() {
                return Err(format!("{step:?} under the row the turn has not moved yet: the code's hook serves {serves} under {:?}, and the model's under {:?}", real.row()?, t.node.row));
            }
            reached.between += 1;
            t = next;
        }
    }
    let before = t.clone();
    if let Some(at) = hear {
        t = m.next_state(&t, Step::HearPointer(at)).ok_or("the model's node hears no reply the code was handed")?;
    }
    // What the row names. The model's node moves it with the reply, or, without `open_work_is_read_after_the_row_moves`, holds
    // it as moving until its own step.
    match (&moved, t.node.adopted != before.node.adopted) {
        (None, false) => {}
        (Some(value), true) => {
            let row = row_of(value)?;
            let named = t.node.row.filter(|_| t.node.row != before.node.row).or(t.node.moving);
            if named != Some(row) {
                return Err(format!("the code moves the row to {row:?} and the model's node to {named:?}"));
            }
            reached.swaps += usize::from(swapped);
            reached.drains += usize::from(swapped && !t.node.older.is_empty());
        }
        (Some(value), false) => return Err(format!("the code moves the row to {:?} and the model's node keeps {:?}", row_of(value)?, t.node.row)),
        (None, true) => return Err(format!("the model's node adopts {:?} and the code's keeps its row", t.node.adopted)),
    }
    // What was on the board: a position to adopt, and an ask for an answer.
    if took_wants {
        t = m.next_state(&t, Step::TakeSignals).ok_or("the code took a position to adopt that the model's node can't")?;
    } else if t.node.wants_row.is_some() {
        return Err(format!("the model's node has {:?} to take and the board had nothing", t.node.wants_row));
    }
    // The older life: the model's node settles once its clock has passed the fence, as the code's turn reads its own clock
    // against `older_life_ends_ms`. The code counts from its life's start, never sooner than the model's fence: its wait may
    // end later (F-3), never before.
    if let Some(next) = m.next_state(&t, Step::OlderLifeSettles) {
        t = next;
    }
    let code_ended = real.older_life_ended()?;
    if code_ended && !t.node.older_life_settled {
        return Err(format!(
            "the code's wait for the older life has ended at {} ms and the model's fence is at tick {}, its clock at {}",
            real.now_ms, t.node.fence_until, t.now
        ));
    }
    // The ask: the code gives one exactly when the model's node would ask, and the model's node sends it on its own step.
    let would = would_ask(m, &t, real.unsent.is_some());
    if asked.is_some() != would {
        return Err(format!("the code {} for the pointer and the model's node {}", if asked.is_some() { "asks" } else { "doesn't ask" }, if would { "would" } else { "wouldn't" }));
    }
    if asked.is_some() {
        real.unsent = asked;
    }
    // The answer.
    let code = kept(&real.pointers)?;
    let gives = m.next_state(&t, Step::GiveTheAnswer);
    let model_passes = gives.as_ref().is_some_and(|next| next.node.passed != t.node.passed);
    let fence_holds = !t.node.older_life_settled && t.now < t.node.fence_until && t.node.older.is_empty() && t.node.moving.is_none();
    if passed.is_none() && !model_passes && fence_holds && t.node.adopted.is_some_and(|adopted| t.node.passed.is_none_or(|at| at < adopted)) {
        reached.fenced += 1;
    }
    match (&passed, gives) {
        (Some(value), Some(gives)) if model_passes => {
            let at = position_on_board(value).map(model_position).transpose()?;
            if gives.node.passed != at {
                return Err(format!("the code's barrier passes {at:?} and the model's {:?}", gives.node.passed));
            }
            reached.passes += 1;
            reached.later_passes += usize::from(t.node.life > 0);
            t = gives;
        }
        (Some(value), _) => {
            return Err(format!(
                "the code's barrier passes {:?} and the model's node gives no answer, its drain {:?} of open {:?} and its older life settled {}",
                position_on_board(value),
                t.node.older,
                t.open.iter().map(|one| one.id).collect::<Vec<_>>(),
                t.node.older_life_settled
            ));
        }
        // A turn that moved the row reads what is open on the next.
        (None, Some(_)) if model_passes && swapped => {}
        (None, Some(_)) if model_passes && t.node.older_life_settled && !code_ended => reached.waited_longer += 1,
        (None, Some(_)) if model_passes => {
            return Err(format!(
                "the model's node gives the answer for {:?} and the code's barrier doesn't pass, the model's drain {:?} and its older life settled {}",
                t.node.adopted, t.node.older, t.node.older_life_settled
            ));
        }
        (None, Some(gives)) => t = gives,
        (None, None) => {}
    }
    // Whatever drives the node does the turn's work, the row's move held while the model's node holds it.
    for key in removed {
        real.board.remove(&key);
    }
    if let Some(value) = passed {
        real.board.insert(barrier, value);
    }
    if let Some(value) = moved {
        if t.node.moving.is_some() {
            real.held = Some((pointer_key, value));
        } else {
            real.board.insert(pointer_key, value);
        }
    }
    // What is drained: what was open once the row had moved, and has not ended.
    if !code.unread {
        let open: BTreeSet<u64> = t.open.iter().map(|one| u64::from(one.id)).collect();
        let model: BTreeSet<u64> = t.node.older.iter().map(|id| u64::from(*id)).filter(|id| open.contains(id)).collect();
        let drained: BTreeSet<u64> = code.drained.intersection(&open).copied().collect();
        if model != drained {
            return Err(format!("the code drains {drained:?} and the model's node {model:?}"));
        }
    }
    // The turn after one that moved the row comes at once, with no handler between.
    if swapped && real.held.is_none() {
        return turn(m, &t, None, real, reached, draw);
    }
    Ok(t)
}

/// What the model says this step did, and what the code says: both must have written or both not, and told their node alike.
fn step_both(m: &Board, s: &State, step: Step, real: &mut Real, reached: &mut Reached, draw: &mut impl FnMut(usize) -> usize) -> Result<State, String> {
    let next = m.next_state(s, step);
    let serves = s.control.snapshot && s.control.tail.is_none();
    let sides = |wrote_real: bool| -> Result<(), String> {
        let wrote_model = next.as_ref().is_some_and(|t| t.control.tail.is_some());
        if wrote_model == wrote_real {
            return Ok(());
        }
        Err(format!("the model {} a row and the control actor {}", if wrote_model { "wrote" } else { "wrote no" }, if wrote_real { "wrote one" } else { "wrote none" }))
    };
    let control = real.control.clone();
    let turns = real.unsent.is_none() && real.held.is_none();
    let after = next.clone().unwrap_or_else(|| s.clone());
    match step {
        Step::Propose(proposal) if serves => {
            let parent = m.size.proposals[usize::from(proposal)];
            let request = ControlRequest::Propose {
                bundle: bundle(proposal + 1),
                parent: bundle(parent),
                principal: a_person(),
                key: format!("propose-{proposal}"),
                source: None,
            };
            let (reply, wrote, told) = real.ask(&request)?;
            sides(wrote)?;
            real.tell(s, &after, &control, told, reached)?;
            if let ControlReply::Proposed { position } = reply {
                real.proposals.insert(proposal, position);
            }
            Ok(after)
        }
        Step::EndAdmission(proposal, admits) if serves => {
            if let Some(&position) = real.proposals.get(&proposal) {
                let text = verdict(&bundle(proposal + 1), admits);
                let (_, wrote, told) = real.ask(&ControlRequest::EndAdmission { proposal: position, verdict: text })?;
                sides(wrote)?;
                real.tell(s, &after, &control, told, reached)?;
            }
            Ok(after)
        }
        Step::Deploy(proposal) if serves => {
            if let Some(&position) = real.proposals.get(&proposal) {
                let request = ControlRequest::Deploy { proposal: position, principal: a_person(), key: format!("deploy-{proposal}") };
                let (_, wrote, told) = real.ask(&request)?;
                sides(wrote)?;
                real.tell(s, &after, &control, told, reached)?;
            }
            Ok(after)
        }
        Step::ControlLands if next.is_some() => {
            if let Some(tail) = real.tail.take() {
                real.rows = tail;
            }
            Ok(after)
        }
        Step::ControlLateLands if next.is_some() => {
            let landed = after.control.log.len() > s.control.log.len();
            let late = (!real.late.is_empty()).then(|| real.late.remove(0));
            if let (Some(late), true) = (late, landed) {
                let epoch = real.rows.epoch;
                real.rows = late;
                real.rows.epoch = epoch;
            }
            Ok(after)
        }
        // The process dies, or ends clean with nothing of its own on the wire: its control actor's holder and its node's life
        // go with it, the next life's board is empty, and that life's wait for an older one begins at its first turn.
        Step::Restart | Step::CleanStop if next.is_some() => {
            if let Some(tail) = real.tail.take() {
                if step == Step::CleanStop {
                    return Err(String::from("the model's process ends clean and the code's control actor has a write on the wire"));
                }
                real.late.push(tail);
            }
            real.rows.epoch += 1;
            real.machine = Real::started(&real.control, &real.rows, &real.given)?;
            real.pointers = Pointers::default();
            real.board.clear();
            real.unsent = None;
            real.out.clear();
            real.held = None;
            real.begin_life(&after)?;
            Ok(after)
        }
        // A tick: what an older life left on the wire past its window can no longer land, oldest first.
        Step::Tick if next.is_some() => {
            let dropped = s.control.late.len() - after.control.late.len();
            if dropped > real.late.len() || real.late.len() != s.control.late.len() {
                return Err(format!("the model has {} control writes on the wire and the walk {}", s.control.late.len(), real.late.len()));
            }
            real.late.drain(..dropped);
            Ok(after)
        }
        // A handler's start: the model's reads the row, and the code's hook serves only on a row, which is what it serves under.
        Step::Start { actor, .. } if s.actors[usize::from(actor)].snapshot => {
            if after.open.len() > s.open.len() {
                let (serves, told) = real.start_hook(actor)?;
                let row = real.row()?;
                if !serves {
                    return Err(format!("the model's handler starts under {:?} and the code's start hook waits, its row {row:?}", s.node.row));
                }
                if row != s.node.row || !told.is_empty() {
                    return Err(format!("the model's handler starts under {:?} and the code's under {row:?}", s.node.row));
                }
            } else if s.node.row.is_none() {
                let (serves, told) = real.start_hook(actor)?;
                if serves {
                    return Err(String::from("the code's start hook serves with no row, and the model's start waits"));
                }
                let running = real.running_of(actor)?;
                real.tell(s, &after, &running, told, reached)?;
                reached.waits += 1;
            }
            Ok(after)
        }
        Step::HearPointer(at) if turns && next.is_some() => turn(m, s, Some(at), real, reached, draw),
        Step::TakeSignals | Step::GiveTheAnswer | Step::OlderLifeSettles if turns && (m.size.asks_out > 1 || s.node.asking.is_empty()) => {
            turn(m, s, None, real, reached, draw)
        }
        // The ask the node's turn gave goes now, and its reply waits for the model's node to hear it. With room for another ask
        // out and none given, the node takes a turn first.
        Step::AskPointer => {
            let mut t = s.clone();
            if turns && m.size.asks_out > 1 && would_ask(m, &t, false) {
                t = turn(m, &t, None, real, reached, draw)?;
            }
            let Some(next) = m.next_state(&t, step) else {
                return Ok(t);
            };
            let asked = real.unsent.take().ok_or("the model's node asks for the pointer and the code's asks nothing")?;
            let mut seen = real.rows.clone();
            let (reply, told) = real.answer(&ControlRequest::Pointer, &mut seen)?;
            real.tell(&t, &next, &control, told, reached)?;
            let read = next.node.asking.last().map(|one| one.read);
            let ControlReply::Pointer { bundle: named, position } = &reply else {
                return Err(format!("the node's ask was answered {reply:?}"));
            };
            if read != Some((model_position(*position)?, bundle_number(named)?)) {
                return Err(format!("the model's ask read {read:?} and the code's {reply:?}"));
            }
            real.out.push((asked, reply.to_bytes().map_err(|why| format!("{why:?}"))?));
            Ok(next)
        }
        Step::MoveTheRow if next.is_some() => {
            let (key, value) = real.held.take().ok_or("the model's node moves its row and the code's had moved it")?;
            real.board.insert(key, value);
            Ok(after)
        }
        // Anyone asks for an answer. An ask the model counts as none, a second while it waits, still has the code's node look
        // again (finding F-3).
        Step::AskAnswer(position) | Step::Answer(position) if serves && !s.answered.contains(&position) => {
            let answered = m.next_state(s, Step::Answer(position));
            let asks = m.next_state(s, Step::AskAnswer(position));
            let mut seen = real.rows.clone();
            let (reply, told) = real.answer(&ControlRequest::AnswerOf { deploy: u64::from(position) - 1 }, &mut seen)?;
            match (reply, answered) {
                (ControlReply::Answered { .. }, Some(t)) => {
                    real.tell(s, &t, &control, told, reached)?;
                    reached.answers += 1;
                    Ok(t)
                }
                (ControlReply::Answered { .. }, None) => {
                    Err(format!("the code answers the deploy at {position} and the model's barrier has passed {:?}", s.node.passed))
                }
                (ControlReply::Waiting { .. }, None) => {
                    let t = asks.unwrap_or_else(|| s.clone());
                    real.tell(s, &t, &control, told, reached)?;
                    Ok(t)
                }
                (ControlReply::Waiting { .. }, Some(_)) => {
                    Err(format!("the model's barrier has passed {:?} and the code's says the deploy at {position} waits", s.node.passed))
                }
                (other, _) => Err(format!("an ask for the answer said {other:?}")),
            }
        }
        // What the model alone keeps: the control log's checks and claims, the actors' claims, snapshots and logs. Anything else
        // here is a step the model or the driver doesn't take now.
        Step::ControlChecks
        | Step::ClaimControl
        | Step::ControlSnapshot
        | Step::Claim(_)
        | Step::Snapshot(_)
        | Step::Lands(_)
        | Step::Reply(_)
        | Step::LateLands(_)
        | Step::ZombieSigns(_) => Ok(after),
        Step::Propose(_)
        | Step::EndAdmission(..)
        | Step::Deploy(_)
        | Step::ControlLands
        | Step::ControlLateLands
        | Step::Restart
        | Step::CleanStop
        | Step::Tick
        | Step::Start { .. }
        | Step::HearPointer(_)
        | Step::TakeSignals
        | Step::GiveTheAnswer
        | Step::OlderLifeSettles
        | Step::MoveTheRow
        | Step::AskAnswer(_)
        | Step::Answer(_) => Ok(s.clone()),
    }
}

/// With the step taken, the two read the same: the row, the barrier and what the node has to take, and what the pointer names.
/// How each admission stands is `models/board-tie`'s.
fn agree(s: &State, real: &mut Real) -> Result<(), String> {
    let row = real.row()?;
    if row != s.node.row {
        return Err(format!("the model's row names {:?} and the code's {row:?}", s.node.row));
    }
    let passed = real.board.get(&barrier_key(&real.app)).and_then(|value| position_on_board(value)).map(model_position).transpose()?;
    if passed != s.node.passed {
        return Err(format!("the model's barrier has passed {:?} and the code's {passed:?}", s.node.passed));
    }
    let wants_kind = real.key(NodeRow::Wants)?;
    let rows = real.board.iter().filter(|(key, _)| key.starts_with(&wants_kind));
    let wants = rows.filter_map(|(_, value)| position_on_board(value)).max().map(model_position).transpose()?;
    if wants != s.node.wants_row {
        return Err(format!("the model's node has {:?} to take and the code's board {wants:?}", s.node.wants_row));
    }
    let (position, named) = Board::head(&s.control.log, None);
    match real.read(&ControlRequest::Pointer)? {
        ControlReply::Pointer { bundle: head, position: at } => {
            if head != bundle(named) || model_position(at)? != position {
                return Err(format!("the model's pointer names {} at {position} and the control actor's {head} at {at}", bundle(named)));
            }
        }
        other => return Err(format!("a read of the pointer said {other:?}")),
    }
    Ok(())
}

fn walk((size, sets): (&str, &[(&str, u32)]), seed: u64, without: Option<&'static str>, reached: &mut Reached) -> Result<(), String> {
    let sets: Vec<(String, u32)> = sets.iter().map(|(name, number)| ((*name).to_owned(), *number)).collect();
    let m = Board::at(size, &sets, without).ok_or("no such size")?;
    let size = m.size.name.clone();
    let mut s = m.init_states().remove(0);
    // The model's fence is its window and flight and one tick, which is the code's whole wait for an older life.
    let (window_ms, fence_ticks) = (older_life_uploads_land_within_ms(), u64::from(m.size.window) + u64::from(m.size.flight) + 1);
    if window_ms % fence_ticks != 0 {
        return Err(format!("the code's wait of {window_ms} ms is no whole number of the model's {fence_ticks} ticks"));
    }
    let mut real = Real::new(m.size.actors, window_ms / fence_ticks)?;
    // The model's first life has no older life to wait for: the walk's node began a whole wait before its first step.
    real.begin_life(&s)?;
    real.offset_ms += window_ms;
    let mut random = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut draw = move |range: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random % range.max(1) as u64) as usize
    };
    let mut taken = vec![];
    // Half the walks hold a restart and a clean end until a deploy has landed, so that a later life has a deploy to answer
    // while an older life's fence is ahead.
    let restart_late = seed % 2 == 0;
    for _ in 0..LONGEST_WALK {
        let mut steps = vec![];
        m.actions(&s, &mut steps);
        if restart_late && !s.control.log.iter().any(|entry| matches!(entry, Entry::Deploy { .. })) {
            steps.retain(|step| !matches!(step, Step::Restart | Step::CleanStop));
        }
        // Mostly what can go on, so a walk gets somewhere, and sometimes anything, so a refusal and an idle turn are asked for too.
        let can_go: Vec<Step> = steps.iter().copied().filter(|step| m.next_state(&s, *step).is_some_and(|t| t != s)).collect();
        let among = if can_go.is_empty() || draw(4) == 0 { &steps } else { &can_go };
        let step = among[draw(among.len())];
        taken.push(step);
        s = step_both(&m, &s, step, &mut real, reached, &mut draw).map_err(|why| format!("{size} seed {seed}: {step:?}: {why}\n  after {taken:?}"))?;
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
        eprintln!("usage: board-row-tie walk [rule ...]");
        return ExitCode::from(2);
    }
    let reached = match walks(None) {
        Ok(reached) => reached,
        Err(why) => {
            println!("board-row-tie: {why}");
            return ExitCode::from(1);
        }
    };
    let Reached { steps, turns, swaps, drains, between, passes, answers, waits, fenced, later_passes, told_ahead, waited_longer } = reached;
    println!(
        "board-row-tie: {WALKS} walks at each of {} sizes, {steps} steps, {turns} turns, {swaps} swaps, {drains} drains, {between} handlers between a turn and its row, {passes} barrier passes ({later_passes} in a later life), {answers} answers, {waits} waiting starts, {fenced} turns an answer waited on the older life's fence alone, the model and the code at one on each; {told_ahead} positions told ahead of what the model's node hears (F-4), and {waited_longer} turns where the model's fence had passed and the code's wait, counted from its life's start, had not (F-3)",
        SIZES.len()
    );
    // Walks that never got there would agree with anything.
    let mut failed = swaps < 100 || drains < 30 || between < 15 || passes < 100 || answers < 30 || waits < 100 || fenced < 10 || later_passes < 10;
    if failed {
        println!("board-row-tie: that says too little");
    }
    // Each rule named is taken out of the model in turn, and the walks must find the two apart, so a rule named is one they
    // hold the code to.
    for named in &args[1..] {
        let Some(rule) = model::RULES.iter().find(|rule| rule.name == named.as_str()) else {
            println!("board-row-tie: {named} is no rule of the model");
            return ExitCode::from(1);
        };
        match walks(Some(rule.name)) {
            Ok(_) => {
                println!("board-row-tie: without {named}, the walks found the model and the code at one: they don't hold the code to it");
                failed = true;
            }
            Err(why) => println!("board-row-tie: without {named}: {}", why.lines().next().unwrap_or_default()),
        }
    }
    if failed { ExitCode::from(1) } else { ExitCode::SUCCESS }
}
