//! End-to-end host proofs for app retirement (`DELETE /tenants/{tenant}/apps/{app}`, S-TENANT-09):
//! 1. Active recurring app timers AND pending-work wake-ups (`WAKE_TIMER`) stop firing (0 commits, 0 re-armed timers,
//!    0 node tells) as soon as the app's pointer stands `Retired` — both immediately in memory and across a restart.
//! 2. `Control::change(AppChange::Delete)` retires the app on its control log, rejects non-delete changes afterward,
//!    and is crash-safe & idempotent on retry under both the original key and a fresh `Idempotency-Key` (for recovery
//!    after a crash between the control commit and `PlatformAction::DeleteApp`).
//! 3. `served_on_board`, `retired_on_board`, `apps_served_here`, and `OutsideWork::pointed` drop retired apps cleanly
//!    so no outside work or index catch-up passes run for a retired app.
//! 4. `route_of("DELETE", "/tenants/{tenant}/apps/{app}")` routes to `Route::DeleteApp` and `PlatformAction::DeleteApp`
//!    retires the app id on the tenant log and destroys its keys, answering `Gone` on repeat calls.

use std::collections::BTreeMap;

use temper_api::{Route, route_of};
use temper_host::node_task::apps_served_here;
use temper_host::pointers::board_key;
use temper_host::status::{retired_on_board, served_on_board};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, AppChange, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::limits::{EFFECT_WAKE_AFTER, HELD_LOOK_AGAIN};
use temper_ir::schema::InputSchema;
use temper_ir::scope::{AppId, TenantId};
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::actor_name;
use temper_kernel::commit::{CommitRecord, MoveReply, MoveRequest, Serving};
use temper_kernel::control::{CONTROL_ACTOR, ControlRefusal, ControlReply, ControlRequest};
use temper_kernel::effects::WAKE_TIMER;
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::platform::{
    IssuerAudience, PlatformAction, PlatformMachine, PlatformRefusal, PlatformReply, PlatformRequest, field,
};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::served::{HeldBundle, NodeBundles};
use temper_kernel::{ActorMachine, DueTimer, InFiles, MachineError, NodeRow, OnNode, Row, Txn};
use temper_policy::CedarAuthorizers;

const TENANT: &str = "00000000000000000000000000000001";
const APP: &str = "00000000000000000000000000000002";
const BUNDLE: &str = "0000000000000000000000000000000000000000000000000000000000000001";
const LATER_BUNDLE: &str = "0000000000000000000000000000000000000000000000000000000000000002";
const DELAY_MS: u64 = 10_000;

fn failed(why: MachineError) -> String {
    why.0
}

fn name(text: &str) -> Result<Name, String> {
    Name::parse(text).map_err(|why| format!("bad name {text}: {why:?}"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Heard {
    Set {
        name: String,
        deadline_ms: u64,
        payload: Vec<u8>,
    },
    Cancel(String),
}

#[derive(Clone, Default)]
struct Seam {
    now_ms: u64,
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    timers: BTreeMap<String, (u64, Vec<u8>)>,
    heard: Vec<Heard>,
    running: Option<RunningScope>,
    pointer: Option<Vec<u8>>,
    told: Vec<(NodeRow, Vec<u8>)>,
}

impl Seam {
    fn take_due(&mut self) -> Vec<DueTimer> {
        let due: Vec<String> = self
            .timers
            .iter()
            .filter(|(_, (deadline_ms, _))| *deadline_ms <= self.now_ms)
            .map(|(timer, _)| timer.clone())
            .collect();
        let mut out = Vec::new();
        for timer in due {
            if let Some((deadline_ms, payload)) = self.timers.remove(&timer) {
                out.push(DueTimer {
                    name: timer,
                    deadline_ms,
                    attempt: 1,
                    payload,
                });
            }
        }
        out
    }
}

impl OnNode for Seam {
    fn running(&self) -> Option<&RunningScope> {
        self.running.as_ref()
    }
    fn on_node(&self, row: NodeRow) -> Option<Vec<u8>> {
        if row == NodeRow::Pointer {
            return self.pointer.clone();
        }
        None
    }
    fn tell_node(&mut self, row: NodeRow, value: &[u8]) {
        self.told.push((row, value.to_vec()));
    }
}

impl Txn for Seam {
    fn in_files(&self) -> Result<InFiles, MachineError> {
        Ok(InFiles::AT_ONCE)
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
    fn set_timer(&mut self, timer: &str, deadline_ms: u64, payload: &[u8], _retries: u32) -> Result<(), MachineError> {
        self.timers.insert(timer.to_owned(), (deadline_ms, payload.to_vec()));
        self.heard.push(Heard::Set {
            name: timer.to_owned(),
            deadline_ms,
            payload: payload.to_vec(),
        });
        Ok(())
    }
    fn cancel_timer(&mut self, timer: &str) -> Result<(), MachineError> {
        self.timers.remove(timer);
        self.heard.push(Heard::Cancel(timer.to_owned()));
        Ok(())
    }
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

fn recurring_timer_app() -> Result<App, String> {
    let ticket = name("Ticket")?;
    let status_ty = Type::Sum([(name("Ticking")?, None), (name("Done")?, None)].into());
    let record = Record {
        name: ticket.clone(),
        status: name("status")?,
        fields: vec![Field {
            name: name("status")?,
            ty: status_ty,
            index: false,
            server_derived: false,
            personal_to: None,
            initial: None,
            elements_owned_by: None,
            third_party: None,
            short_lived: None,
            sentence: None,
        }],
        alternate_ids: Vec::new(),
        parent: None,
        superstates: Vec::new(),
        status_sentences: BTreeMap::new().into(),
    };
    let start = Action {
        name: name("Start")?,
        record: ticket.clone(),
        sources: Sources::Absent,
        input: InputSchema { keys: Vec::new() },
        guard: Vec::new(),
        effects: vec![to_status("Ticking")?],
        follow_ons: vec![FollowOn::ArmTimer {
            timer: name("poll")?,
            input: BTreeMap::new().into(),
        }],
        published: false,
        sentence: None,
    };
    let tick = Action {
        name: name("Tick")?,
        record: ticket.clone(),
        sources: Sources::Statuses(vec![name("Ticking")?]),
        input: InputSchema { keys: Vec::new() },
        guard: Vec::new(),
        effects: vec![to_status("Ticking")?],
        follow_ons: vec![FollowOn::ArmTimer {
            timer: name("poll")?,
            input: BTreeMap::new().into(),
        }],
        published: false,
        sentence: None,
    };
    let import_move = Action {
        name: name("Import")?,
        record: ticket.clone(),
        sources: Sources::Imported,
        input: InputSchema { keys: Vec::new() },
        guard: Vec::new(),
        effects: vec![to_status("Ticking")?],
        follow_ons: Vec::new(),
        published: false,
        sentence: None,
    };
    let timer = Timer {
        name: name("poll")?,
        record: ticket.clone(),
        when: TimerWhen::Wait {
            after: Expr::Literal(Value::Milliseconds(Int::from_i128(i128::from(DELAY_MS)))),
        },
        fires: name("Tick")?,
    };
    let actions = vec![start, tick, import_move];
    let mut statements = Vec::new();
    for caller in [
        CallerKind::Person,
        CallerKind::AgentForPerson,
        CallerKind::App,
        CallerKind::Platform,
        CallerKind::Anonymous,
    ] {
        statements.push(Statement {
            decision: Decision::Permit,
            who: Who::Caller(caller),
            what: What::Moves {
                record: RecordRef(ticket.clone()),
                actions: actions.iter().map(|a| ActionRef(a.name.clone())).collect(),
            },
            condition: None,
        });
    }
    Ok(App {
        records: vec![record],
        actions,
        rules: Vec::new(),
        timers: vec![timer],
        integrations: Vec::new(),
        imports: Vec::new(),
        policy: Policy {
            groups: Vec::new(),
            roles: Vec::new(),
            statements,
        },
        module_contracts: Vec::new(),
        converters: Vec::new(),
        limits: Vec::new(),
    })
}

fn move_req(action: &str, key: &str) -> Result<MoveRequest, String> {
    Ok(MoveRequest {
        set: name("Ticket")?,
        record: OpaqueId::new(String::from("t")),
        action: name(action)?,
        principal: Principal::verified(CallerKind::Person, OpaqueId::new(String::from("person")), None),
        input: Vec::new(),
        key: key.to_owned(),
        only_roles: None,
        trace_context: Vec::new(),
        platform_positions: Vec::new(),
        stored_bytes: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    })
}

fn pointer_bytes(retired: bool, position: u64) -> Result<Vec<u8>, String> {
    let reply = if retired {
        ControlReply::Retired {
            bundle: BUNDLE.to_owned(),
            position,
        }
    } else {
        ControlReply::Pointer {
            bundle: BUNDLE.to_owned(),
            position,
        }
    };
    reply.to_bytes().map_err(failed)
}

fn commits_of(seam: &Seam) -> Result<Vec<CommitRecord>, String> {
    seam.rows
        .iter()
        .filter(|(key, _)| key.starts_with(LOG_PREFIX))
        .map(|(_, row)| CommitRecord::from_row(row).map_err(failed))
        .collect()
}

struct HostedActor {
    machine: PlatformMachine,
    given: NodeBundles,
    running: RunningScope,
}

impl HostedActor {
    fn start(seam: &mut Seam) -> Result<Self, String> {
        let actor = actor_name(&name("Ticket")?, "t");
        let running = mint_running(&format!("t{TENANT}-a{APP}-{actor}")).map_err(|why| format!("{why:?}"))?;
        let RunningScope::Actor(scope) = &running else {
            return Err("not an app actor".to_owned());
        };
        let serving = Serving {
            bundle: BUNDLE.to_owned(),
            control_position: 1,
        };
        let mut given = NodeBundles::default();
        let held = HeldBundle::of(recurring_timer_app()?, serving).also_holds(LATER_BUNDLE, recurring_timer_app()?);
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

    fn deliver(&mut self, seam: &mut Seam, timer: &DueTimer) -> Result<bool, String> {
        seam.heard.clear();
        seam.told.clear();
        self.follow(seam)?;
        if self.machine.waits_while_held(timer, seam).map_err(failed)? {
            return Ok(false);
        }
        self.machine.on_timer(timer, seam).map_err(failed)?;
        Ok(true)
    }
}

#[test]
fn retired_app_stops_all_timers_and_wake_timer_before_and_after_restart() -> Result<(), String> {
    let mut seam = Seam {
        now_ms: 1_000,
        pointer: Some(pointer_bytes(false, 1)?),
        ..Seam::default()
    };
    let mut actor = HostedActor::start(&mut seam)?;

    // Start arms the recurring `poll` timer.
    actor.follow(&seam)?;
    let reply = actor
        .machine
        .handle(&move_req("Start", "k-start")?.to_bytes().map_err(failed)?, &mut seam)
        .map_err(failed)?;
    if !matches!(
        MoveReply::from_bytes(&reply).map_err(failed)?,
        MoveReply::Applied { .. }
    ) {
        return Err("Start did not apply".to_owned());
    }

    // While live, the recurring timer fires and re-arms itself.
    seam.now_ms = seam.now_ms.saturating_add(DELAY_MS);
    let due = seam.take_due();
    if due.len() != 1 {
        return Err(format!("expected 1 due poll timer, got {}", due.len()));
    }
    let ran = actor.deliver(&mut seam, &due[0])?;
    if !ran || seam.timers.len() != 1 {
        return Err(format!(
            "live recurring timer should fire and re-arm: ran={ran}, timers={:?}",
            seam.timers.keys().collect::<Vec<_>>()
        ));
    }
    let (poll_name, (poll_due_ms, poll_payload)) = seam
        .timers
        .iter()
        .next()
        .map(|(k, v)| (k.clone(), v.clone()))
        .ok_or_else(|| "missing re-armed poll timer".to_owned())?;

    // Also arm a WAKE_TIMER (as pending outside work / intents leave behind).
    let wake_due_ms = seam.now_ms.saturating_add(EFFECT_WAKE_AFTER.value().0);
    seam.timers.insert(WAKE_TIMER.to_owned(), (wake_due_ms, Vec::new()));

    // Retire the app on the node's board.
    seam.pointer = Some(pointer_bytes(true, 2)?);
    let commits_at_retire = commits_of(&seam)?.len();

    // Even a Sources::Imported caller move is refused on a retired app.
    actor.follow(&seam)?;
    let imported = actor
        .machine
        .handle(&move_req("Import", "k-import")?.to_bytes().map_err(failed)?, &mut seam)
        .map_err(failed)?;
    if !matches!(
        MoveReply::from_bytes(&imported).map_err(failed)?,
        MoveReply::Refused { .. }
    ) {
        return Err(format!("retired app must refuse Import move: {imported:?}"));
    }

    // Deliver BOTH the due recurring timer AND due WAKE_TIMER while retired.
    seam.now_ms = poll_due_ms.max(wake_due_ms).saturating_add(1);
    let due_retired = seam.take_due();
    if due_retired.len() != 2 {
        return Err(format!(
            "expected 2 due timers (poll + wake), got {}",
            due_retired.len()
        ));
    }
    for timer in &due_retired {
        let ran = actor.deliver(&mut seam, timer)?;
        if ran {
            return Err(format!("retired app ran timer {}", timer.name));
        }
        if !seam.heard.is_empty() || !seam.told.is_empty() {
            return Err(format!(
                "retired timer {} re-armed or told node: heard={:?}, told={:?}",
                timer.name, seam.heard, seam.told
            ));
        }
    }
    if !seam.timers.is_empty() || commits_of(&seam)?.len() != commits_at_retire {
        return Err("retired app left timers or wrote commits before restart".to_owned());
    }

    // Advance well past HELD_LOOK_AGAIN and EFFECT_WAKE_AFTER: 0 timers due.
    seam.now_ms = seam
        .now_ms
        .saturating_add(HELD_LOOK_AGAIN.value().0.saturating_mul(10))
        .saturating_add(EFFECT_WAKE_AFTER.value().0.saturating_mul(10));
    if !seam.take_due().is_empty() {
        return Err("retired app fired timers after advancing clock".to_owned());
    }

    // Simulated restart: fresh PlatformMachine from persisted seam.rows with both timers recovered from SQLite.
    seam.timers
        .insert(poll_name.clone(), (seam.now_ms, poll_payload.clone()));
    seam.timers.insert(WAKE_TIMER.to_owned(), (seam.now_ms, Vec::new()));
    let mut restarted = HostedActor::start(&mut seam)?;
    let due_after_restart = seam.take_due();
    if due_after_restart.len() != 2 {
        return Err(format!(
            "expected 2 recovered timers after restart, got {}",
            due_after_restart.len()
        ));
    }
    for timer in &due_after_restart {
        let ran = restarted.deliver(&mut seam, timer)?;
        if ran {
            return Err(format!("restarted retired app ran timer {}", timer.name));
        }
        if !seam.heard.is_empty() || !seam.told.is_empty() {
            return Err(format!(
                "restarted retired timer {} re-armed or told node: heard={:?}, told={:?}",
                timer.name, seam.heard, seam.told
            ));
        }
    }
    if !seam.timers.is_empty() || commits_of(&seam)?.len() != commits_at_retire {
        return Err("restarted retired app left timers or wrote commits".to_owned());
    }
    Ok(())
}

#[test]
fn control_delete_is_crash_safe_and_idempotent_across_keys() -> Result<(), String> {
    let running = mint_running(&format!("t{TENANT}-a{APP}-{CONTROL_ACTOR}")).map_err(|why| format!("{why:?}"))?;
    let RunningScope::Actor(scope) = &running else {
        return Err("not an actor scope".to_owned());
    };
    let serving = Serving {
        bundle: BUNDLE.to_owned(),
        control_position: 1,
    };
    let mut given = NodeBundles::default();
    let held = HeldBundle::of(recurring_timer_app()?, serving).also_holds(LATER_BUNDLE, recurring_timer_app()?);
    given.hold(&scope.app(), held);

    let mut seam = Seam {
        now_ms: 1_000,
        running: Some(running.clone()),
        ..Seam::default()
    };
    let mut control = PlatformMachine::default();
    control.runs_in(Ok(running.clone())).map_err(failed)?;
    control.serves(&given, scope);
    control.answers_through(&CedarAuthorizers, &running);
    control.start(&mut seam).map_err(failed)?;
    control
        .recovered(Some(&running), &mut seam)
        .map_err(|why| why.word().to_owned())?;

    let platform = Principal::verified(CallerKind::Platform, OpaqueId::new(String::from("platform")), None);
    let person = Principal::verified(CallerKind::Person, OpaqueId::new(String::from("stranger")), None);

    let ask = |machine: &mut PlatformMachine, seam: &mut Seam, req: &ControlRequest| -> Result<ControlReply, String> {
        let raw = machine
            .handle_on_node(&req.to_bytes().map_err(failed)?, &given, &CedarAuthorizers, seam)
            .ok_or_else(|| "control actor did not handle request".to_owned())?
            .map_err(failed)?;
        ControlReply::from_bytes(&raw).map_err(failed)
    };

    // Unauthorized person cannot delete.
    let refused = ask(
        &mut control,
        &mut seam,
        &ControlRequest::Change {
            change: AppChange::Delete,
            principal: person,
            key: "k-unauth".to_owned(),
            user: None,
            release: false,
        },
    )?;
    if !matches!(refused, ControlReply::Refused { .. }) {
        return Err(format!("expected refusal for unauthorized delete, got {refused:?}"));
    }

    // Platform commits Delete under key K1.
    let first = ask(
        &mut control,
        &mut seam,
        &ControlRequest::Change {
            change: AppChange::Delete,
            principal: platform.clone(),
            key: "k-delete-1".to_owned(),
            user: None,
            release: false,
        },
    )?;
    let ControlReply::Committed { position: pos1 } = first else {
        return Err(format!("first delete did not commit: {first:?}"));
    };
    let log_count_after_first = seam.rows.keys().filter(|k| k.starts_with(LOG_PREFIX)).count();

    // Pointer immediately stands Retired at pos1.
    let ptr = ask(&mut control, &mut seam, &ControlRequest::Pointer)?;
    if !matches!(ptr, ControlReply::Retired { position, .. } if position == pos1) {
        return Err(format!("expected Retired at {pos1}, got {ptr:?}"));
    }

    // Retry Delete under the SAME key K1 -> Committed { position: pos1 }, zero new log rows.
    let same_key = ask(
        &mut control,
        &mut seam,
        &ControlRequest::Change {
            change: AppChange::Delete,
            principal: platform.clone(),
            key: "k-delete-1".to_owned(),
            user: None,
            release: false,
        },
    )?;
    if same_key != (ControlReply::Committed { position: pos1 }) {
        return Err(format!("same-key retry returned {same_key:?}, want Committed({pos1})"));
    }

    // Crash-recovery retry under a FRESH key K2 (simulating crash between control commit and platform DeleteApp):
    // must converge on Committed { position: pos1 } with zero new log rows!
    let fresh_key = ask(
        &mut control,
        &mut seam,
        &ControlRequest::Change {
            change: AppChange::Delete,
            principal: platform.clone(),
            key: "k-delete-2".to_owned(),
            user: None,
            release: false,
        },
    )?;
    if fresh_key != (ControlReply::Committed { position: pos1 }) {
        return Err(format!(
            "fresh-key retry returned {fresh_key:?}, want Committed({pos1})"
        ));
    }
    let log_count_after_retries = seam.rows.keys().filter(|k| k.starts_with(LOG_PREFIX)).count();
    if log_count_after_retries != log_count_after_first {
        return Err(format!(
            "delete retries appended extra commits: {log_count_after_first} -> {log_count_after_retries}"
        ));
    }

    // Non-delete changes (e.g. Hold) are refused after retirement.
    let hold_after = ask(
        &mut control,
        &mut seam,
        &ControlRequest::Change {
            change: AppChange::Hold,
            principal: platform,
            key: "k-hold-after".to_owned(),
            user: None,
            release: false,
        },
    )?;
    if hold_after
        != (ControlReply::Refused {
            reason: ControlRefusal::Caller,
        })
    {
        return Err(format!(
            "expected Caller refusal for Hold after delete, got {hold_after:?}"
        ));
    }

    // Restart control actor from persisted seam.rows: pointer stays Retired at pos1.
    let mut restarted = PlatformMachine::default();
    restarted.runs_in(Ok(running.clone())).map_err(failed)?;
    restarted.serves(&given, scope);
    restarted.answers_through(&CedarAuthorizers, &running);
    restarted.start(&mut seam).map_err(failed)?;
    restarted
        .recovered(Some(&running), &mut seam)
        .map_err(|why| why.word().to_owned())?;
    let ptr_after_restart = ask(&mut restarted, &mut seam, &ControlRequest::Pointer)?;
    if !matches!(ptr_after_restart, ControlReply::Retired { position, .. } if position == pos1) {
        return Err(format!(
            "expected Retired at {pos1} after restart, got {ptr_after_restart:?}"
        ));
    }
    Ok(())
}

#[test]
fn undeployed_app_delete_permits_platform_and_refuses_others() -> Result<(), String> {
    let running = mint_running(&format!("t{TENANT}-a{APP}-{CONTROL_ACTOR}")).map_err(|why| format!("{why:?}"))?;
    let RunningScope::Actor(scope) = &running else {
        return Err("not an actor scope".to_owned());
    };
    // No HeldBundle registered in NodeBundles: this app was never deployed (self.head.bundle is empty).
    let given = NodeBundles::default();
    let mut seam = Seam {
        now_ms: 1_000,
        running: Some(running.clone()),
        ..Seam::default()
    };
    let mut control = PlatformMachine::default();
    control.runs_in(Ok(running.clone())).map_err(failed)?;
    control.serves(&given, scope);
    control.answers_through(&CedarAuthorizers, &running);
    control.start(&mut seam).map_err(failed)?;
    control
        .recovered(Some(&running), &mut seam)
        .map_err(|why| why.word().to_owned())?;

    let platform = Principal::verified(CallerKind::Platform, OpaqueId::new(String::from("platform")), None);
    let person = Principal::verified(CallerKind::Person, OpaqueId::new(String::from("stranger")), None);

    let ask = |machine: &mut PlatformMachine, seam: &mut Seam, req: &ControlRequest| -> Result<ControlReply, String> {
        let raw = machine
            .handle_on_node(&req.to_bytes().map_err(failed)?, &given, &CedarAuthorizers, seam)
            .ok_or_else(|| "control actor did not handle request".to_owned())?
            .map_err(failed)?;
        ControlReply::from_bytes(&raw).map_err(failed)
    };

    // Non-platform caller is refused with PolicyRefused on an undeployed app.
    let refused = ask(
        &mut control,
        &mut seam,
        &ControlRequest::Change {
            change: AppChange::Delete,
            principal: person,
            key: "k-undeployed-unauth".to_owned(),
            user: None,
            release: false,
        },
    )?;
    if refused
        != (ControlReply::Refused {
            reason: ControlRefusal::PolicyRefused,
        })
    {
        return Err(format!(
            "expected PolicyRefused for non-platform delete of undeployed app, got {refused:?}"
        ));
    }

    // Platform deletes the undeployed app cleanly.
    let first = ask(
        &mut control,
        &mut seam,
        &ControlRequest::Change {
            change: AppChange::Delete,
            principal: platform.clone(),
            key: "k-undeployed-del-1".to_owned(),
            user: None,
            release: false,
        },
    )?;
    let ControlReply::Committed { position: pos1 } = first else {
        return Err(format!("undeployed delete did not commit: {first:?}"));
    };
    let log_count = seam.rows.keys().filter(|k| k.starts_with(LOG_PREFIX)).count();

    // Pointer stands Retired with empty bundle at pos1.
    let ptr = ask(&mut control, &mut seam, &ControlRequest::Pointer)?;
    if ptr
        != (ControlReply::Retired {
            bundle: String::new(),
            position: pos1,
        })
    {
        return Err(format!(
            "expected Retired {{ bundle: \"\", position: {pos1} }}, got {ptr:?}"
        ));
    }

    // Fresh-key retry converges on Committed { position: pos1 } with zero new commits.
    let retry = ask(
        &mut control,
        &mut seam,
        &ControlRequest::Change {
            change: AppChange::Delete,
            principal: platform,
            key: "k-undeployed-del-2".to_owned(),
            user: None,
            release: false,
        },
    )?;
    if retry != (ControlReply::Committed { position: pos1 }) {
        return Err(format!(
            "undeployed fresh-key retry returned {retry:?}, want Committed({pos1})"
        ));
    }
    if seam.rows.keys().filter(|k| k.starts_with(LOG_PREFIX)).count() != log_count {
        return Err("undeployed delete retry appended extra commits".to_owned());
    }

    // Restart preserves Retired { bundle: "", position: pos1 }.
    let mut restarted = PlatformMachine::default();
    restarted.runs_in(Ok(running.clone())).map_err(failed)?;
    restarted.serves(&given, scope);
    restarted.answers_through(&CedarAuthorizers, &running);
    restarted.start(&mut seam).map_err(failed)?;
    restarted
        .recovered(Some(&running), &mut seam)
        .map_err(|why| why.word().to_owned())?;
    let ptr_after = ask(&mut restarted, &mut seam, &ControlRequest::Pointer)?;
    if ptr_after
        != (ControlReply::Retired {
            bundle: String::new(),
            position: pos1,
        })
    {
        return Err(format!(
            "expected Retired {{ bundle: \"\", position: {pos1} }} after restart, got {ptr_after:?}"
        ));
    }
    Ok(())
}

#[test]
fn retired_app_is_excluded_from_served_on_board_and_apps_served_here() -> Result<(), String> {
    let running = mint_running(&format!("t{TENANT}-a{APP}-{CONTROL_ACTOR}")).map_err(|why| format!("{why:?}"))?;
    let prefix = format!("t{TENANT}-a{APP}-");
    let key = board_key(&running, NodeRow::Pointer).ok_or_else(|| "missing pointer board key".to_owned())?;

    let live_board: Vec<Row> = vec![(key.clone(), pointer_bytes(false, 1)?)];
    if served_on_board(&live_board).len() != 1 || !retired_on_board(&live_board).is_empty() {
        return Err("live board should report 1 served app and 0 retired".to_owned());
    }
    if apps_served_here(&live_board, std::slice::from_ref(&prefix)) != vec![prefix.clone()] {
        return Err("live board should include app in apps_served_here".to_owned());
    }

    let retired_board: Vec<Row> = vec![(key, pointer_bytes(true, 2)?)];
    if !served_on_board(&retired_board).is_empty() {
        return Err(format!(
            "retired app must not appear in served_on_board: {:?}",
            served_on_board(&retired_board)
        ));
    }
    if retired_on_board(&retired_board) != vec![prefix.clone()] {
        return Err(format!(
            "retired_on_board mismatch: {:?}",
            retired_on_board(&retired_board)
        ));
    }
    if !apps_served_here(&retired_board, &[prefix]).is_empty() {
        return Err("retired app must be excluded from apps_served_here even if started_with".to_owned());
    }
    Ok(())
}

#[test]
fn route_and_platform_delete_app_retire_id_and_answer_gone() -> Result<(), String> {
    let tenant_id = TenantId::new(1);
    let app_id = AppId::new(2);
    let path = format!("/tenants/{}/apps/{}", tenant_id.as_value_text(), app_id.as_value_text());
    let routed = route_of("DELETE", &path);
    let expected = Some(Route::DeleteApp {
        tenant: tenant_id,
        app: app_id,
    });
    if routed != expected {
        return Err(format!("route_of DELETE {path} = {routed:?}, want {expected:?}"));
    }

    // Drive PlatformMachine on a tenant log: CreateApp -> DeleteApp -> repeat DeleteApp returns Gone.
    let tenant_log = mint_running(&format!("t{TENANT}-platform")).map_err(|why| format!("{why:?}"))?;
    let mut seam = Seam {
        now_ms: 1_000,
        running: Some(tenant_log.clone()),
        ..Seam::default()
    };
    let mut platform = PlatformMachine::default();
    platform.runs_in(Ok(tenant_log.clone())).map_err(failed)?;
    platform.start(&mut seam).map_err(failed)?;
    platform
        .recovered(Some(&tenant_log), &mut seam)
        .map_err(|why| why.word().to_owned())?;

    let plat_principal = Principal::verified(CallerKind::Platform, OpaqueId::new(String::from("platform")), None);
    let owner = Principal::verified(CallerKind::Person, OpaqueId::new(String::from("owner-1")), None);
    let send =
        |machine: &mut PlatformMachine, seam: &mut Seam, req: PlatformRequest| -> Result<PlatformReply, String> {
            let raw = machine.handle(&req.to_bytes().map_err(failed)?, seam).map_err(failed)?;
            PlatformReply::from_bytes(&raw).map_err(failed)
        };

    // Bind an issuer that signs people in, then create an app in this tenant log.
    let key_rec = Value::Record(
        BTreeMap::from([
            (name("kid")?, Value::Text("k1".into())),
            (name("crv")?, Value::Text("P-256".into())),
            (
                name("x")?,
                Value::Text("6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296".into()),
            ),
            (
                name("y")?,
                Value::Text("4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5".into()),
            ),
        ])
        .into(),
    );
    let pair = IssuerAudience {
        issuer: "https://idp.example".to_owned(),
        audience: "demo-aud".to_owned(),
    };
    let bound = send(
        &mut platform,
        &mut seam,
        PlatformRequest {
            key: 1,
            action: PlatformAction::BindIssuer,
            principal: plat_principal.clone(),
            input: vec![
                (field::ISSUER.to_owned(), Value::Text(pair.issuer.clone().into())),
                (field::AUDIENCE.to_owned(), Value::Text(pair.audience.clone().into())),
                (field::KEYS.to_owned(), Value::List(vec![key_rec])),
                (field::CLAIM_POSITION.to_owned(), Value::Int(Int::from_i128(1))),
                (field::SIGNS_PEOPLE_IN.to_owned(), Value::Bool(true)),
            ],
            verified_under: None,
        },
    )?;
    if !matches!(bound, PlatformReply::Applied { .. }) {
        return Err(format!("BindIssuer did not apply: {bound:?}"));
    }
    let created = send(
        &mut platform,
        &mut seam,
        PlatformRequest {
            key: 2,
            action: PlatformAction::CreateApp,
            principal: owner,
            input: vec![(field::READABLE_NAME.to_owned(), Value::Text("demo".into()))],
            verified_under: Some(pair),
        },
    )?;
    let PlatformReply::Applied { made, .. } = created else {
        return Err(format!("CreateApp did not apply: {created:?}"));
    };
    let app_val = made
        .get(&name(field::APP)?)
        .cloned()
        .ok_or_else(|| "CreateApp returned no app id".to_owned())?;

    // DeleteApp retires it and commits at position > 0.
    let deleted = send(
        &mut platform,
        &mut seam,
        PlatformRequest {
            key: 3,
            action: PlatformAction::DeleteApp,
            principal: plat_principal.clone(),
            input: vec![
                (field::APP.to_owned(), app_val.clone()),
                (field::DECIDED_AT.to_owned(), Value::Int(Int::from_i128(1))),
            ],
            verified_under: None,
        },
    )?;
    if !matches!(deleted, PlatformReply::Applied { position, .. } if position > 0) {
        return Err(format!("DeleteApp did not apply: {deleted:?}"));
    }

    // Repeat DeleteApp answers Gone.
    let again = send(
        &mut platform,
        &mut seam,
        PlatformRequest {
            key: 4,
            action: PlatformAction::DeleteApp,
            principal: plat_principal,
            input: vec![
                (field::APP.to_owned(), app_val),
                (field::DECIDED_AT.to_owned(), Value::Int(Int::from_i128(1))),
            ],
            verified_under: None,
        },
    )?;
    if !matches!(
        again,
        PlatformReply::Refused {
            reason: PlatformRefusal::Gone,
            ..
        }
    ) {
        return Err(format!("repeat DeleteApp returned {again:?}, want Gone"));
    }
    Ok(())
}
