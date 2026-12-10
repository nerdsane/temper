//! `checks/49-one-timer-kind` (S-WORK-01): the one step and the kernel machine, on a whole app, through the seam. What
//! this program stands in for is what a shell does: the rows behind a transaction and what its timers heard.
//!
//! The script builds this file against v2's crates and runs it. Exit 1 is a broken rule.

#[path = "../one-authorizer/with_authorizer.rs"]
mod with_authorizer;

use with_authorizer::with_authorizer;
use std::collections::BTreeMap;
use std::process::ExitCode;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::Policy;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_ir::scope::AppId;
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::{CommitCause, CommitRecord, MoveMachine, MoveReply, MoveRequest, MoveWatch, Serving};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::policy::{Authority, Authorizer};
use temper_kernel::start::{BundleUnreadable, ReadAnswer, StartFailure};
use temper_kernel::{ActorMachine, DueTimer, MachineError, Row, Txn};
use temper_step::{Planned, TransitionTable};

const EXPIRY: &str = "expiry";
const CHILD: &str = "child_expiry";
const STARTS_AT_MS: u64 = 10_000;
const EXPIRY_AFTER_MS: u64 = 1_000;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_string())
}

/// What the machine asked of the seam's timers.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Heard {
    Set { name: String, deadline_ms: u64, payload: Vec<u8> },
    Cancel { name: String },
}

/// One actor's rows behind the transaction, and what its timers heard in this run.
#[derive(Clone, Default)]
struct Seam {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    now_ms: u64,
    heard: Vec<Heard>,
}

impl Txn for Seam {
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
        let under = self.rows.iter().filter(|(key, _)| key.starts_with(prefix) && key.as_slice() >= start);
        Ok(under.take(most).map(|(key, value)| (key.clone(), value.clone())).collect())
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(&mut self, name: &str, deadline_ms: u64, payload: &[u8], _retries: u32) -> Result<(), MachineError> {
        self.heard.push(Heard::Set {
            name: name.to_string(),
            deadline_ms,
            payload: payload.to_vec(),
        });
        Ok(())
    }
    fn cancel_timer(&mut self, name: &str) -> Result<(), MachineError> {
        self.heard.push(Heard::Cancel { name: name.to_string() });
        Ok(())
    }
}

fn status(variant: &str) -> Expr {
    Expr::Variant {
        name: name(variant),
        payload: None,
    }
}

fn to_status(variant: &str) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name("status"),
        value: status(variant),
    }
}

fn millis(ms: u64) -> Expr {
    Expr::Literal(Value::Milliseconds(Int::from_i128(i128::from(ms))))
}

fn record(called: &str, parent: Option<&str>) -> Record {
    Record {
        name: name(called),
        fields: vec![Field {
            name: name("status"),
            ty: Type::Sum([(name("Held"), None), (name("Released"), None)].into()),
            index: false,
            server_derived: false,
            personal_to: None,
            initial: None,
            elements_owned_by: None,
            third_party: None,
            short_lived: None,
            sentence: None,
        }],
        status: name("status"),
        superstates: Vec::new(),
        alternate_ids: Vec::new(),
        parent: parent.map(name),
        status_sentences: BTreeMap::new().into(),
    }
}

fn action(called: &str, sources: Sources, effects: Vec<Effect>, follow_ons: Vec<FollowOn>) -> Action {
    Action {
        name: name(called),
        record: name("Ticket"),
        sources,
        input: InputSchema { keys: Vec::new() },
        guard: Vec::new(),
        effects,
        follow_ons,
        published: false,
        sentence: None,
    }
}

/// `Hold` makes a ticket into `Held` and arms its expiry, with what the fire is to take. `Again` goes from `Held`
/// back to `Held` and says nothing of a timer, and `Return` comes into `Held` from elsewhere and says nothing of one
/// either. `Rearm` replaces the timer, `Release` cancels it, and `Bud` makes a child with its own timer.
fn app() -> App {
    let held = || Sources::Statuses(vec![name("Held")]);
    let arm = |timer: &str, input: BTreeMap<Name, Expr>| FollowOn::ArmTimer {
        timer: name(timer),
        input: input.into(),
    };
    let takes = BTreeMap::from([(name("reason"), Expr::Literal(Value::Text("late".to_string().into())))]);
    let mut expire = action("Expire", held(), vec![to_status("Released")], Vec::new());
    expire.input = InputSchema {
        keys: vec![InputKey {
            name: name("reason"),
            ty: Type::Text,
            source: InputSource::Caller,
        }],
    };
    let bud = Effect::Spawn {
        record: name("Line"),
        id: Expr::Literal(Value::Id {
            record: name("Line"),
            id: id("line-1"),
        }),
        fields: BTreeMap::from([(name("status"), status("Held"))]).into(),
    };
    let actions = vec![
        action("Hold", Sources::Absent, vec![to_status("Held")], vec![arm(EXPIRY, takes.clone())]),
        action("Again", held(), vec![to_status("Held")], Vec::new()),
        action("Return", Sources::Statuses(vec![name("Released")]), vec![to_status("Held")], Vec::new()),
        action("Rearm", held(), Vec::new(), vec![arm(EXPIRY, takes)]),
        action("Release", held(), vec![to_status("Released")], vec![FollowOn::CancelTimer { timer: name(EXPIRY) }]),
        action("Bud", held(), vec![bud], vec![arm(CHILD, BTreeMap::new())]),
        action("Passed", held(), Vec::new(), Vec::new()),
        expire,
    ];
    App {
        records: vec![record("Ticket", None), record("Line", Some("Ticket"))],
        actions,
        rules: Vec::new(),
        timers: vec![
            Timer {
                name: name(EXPIRY),
                record: name("Ticket"),
                when: TimerWhen::Wait {
                    after: millis(EXPIRY_AFTER_MS),
                },
                fires: name("Expire"),
            },
            Timer {
                name: name(CHILD),
                record: name("Ticket"),
                when: TimerWhen::Wait {
                    after: millis(2 * EXPIRY_AFTER_MS),
                },
                fires: name("Passed"),
            },
        ],
        imports: Vec::new(),
        integrations: Vec::new(),
        module_contracts: Vec::new(),
        converters: Vec::new(),
        policy: Policy::default(),
        limits: Vec::new(),
    }
}

fn machine_of(app: App) -> MoveMachine {
    let serving = Serving {
        bundle: "a fixture's bundle".to_string(),
        control_position: 0,
    };
    with_authorizer(TransitionTable::new(app), serving)
}

fn agent() -> Principal {
    Principal::verified(CallerKind::AgentForPerson, id("agent"), Some(id("person")))
}

fn request(called: &str, key: &str) -> MoveRequest {
    MoveRequest {
        set: name("Ticket"),
        action: name(called),
        record: id("t"),
        input: Vec::new(),
        principal: agent(),
        key: key.to_string(),
        trace_context: Vec::new(),
        platform_positions: Vec::new(),
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    }
}

/// One run: what the machine answered, the commit it left if any, and what the seam's timers heard.
struct Ran {
    reply: MoveReply,
    commit: Option<CommitRecord>,
    heard: Vec<Heard>,
}

fn run(machine: &mut MoveMachine, seam: &mut Seam, called: &str) -> Result<Ran, MachineError> {
    seam.heard.clear();
    seam.now_ms += 100;
    let before = seam.rows.clone();
    let asked = request(called, &format!("key-{}", seam.rows.len())).to_bytes()?;
    let reply = MoveReply::from_bytes(&machine.handle(&asked, seam)?)?;
    let new: Vec<_> = seam.rows.iter().filter(|(key, _)| !before.contains_key(*key)).collect();
    let commit = match new.as_slice() {
        [] => None,
        [(key, row)] if key.starts_with(LOG_PREFIX) => Some(CommitRecord::from_row(row)?),
        more => return Err(MachineError(format!("one move left {} rows", more.len()))),
    };
    let heard = seam.heard.clone();
    Ok(Ran { reply, commit, heard })
}

fn time_of(ms: u64) -> Time {
    Time(Int::from_i128(i128::from(ms)))
}

/// What a commit's own follow-ons say the seam must hear, in order.
fn wanted_of(commit: &CommitRecord) -> Vec<(String, Option<Time>)> {
    let mut wanted = Vec::new();
    for follow_on in &commit.follow_ons {
        match follow_on {
            Planned::ArmTimer {
                timer,
                at: Value::Time(at),
                ..
            } => wanted.push((timer.as_str().to_string(), Some(at.clone()))),
            Planned::ArmTimer { timer, at, .. } => {
                wanted.push((format!("{} at {at:?}, which is no time", timer.as_str()), None));
            }
            Planned::CancelTimer { timer } => wanted.push((timer.as_str().to_string(), None)),
            _ => {}
        }
    }
    wanted
}

fn seam_ms(time: &Time) -> u64 {
    let bytes = time.0.magnitude();
    bytes.iter().fold(0, |total, byte| (total << 8) | u64::from(*byte))
}

/// The seam heard exactly what this commit's follow-ons say, in that order, and nothing else.
fn the_seam_hears_only_the_commit(called: &str, ran: &Ran, broken: &mut Vec<String>) {
    let Some(commit) = &ran.commit else {
        if !ran.heard.is_empty() {
            broken.push(format!("{called} left no commit, and the seam heard {:?}", ran.heard));
        }
        return;
    };
    let wanted = wanted_of(commit);
    let heard: Vec<(String, Option<u64>)> = ran
        .heard
        .iter()
        .map(|one| match one {
            Heard::Set { name, deadline_ms, .. } => (name.clone(), Some(*deadline_ms)),
            Heard::Cancel { name } => (name.clone(), None),
        })
        .collect();
    let said: Vec<(String, Option<u64>)> = wanted
        .iter()
        .map(|(name, at)| (name.clone(), at.as_ref().map(seam_ms)))
        .collect();
    if heard != said {
        broken.push(format!(
            "{called}: its commit says {said:?}, and the seam heard {heard:?}: a timer lives in the commit that arms it"
        ));
    }
}

fn the_commit_holds_all_of_an_arming(ran: &Ran, seam_now_ms: u64, broken: &mut Vec<String>) {
    let Some(commit) = &ran.commit else {
        broken.push("Hold left no commit".to_string());
        return;
    };
    let armed = commit.follow_ons.iter().find_map(|one| match one {
        Planned::ArmTimer { timer, at, input } => Some((timer, at, input)),
        _ => None,
    });
    let Some((timer, at, input)) = armed else {
        broken.push(format!("Hold's commit holds no timer: {:?}", commit.follow_ons));
        return;
    };
    let due = time_of(seam_now_ms + EXPIRY_AFTER_MS);
    if timer.as_str() != EXPIRY {
        broken.push(format!("the commit names its timer {}, and the spec declares {EXPIRY}", timer.as_str()));
    }
    if *at != Value::Time(due.clone()) {
        broken.push(format!("the commit stores {at:?} for a timer due at {due:?}: T is absolute wall-clock time"));
    }
    if input.get(&name("reason")) != Some(&Value::Text("late".to_string().into())) {
        broken.push(format!("the commit stores {input:?} as what the fire takes"));
    }
    if commit.position != 0 || commit.cause != CommitCause::Move(Cause::Request) {
        broken.push(format!("the commit stores {} and {:?} as its position and cause", commit.position, commit.cause));
    }
    if commit.principal != agent() || commit.principal.acting_for() != Some(&id("person")) {
        broken.push(format!("the commit stores {:?} as who armed it", commit.principal));
    }
    if commit.next_due != Some(due) {
        broken.push(format!("the commit names {:?} as next due", commit.next_due));
    }
}

/// The fire the seam's timer carries takes what the commit stored, as who armed it, and is no timer of its own.
fn the_fire_comes_from_the_arming(ran: &Ran, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let Some(Heard::Set { payload, .. }) = ran.heard.first() else {
        broken.push(format!("Hold's seam heard {:?}", ran.heard));
        return Ok(());
    };
    let fire = MoveRequest::from_bytes(payload)?;
    let stored = vec![("reason".to_string(), Value::Text("late".to_string().into()))];
    if fire.action != name("Expire") || fire.principal != agent() || fire.input != stored || fire.record != id("t") {
        broken.push(format!("the timer's fire would run as {fire:?}"));
    }
    Ok(())
}

/// One whole walk of the app, by a machine that lives through it or by a new one for each run, as a host may do.
fn walk(app: &App, new_machine_each_run: bool) -> Result<Vec<(Vec<Heard>, BTreeMap<Vec<u8>, Vec<u8>>)>, MachineError> {
    let mut machine = machine_of(app.clone());
    let mut seam = Seam {
        now_ms: STARTS_AT_MS,
        ..Seam::default()
    };
    let mut seen = Vec::new();
    for called in ["Hold", "Again", "Rearm", "Bud", "Release", "Return", "Rearm", "Again"] {
        if new_machine_each_run {
            machine = machine_of(app.clone());
        }
        let ran = run(&mut machine, &mut seam, called)?;
        seen.push((ran.heard, seam.rows.clone()));
    }
    let timer = DueTimer {
        name: EXPIRY.to_string(),
        deadline_ms: seam.now_ms,
        attempt: 0,
        payload: request("Expire", "not an arming's key").to_bytes()?,
    };
    if new_machine_each_run {
        machine = machine_of(app.clone());
    }
    seam.heard.clear();
    seam.now_ms += 10 * EXPIRY_AFTER_MS;
    machine.on_timer(&timer, &mut seam)?;
    seen.push((seam.heard.clone(), seam.rows.clone()));
    Ok(seen)
}

/// All a machine holds, field by field, by what each is made of where its own type is the kernel's alone. Sesh allowed
/// the five after the first two (decision 99, "1 3 4 5 6 - yes"), and none of them keeps a timer: a further field fails.
type MachineHolds = (
    TransitionTable,
    Serving,
    // `authorizer`
    Option<(Box<dyn Authorizer>, Authority)>,
    // `watch`
    Option<Box<dyn MoveWatch>>,
    // `bundle_of`
    Option<fn(AppId) -> Result<TransitionTable, BundleUnreadable>>,
    // `read_at_start`
    Result<ReadAnswer, StartFailure>,
    // `own_name`
    Option<String>,
);

fn check(broken: &mut Vec<String>) -> Result<(), MachineError> {
    if size_of::<MoveMachine>() != size_of::<MachineHolds>() {
        broken.push("a machine holds more than `MachineHolds` names, and a timer lives in no machine".to_string());
    }
    let app = app();
    let mut machine = machine_of(app.clone());
    let mut seam = Seam {
        now_ms: STARTS_AT_MS,
        ..Seam::default()
    };

    let made = run(&mut machine, &mut seam, "Hold")?;
    the_commit_holds_all_of_an_arming(&made, seam.now_ms, broken);
    the_fire_comes_from_the_arming(&made, broken)?;
    the_seam_hears_only_the_commit("Hold", &made, broken);
    let due = made.commit.as_ref().and_then(|commit| commit.next_due.clone());

    let again = run(&mut machine, &mut seam, "Again")?;
    the_seam_hears_only_the_commit("Again", &again, broken);
    match &again.commit {
        Some(commit) if commit.follow_ons.is_empty() && commit.next_due == due => {}
        commit => broken.push(format!(
            "a move from a status back to itself, with no word of a timer, committed {commit:?}: nothing arms on entry"
        )),
    }

    let refused = run(&mut machine, &mut seam, "Return")?;
    the_seam_hears_only_the_commit("a refused Return", &refused, broken);
    if refused.commit.is_some() || !matches!(refused.reply, MoveReply::Refused { .. }) {
        broken.push(format!("Return from Held answered {:?}", refused.reply));
    }

    let replaced = run(&mut machine, &mut seam, "Rearm")?;
    the_seam_hears_only_the_commit("Rearm", &replaced, broken);
    let moved = replaced.commit.as_ref().and_then(|commit| commit.next_due.clone());
    if moved == due || moved != Some(time_of(seam.now_ms + EXPIRY_AFTER_MS)) {
        broken.push(format!("a replace moved the next due time from {due:?} to {moved:?}"));
    }

    let bud = run(&mut machine, &mut seam, "Bud")?;
    the_seam_hears_only_the_commit("Bud", &bud, broken);
    match &bud.commit {
        Some(commit) if commit.written.iter().any(|one| one.record == name("Line")) && !commit.follow_ons.is_empty() => {}
        commit => broken.push(format!("a spawned child's timer is in the commit that makes it, and that was {commit:?}")),
    }

    let gone = run(&mut machine, &mut seam, "Release")?;
    the_seam_hears_only_the_commit("Release", &gone, broken);
    if !matches!(gone.heard.as_slice(), [Heard::Cancel { name }] if name == EXPIRY) {
        broken.push(format!("Release cancels the timer, and the seam heard {:?}", gone.heard));
    }

    let entered = run(&mut machine, &mut seam, "Return")?;
    the_seam_hears_only_the_commit("Return", &entered, broken);
    if !entered.heard.is_empty() {
        broken.push(format!("a move into a timed status armed {:?}: nothing arms on entry", entered.heard));
    }

    if seam.rows.keys().any(|key| !key.starts_with(LOG_PREFIX)) || !seam.rows.contains_key(&log_key(0)) {
        broken.push("a timer left a row beside the log".to_string());
    }

    // A timer goes by its declared name, never by where the spec lists it.
    let mut turned = app.clone();
    turned.timers.reverse();
    if walk(&app, false)? != walk(&turned, false)? {
        broken.push("moving a timer's declaration changed what a commit or the seam holds".to_string());
    }
    // A host may drop a machine and build another at any time, so one that kept a timer would differ.
    if walk(&app, false)? != walk(&app, true)? {
        broken.push("a machine kept something between runs that changed what a later run did".to_string());
    }
    // Only a commit arms a timer, so a delivery of a name no commit armed is no fire, on a log with no commit or any.
    a_delivery_no_commit_armed_fires_nothing(&app, broken)?;
    wake_up_behind_pending_work(broken)
}

fn a_delivery_no_commit_armed_fires_nothing(app: &App, broken: &mut Vec<String>) -> Result<(), MachineError> {
    let mut machine = machine_of(app.clone());
    let mut seam = Seam {
        now_ms: STARTS_AT_MS,
        ..Seam::default()
    };
    let timer = DueTimer {
        name: "no_commit_armed_this".to_string(),
        deadline_ms: seam.now_ms,
        attempt: 0,
        payload: request("Expire", "a key no arming stored").to_bytes()?,
    };
    for log in ["no commit", "a commit"] {
        let before = seam.rows.clone();
        seam.heard.clear();
        machine.on_timer(&timer, &mut seam)?;
        if seam.rows != before || !seam.heard.is_empty() {
            broken.push(format!(
                "a delivery no commit armed, on a log with {log}, ran as a move: the seam heard {:?}",
                seam.heard
            ));
        }
        if log == "no commit" {
            run(&mut machine, &mut seam, "Hold")?;
        }
    }
    Ok(())
}

/// The machine's own wake-up behind pending work: set in the transaction of the commit that leaves the work, by no name
/// a declaration can have, so it is no timer of the IR's, and gone once its work has ended.
fn wake_up_behind_pending_work(broken: &mut Vec<String>) -> Result<(), MachineError> {
    let mut app = app();
    let later = FollowOn::Intent {
        action: name("Again"),
        on: Target::This,
        input: BTreeMap::new().into(),
    };
    app.actions.push(action("Promise", Sources::Absent, vec![to_status("Held")], vec![later]));
    let mut machine = machine_of(app);
    let mut seam = Seam {
        now_ms: STARTS_AT_MS,
        ..Seam::default()
    };
    let made = run(&mut machine, &mut seam, "Promise")?;
    let [Heard::Set { name: wake, deadline_ms, .. }] = made.heard.as_slice() else {
        broken.push(format!("a commit that left an intent set {:?}", made.heard));
        return Ok(());
    };
    if Name::parse(wake).is_ok() {
        broken.push(format!("the wake-up behind pending work goes by {wake}, which a declaration could name"));
    }
    if made.commit.as_ref().map(|commit| &commit.commit_time) != Some(&time_of(*deadline_ms)) {
        broken.push(format!("a commit's work is due from its commit, and its wake-up is due at {deadline_ms}"));
    }
    let due = DueTimer {
        name: wake.clone(),
        deadline_ms: *deadline_ms,
        attempt: 0,
        payload: Vec::new(),
    };
    seam.heard.clear();
    machine.on_timer(&due, &mut seam)?;
    let carried = seam.rows.get(&log_key(1)).map(|row| CommitRecord::from_row(row)).transpose()?;
    if !carried.is_some_and(|one| one.cause == CommitCause::Move(Cause::IntentDelivery) && one.caused_by == Some(0)) {
        broken.push("the wake-up ran no commit under its intent's cause".to_string());
    }
    let rows = seam.rows.len();
    machine.on_timer(&due, &mut seam)?;
    if !seam.heard.is_empty() || seam.rows.len() != rows {
        broken.push(format!("the wake-up outlived its work: the seam heard {:?} after it ended", seam.heard));
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    if let Err(why) = check(&mut broken) {
        broken.push(format!("the real machine could not go on: {why:?}"));
    }
    for line in &broken {
        println!("one-timer-kind: {line}");
    }
    if broken.is_empty() {
        println!("one-timer-kind: ok");
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
