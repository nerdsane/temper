//! The serve's commit of a held app sets each live arming's timer again, at once if it is past due, with the fire its
//! arming made (S-EVOLVE-15; PR #544 Wave 1B, Audit 1 M6: a held timer looked again every `HELD_LOOK_AGAIN`, writing
//! its row each time, until its app was served).
//!
//! This drives the production machine through a seam that records what its timers hear. A ticket's `Hold` arms its
//! expiry; the app is then served well past that due time, by the kernel's `Hold` move on an actor the node holds
//! served. It holds that the serve sets the arming's own row at once with its own fire:
//! 1. on the machine that armed it;
//! 2. on a new machine, which folds the log;
//! 3. on a new machine whose log starts at a checkpoint after the arming's commit was taken out.
//!
//! It also holds the other half, on the machine a node hosts: a held app's due timer whose arming kept its fire wakes
//! its actor once while the app is held and no more (`waits_while_held`). That wake looks at nothing, writes no row and
//! tells its node nothing, and the serve's commit sets the timer, which then fires once.
use std::collections::BTreeMap;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::limits::HELD_LOOK_AGAIN;
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::actor_name;
use temper_kernel::commit::{
    CommitCause, CommitRecord, KernelCause, KernelMove, MoveMachine, MoveReply, MoveRequest, Serving, checkpoint_of,
};
use temper_kernel::control::ControlReply;
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::platform::PlatformMachine;
use temper_kernel::read_models::checkpoint_key;
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::served::{HeldBundle, NodeBundles};
use temper_kernel::{ActorMachine, DueTimer, MachineError, NodeRow, OnNode, Row, Txn};
use temper_policy::CedarAuthorizers;
use temper_step::TransitionTable;

/// The one authorizer every check's fixture machine runs under, with a policy that lets every caller make every move.
#[path = "../../../checks/one-authorizer/with_authorizer.rs"]
mod with_authorizer;

/// The one span this test's times are made of: a held timer's look again, which the serve has to beat.
fn look_ms() -> u64 {
    HELD_LOOK_AGAIN.value().0
}

/// When the ticket is held, and how long after that its expiry is due: a look each.
fn starts_at_ms() -> u64 {
    look_ms()
}

/// When the app is served: a whole look past the expiry's due time, where a look would have come.
fn served_at_ms() -> u64 {
    starts_at_ms().saturating_add(look_ms()).saturating_add(look_ms())
}

#[derive(Clone, PartialEq, Eq)]
enum Heard {
    Set {
        name: String,
        deadline_ms: u64,
        payload: Vec<u8>,
    },
    Cancel {
        name: String,
    },
}

/// A set's request is told by its length, so a failure reads in a line.
impl std::fmt::Debug for Heard {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Set {
                name,
                deadline_ms,
                payload,
            } => write!(out, "set {name} at {deadline_ms} ms ({} bytes)", payload.len()),
            Self::Cancel { name } => write!(out, "cancel {name}"),
        }
    }
}

/// One actor's rows behind the transaction, and what its timers heard. It is also the actor's node: it holds the
/// pointer row of the app's board and hears what the actor tells it, and its timer table is the host's, which delivers a
/// row once it is due and takes it off the table as it does.
#[derive(Clone, Default)]
struct Seam {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    now_ms: u64,
    heard: Vec<Heard>,
    /// The timer rows the host holds, by name: when each is due and what it delivers.
    timers: BTreeMap<String, (u64, Vec<u8>)>,
    /// What the node's board says of the app's pointer.
    pointer: Option<Vec<u8>>,
    /// What the actor told its node.
    told: Vec<(NodeRow, Vec<u8>)>,
    running: Option<RunningScope>,
}

impl Seam {
    /// Every timer row that is due now, taken off the table, soonest first, as the host delivers them.
    fn take_due(&mut self) -> Vec<DueTimer> {
        let due: Vec<String> = self
            .timers
            .iter()
            .filter(|(_, (deadline_ms, _))| *deadline_ms <= self.now_ms)
            .map(|(row, _)| row.clone())
            .collect();
        let mut taken: Vec<DueTimer> = due
            .into_iter()
            .filter_map(|row| {
                let (deadline_ms, payload) = self.timers.remove(&row)?;
                Some(DueTimer {
                    name: row,
                    deadline_ms,
                    attempt: 0,
                    payload,
                })
            })
            .collect();
        taken.sort_by_key(|timer| timer.deadline_ms);
        taken
    }
}

impl OnNode for Seam {
    fn running(&self) -> Option<&RunningScope> {
        self.running.as_ref()
    }
    fn on_node(&self, row: NodeRow) -> Option<Vec<u8>> {
        if row == NodeRow::Pointer {
            self.pointer.clone()
        } else {
            None
        }
    }
    fn tell_node(&mut self, row: NodeRow, value: &[u8]) {
        self.told.push((row, value.to_vec()));
    }
}

impl Txn for Seam {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        self.now_ms
    }
    fn epoch(&self) -> u64 {
        1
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
        let under = self
            .rows
            .iter()
            .filter(|(key, _)| key.starts_with(prefix) && key.as_slice() >= start);
        Ok(under
            .take(most)
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect())
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(&mut self, name: &str, deadline_ms: u64, payload: &[u8], _retries: u32) -> Result<(), MachineError> {
        self.timers.insert(name.to_owned(), (deadline_ms, payload.to_vec()));
        self.heard.push(Heard::Set {
            name: name.to_owned(),
            deadline_ms,
            payload: payload.to_vec(),
        });
        Ok(())
    }
    fn cancel_timer(&mut self, name: &str) -> Result<(), MachineError> {
        self.timers.remove(name);
        self.heard.push(Heard::Cancel { name: name.to_owned() });
        Ok(())
    }
}

fn name(text: &str) -> Result<Name, String> {
    Name::parse(text).map_err(|why| format!("{text}: {why:?}"))
}

fn to_status(variant: &str) -> Result<Effect, String> {
    Ok(Effect::Set {
        on: Target::This,
        field: name("status")?,
        value: Expr::Variant {
            name: name(variant)?,
            payload: None,
        },
    })
}

fn action(called: &str, sources: Sources, effects: Vec<Effect>, follow_ons: Vec<FollowOn>) -> Result<Action, String> {
    Ok(Action {
        name: name(called)?,
        record: name("Ticket")?,
        sources,
        input: InputSchema { keys: Vec::new() },
        guard: Vec::new(),
        effects,
        follow_ons,
        published: false,
        sentence: None,
    })
}

/// `Hold` makes a ticket `Held` and arms its expiry, with what the fire is to take; `Again` moves it and arms nothing.
fn app() -> Result<App, String> {
    let held = || name("Held").map(|held| Sources::Statuses(vec![held]));
    let takes = BTreeMap::from([(name("reason")?, Expr::Literal(Value::Text(String::from("late").into())))]);
    let mut expire = action("Expire", held()?, vec![to_status("Released")?], Vec::new())?;
    expire.input = InputSchema {
        keys: vec![InputKey {
            name: name("reason")?,
            ty: Type::Text,
            source: InputSource::Caller,
        }],
    };
    let arm = FollowOn::ArmTimer {
        timer: name("expiry")?,
        input: takes.into(),
    };
    Ok(App {
        records: vec![Record {
            name: name("Ticket")?,
            fields: vec![Field {
                name: name("status")?,
                ty: Type::Sum([(name("Held")?, None), (name("Released")?, None)].into()),
                index: false,
                server_derived: false,
                personal_to: None,
                initial: None,
                elements_owned_by: None,
                third_party: None,
                short_lived: None,
                sentence: None,
            }],
            status: name("status")?,
            superstates: Vec::new(),
            alternate_ids: Vec::new(),
            parent: None,
            status_sentences: BTreeMap::new().into(),
        }],
        actions: vec![
            action("Hold", Sources::Absent, vec![to_status("Held")?], vec![arm])?,
            action("Again", held()?, vec![to_status("Held")?], Vec::new())?,
            expire,
        ],
        rules: Vec::new(),
        timers: vec![Timer {
            name: name("expiry")?,
            record: name("Ticket")?,
            when: TimerWhen::Wait {
                after: Expr::Literal(Value::Milliseconds(Int::from_i128(i128::from(look_ms())))),
            },
            fires: name("Expire")?,
        }],
        imports: Vec::new(),
        integrations: Vec::new(),
        module_contracts: Vec::new(),
        converters: Vec::new(),
        policy: Policy::default(),
        limits: Vec::new(),
    })
}

fn machine() -> Result<MoveMachine, String> {
    let serving = Serving {
        bundle: String::from("a test's bundle"),
        control_position: 0,
    };
    Ok(with_authorizer::with_authorizer(TransitionTable::new(app()?), serving))
}

fn request(called: &str, key: &str) -> Result<MoveRequest, String> {
    let person = OpaqueId::new(String::from("person"));
    Ok(MoveRequest {
        set: name("Ticket")?,
        action: name(called)?,
        record: OpaqueId::new(String::from("t")),
        input: Vec::new(),
        principal: Principal::verified(
            CallerKind::AgentForPerson,
            OpaqueId::new(String::from("agent")),
            Some(person),
        ),
        key: key.to_owned(),
        trace_context: Vec::new(),
        platform_positions: Vec::new(),
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    })
}

fn failed(why: MachineError) -> String {
    format!("{why:?}")
}

fn move_on(machine: &mut MoveMachine, seam: &mut Seam, called: &str) -> Result<(), String> {
    seam.heard.clear();
    let asked = request(called, &format!("key-{called}"))?.to_bytes().map_err(failed)?;
    machine.handle(&asked, seam).map_err(failed)?;
    Ok(())
}

/// What the serve's commit had the seam's timers hear.
fn serve(machine: &mut MoveMachine, mut seam: Seam) -> Result<Vec<Heard>, String> {
    seam.heard.clear();
    let served = KernelMove {
        cause: KernelCause::Hold { at: 1 },
    };
    machine.handle(&served.to_bytes(), &mut seam).map_err(failed)?;
    Ok(seam.heard)
}

/// The log taken out behind a checkpoint at its last commit, as the commit that writes one leaves it.
fn taken_out_behind(seam: &Seam) -> Result<Seam, String> {
    let log = seam.rows.iter().filter(|(key, _)| key.starts_with(LOG_PREFIX));
    let commits: Vec<CommitRecord> = log
        .map(|(_, row)| CommitRecord::from_row(row))
        .collect::<Result<_, _>>()
        .map_err(failed)?;
    let last = commits
        .last()
        .map(|commit| commit.position)
        .ok_or("the log holds no commit")?;
    let checkpoint = checkpoint_of(&app()?, &commits).map_err(failed)?;
    let mut behind = seam.clone();
    behind
        .rows
        .retain(|key, _| !key.starts_with(LOG_PREFIX) || *key == log_key(last));
    behind.rows.insert(checkpoint_key(last), checkpoint);
    Ok(behind)
}

pub fn the_serve_sets_held_armings_again() -> Result<(), String> {
    let mut seam = Seam {
        now_ms: starts_at_ms(),
        ..Seam::default()
    };
    let mut armed_on = machine()?;
    move_on(&mut armed_on, &mut seam, "Hold")?;
    let [Heard::Set { name, payload, .. }] = seam.heard.as_slice() else {
        return Err(format!("Hold's seam heard {:?}", seam.heard));
    };
    let wanted = vec![Heard::Set {
        name: name.clone(),
        deadline_ms: served_at_ms(),
        payload: payload.clone(),
    }];
    seam.now_ms = starts_at_ms().saturating_add(1);
    move_on(&mut armed_on, &mut seam, "Again")?;
    seam.now_ms = served_at_ms();

    let mut broken = Vec::new();
    let served = [
        ("the arming machine", serve(&mut armed_on, seam.clone())?),
        ("a new machine", serve(&mut machine()?, seam.clone())?),
        (
            "a new machine from a checkpoint",
            serve(&mut machine()?, taken_out_behind(&seam)?)?,
        ),
    ];
    for (on, heard) in served {
        if heard != wanted {
            broken.push(format!("the serve on {on} heard {heard:?}, not {wanted:?}"));
        }
    }
    if broken.is_empty() {
        Ok(())
    } else {
        Err(broken.join("; "))
    }
}

#[test]
fn the_serve_sets_held_armings_again_at_once() -> Result<(), String> {
    the_serve_sets_held_armings_again()
}

// ---- the wake of a held app's due timer, on the machine a node hosts (S-EVOLVE-15) ----

/// The tenant and the app the ticket's actor is under, and the bundle its node serves.
const TENANT: &str = "00000000000000000000000000000001";
const APP: &str = "00000000000000000000000000000002";
const BUNDLE: &str = "bundle-of-tickets";
/// A bundle a later deploy of the app would name, which its node holds beside the first.
const LATER_BUNDLE: &str = "bundle-of-tickets-later";

/// Every move of the app's actions permitted to every kind of caller, as a node's Cedar authorizer reads it: policy is not what
/// this test is about.
fn permitting_every_move() -> Result<App, String> {
    let mut app = app()?;
    let mut statements = Vec::new();
    for action in &app.actions {
        for caller in [CallerKind::Person, CallerKind::AgentForPerson, CallerKind::Platform] {
            statements.push(Statement {
                decision: Decision::Permit,
                who: Who::Caller(caller),
                what: What::Moves {
                    record: RecordRef(action.record.clone()),
                    actions: vec![ActionRef(action.name.clone())],
                },
                condition: None,
            });
        }
    }
    app.policy = Policy {
        groups: Vec::new(),
        roles: Vec::new(),
        statements,
    };
    Ok(app)
}

/// What a node's board says of the app's pointer: it names the bundle at this position of the control log, held or not.
fn pointer_row(held: bool, position: u64) -> Result<Vec<u8>, String> {
    let bundle = BUNDLE.to_owned();
    let reply = if held {
        ControlReply::Held { bundle, position }
    } else {
        ControlReply::Pointer { bundle, position }
    };
    reply.to_bytes().map_err(failed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Delivery {
    /// The app is held: the timer fired nothing.
    Waited,
    /// The machine ran the timer.
    Ran,
}

/// The ticket's actor as a node hosts it: the production `PlatformMachine` over a node that holds the app's bundle, so
/// the actor follows the pointer its node's board holds.
struct Node {
    machine: PlatformMachine,
    given: NodeBundles,
    running: RunningScope,
}

impl Node {
    /// A node's machine over these rows, started as a node starts it.
    fn start_on(seam: &mut Seam) -> Result<Self, String> {
        let actor = actor_name(&name("Ticket")?, "t");
        let running = mint_running(&format!("t{TENANT}-a{APP}-{actor}")).map_err(|why| format!("{why:?}"))?;
        let RunningScope::Actor(scope) = &running else {
            return Err(format!("{actor} names no app's actor"));
        };
        let serving = Serving {
            bundle: BUNDLE.to_owned(),
            control_position: deployed_at(),
        };
        let mut given = NodeBundles::default();
        // A node that holds a second bundle of the app is one whose actors follow its pointer (`NodeBundles::follows`).
        let held = HeldBundle::of(permitting_every_move()?, serving).also_holds(LATER_BUNDLE, permitting_every_move()?);
        given.hold(&scope.app(), held);
        let mut machine = PlatformMachine::default();
        machine.runs_in(Ok(running.clone())).map_err(failed)?;
        machine.serves(&given, scope);
        machine.answers_through(&CedarAuthorizers, &running);
        seam.running = Some(running.clone());
        machine.start(seam).map_err(failed)?;
        machine
            .recovered(Some(&running), seam)
            .map_err(|why| why.word().to_owned())?;
        Ok(Self {
            machine,
            given,
            running,
        })
    }

    /// What the host does before each run: the machine follows the pointer its node's board holds.
    fn follow(&mut self, seam: &Seam) -> Result<(), String> {
        self.machine
            .follow_the_pointer(
                seam.pointer.as_deref(),
                &self.given,
                &CedarAuthorizers,
                Some(&self.running),
            )
            .map_err(failed)
    }

    /// One move of the actor, with what its timers and its node heard of it kept apart from before.
    fn act(&mut self, seam: &mut Seam, asked: &[u8]) -> Result<MoveReply, String> {
        seam.heard.clear();
        seam.told.clear();
        self.follow(seam)?;
        let reply = self.machine.handle(asked, seam).map_err(failed)?;
        MoveReply::from_bytes(&reply).map_err(failed)
    }

    /// The kernel's `Hold` move at this position of the control log, after the node's board says the app is held there
    /// or not: a hold, or the serve.
    fn pass(&mut self, seam: &mut Seam, held: bool, at: u64) -> Result<MoveReply, String> {
        seam.pointer = Some(pointer_row(held, at)?);
        let moved = KernelMove {
            cause: KernelCause::Hold { at },
        };
        self.act(seam, &moved.to_bytes())
    }

    /// A due timer as a host delivers it: the machine says whether its app is held, which has it wait, and otherwise
    /// runs it.
    fn deliver(&mut self, seam: &mut Seam, timer: &DueTimer) -> Result<Delivery, String> {
        seam.heard.clear();
        seam.told.clear();
        self.follow(seam)?;
        if self.machine.waits_while_held(timer, seam).map_err(failed)? {
            return Ok(Delivery::Waited);
        }
        self.machine.on_timer(timer, seam).map_err(failed)?;
        Ok(Delivery::Ran)
    }
}

/// The position of the control log of the deploy the node serves.
const fn deployed_at() -> u64 {
    1
}

/// The position of the control log the node's board says the app is held at: the one after the deploy it serves.
const fn held_at() -> u64 {
    deployed_at().saturating_add(1)
}

fn applied(reply: &MoveReply) -> bool {
    matches!(reply, MoveReply::Applied { .. })
}

fn commits_of(seam: &Seam) -> Result<Vec<CommitRecord>, String> {
    seam.rows
        .iter()
        .filter(|(key, _)| key.starts_with(LOG_PREFIX))
        .map(|(_, row)| CommitRecord::from_row(row).map_err(failed))
        .collect()
}

/// A held app's due timer whose arming kept its fire wakes its actor once and no more, and the timer fires once after the
/// serve. `behind_a_checkpoint` has the arming's commit taken out of the log behind a checkpoint, which keeps its fire.
pub fn a_held_app_wakes_a_kept_timer_once(behind_a_checkpoint: bool) -> Result<(), String> {
    let look = look_ms();
    let mut seam = Seam {
        now_ms: starts_at_ms(),
        pointer: Some(pointer_row(false, 1)?),
        ..Seam::default()
    };
    let mut node = Node::start_on(&mut seam)?;
    let armed = node.act(&mut seam, &request("Hold", "key-Hold")?.to_bytes().map_err(failed)?)?;
    if !applied(&armed) {
        return Err(format!("Hold came to {armed:?}"));
    }
    let (row, due_ms, payload) = {
        let timers: Vec<_> = seam.timers.iter().collect();
        let [(row, (due_ms, payload))] = timers.as_slice() else {
            return Err(format!(
                "Hold left the host's timers as {:?}",
                seam.timers.keys().collect::<Vec<_>>()
            ));
        };
        ((*row).clone(), *due_ms, payload.clone())
    };
    if due_ms != starts_at_ms().saturating_add(look) {
        return Err(format!("the expiry was set for {due_ms} ms, not a look after the hold"));
    }
    if behind_a_checkpoint {
        seam.now_ms = starts_at_ms().saturating_add(1);
        let again = node.act(&mut seam, &request("Again", "key-Again")?.to_bytes().map_err(failed)?)?;
        if !applied(&again) {
            return Err(format!("Again came to {again:?}"));
        }
        seam = taken_out_behind(&seam)?;
    }
    // The app is held a moment later, as the kernel's pass over the actor commits it, and a new machine takes it up.
    seam.now_ms = starts_at_ms().saturating_add(2);
    let mut node = Node::start_on(&mut seam)?;
    let held = node.pass(&mut seam, true, held_at())?;
    if !applied(&held) || !seam.heard.is_empty() {
        return Err(format!(
            "the hold came to {held:?}, and its timers heard {:?}",
            seam.heard
        ));
    }

    let mut broken = Vec::new();

    // 1. The timer comes due while the app is held: its actor waits and writes no row. With its fire kept it sets and
    //    tells nothing; with none kept it sets its row a look later and tells its node so (`wakes_held`).
    seam.now_ms = due_ms.saturating_add(1);
    let mut taken = seam.take_due();
    let (Some(due), true) = (taken.pop(), taken.is_empty()) else {
        return Err(format!("the timer row {row} is not the one due at {} ms", seam.now_ms));
    };
    if (due.name.as_str(), &due.payload) != (row.as_str(), &payload) {
        broken.push(format!("the host delivers {:?}, not the row Hold set", due.name));
    }
    let (rows, commits) = (seam.rows.clone(), commits_of(&seam)?.len());
    let wake = node.deliver(&mut seam, &due)?;
    if wake != Delivery::Waited {
        broken.push(format!("the held timer's wake is {wake:?}, not Waited"));
    }
    if !seam.heard.is_empty() {
        broken.push(format!("the held timer's wake heard {:?}, not nothing", seam.heard));
    }
    if !seam.told.is_empty() {
        broken.push(format!(
            "the held timer's wake told its node {:?}, not nothing",
            seam.told
        ));
    }
    if seam.rows != rows || commits_of(&seam)?.len() != commits {
        broken.push(String::from("the held timer's wake wrote a row"));
    }
    if !seam.timers.is_empty() {
        broken.push(format!(
            "the held timer's wake left the rows {:?}",
            seam.timers.keys().collect::<Vec<_>>()
        ));
    }

    // 2. Two look spans later nothing more has happened: no row is due and nothing was heard or told.
    let two_looks_on = seam.now_ms.saturating_add(look.saturating_mul(2)).saturating_add(1);
    seam.now_ms = two_looks_on;
    let looks = seam.take_due();
    if !looks.is_empty() {
        broken.push(format!("{} timer(s) came due while the app stayed held", looks.len()));
    }
    if !seam.heard.is_empty() || !seam.told.is_empty() || !seam.timers.is_empty() {
        broken.push(format!(
            "after two looks the seam heard {:?}, was told {:?} and holds timers {:?}",
            seam.heard,
            seam.told,
            seam.timers.keys().collect::<Vec<_>>()
        ));
    }
    if seam.rows != rows {
        broken.push(String::from("a row was written while the app stayed held"));
    }
    if !broken.is_empty() {
        return Err(broken.join("; "));
    }

    // 3. The serve's commit sets that timer's row once, at once, with the request its arming made.
    let served_at = seam.now_ms;
    let served = node.pass(&mut seam, false, 3)?;
    let wanted = vec![Heard::Set {
        name: row.clone(),
        deadline_ms: served_at,
        payload: payload.clone(),
    }];
    if !applied(&served) || seam.heard != wanted {
        broken.push(format!("the serve ({served:?}) heard {:?}, not {wanted:?}", seam.heard));
    }

    // 4. That row's move commits once, and the same row delivered again commits nothing.
    let mut taken = seam.take_due();
    let (Some(due), true) = (taken.pop(), taken.is_empty()) else {
        broken.push(String::from("the serve left no one row due"));
        return Err(broken.join("; "));
    };
    let before = commits_of(&seam)?.len();
    let first = node.deliver(&mut seam, &due)?;
    let fired = commits_of(&seam)?;
    let last = fired.last();
    if first != Delivery::Ran || fired.len() != before.saturating_add(1) {
        broken.push(format!(
            "the served timer is {first:?} and commits went {before} -> {}",
            fired.len()
        ));
    }
    if !last.is_some_and(|commit| {
        commit.action.as_str() == "Expire"
            && commit.fired.as_ref().map(Name::as_str) == Some("expiry")
            && commit.refused.is_none()
            && commit.cause == CommitCause::Move(Cause::TimerFire)
    }) {
        broken.push(format!(
            "the fire's commit is {:?}",
            last.map(|commit| (commit.action.as_str().to_owned(), &commit.fired, &commit.refused))
        ));
    }
    let rows = seam.rows.clone();
    let again = node.deliver(&mut seam, &due)?;
    if again != Delivery::Ran || commits_of(&seam)?.len() != fired.len() || seam.rows != rows {
        broken.push(format!(
            "the same row delivered again is {again:?} and commits went {} -> {}",
            fired.len(),
            commits_of(&seam)?.len()
        ));
    }
    seam.now_ms = seam.now_ms.saturating_add(look.saturating_mul(2));
    if !seam.timers.is_empty() {
        broken.push(format!(
            "the timer is set again after it fired: {:?}",
            seam.timers.keys().collect::<Vec<_>>()
        ));
    }
    if broken.is_empty() {
        Ok(())
    } else {
        Err(broken.join("; "))
    }
}

#[test]
fn a_held_app_wakes_a_kept_timer_once_and_it_fires_once_after_the_serve() -> Result<(), String> {
    a_held_app_wakes_a_kept_timer_once(false)?;
    a_held_app_wakes_a_kept_timer_once(true)
}
