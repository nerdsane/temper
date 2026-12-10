//! An unloaded actor's timer whose first wake fails is retried on the next scan and fires within one scan period
//! (S-WORK-03, B-10's `WAKE_SCAN_EVERY`, DST-FINDINGS 280).
//!
//! Under the seed's full faults (`Options::default()`), alarms are armed and judged on safety (no alarm fires twice).
//! Then the faults stop (`Sim::quiet`) so the liveness bound of one scan period can be judged cleanly: a fresh alarm is
//! armed on the node that is not the elected scanner, unloads after its idle period, and comes due. The scanner's first
//! due `wake/` listing takes `FIRST_LIST_DELAY_MS` (350 ms, as seen in finding 280's seed 156) and the first wake frame
//! is lost on a broken connection. With the next scan's listing answering without that delay, the retry must land on
//! that next scan and fire the alarm within `WAKE_SCAN_EVERY + RETRY_MARGIN_MS` (75 s, well under two scans).
//!
//! That bound is tighter than S-WORK-03's own, which asks only that a due timer fire once T has passed while a node
//! runs; it is B-10's one-scan lateness, kept here because it holds on 200 of 200 seeds (focus ruling, 23 Nov).
//!
//! check = "a_failed_first_wake_fires_within_one_scan"
//! covers = ["S-WORK-03"]
//! route = "dst"

use std::collections::{BTreeMap, BTreeSet};

use crate::{Ending, Entry};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::limits::WAKE_SCAN_EVERY;
use temper_ir::schema::InputSchema;
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::actor_name;
use temper_kernel::commit::{CommitRecord, MachineFrom, MoveReply, MoveRequest, MoveTable, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::{Event, Failure, Options, Request, Scenario, Schedule, Sim, Step, StoreKind, World};
use temper_step::TransitionTable;

mod a_child_s_held_call_holds_no_other_record;
mod siblings;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_failed_first_wake_fires_within_one_scan",
        run: a_failed_first_wake_fires_within_one_scan,
    },
    Entry {
        name: "each_record_s_timer_fires_beside_its_siblings",
        run: siblings::each_record_s_timer_fires_beside_its_siblings,
    },
    Entry {
        name: "a_child_s_held_call_holds_no_other_record",
        run: a_child_s_held_call_holds_no_other_record::run,
    },
];

/// Two nodes so the elected scanner sends wakes across the network to the actor's holder.
const NODES: [u64; 2] = [1, 2];
/// Larger than one scan period plus widest clock skew, so an actor woken early in its minute stays loaded until due.
const IDLE_MS: u64 = 70_000;
/// Long enough for the actor to unload well before its due minute begins.
const DUE_IN_MS: i128 = 180_000;
/// Steps run under the seed's full faults before the liveness tail.
const UNDER_STEPS: usize = 600;
/// How many alarms the faulted phase may arm.
const UNDER_ALARMS: usize = 4;
/// Latency held on the first due `wake/` listing (matching finding 280's 350 ms listing delay).
const FIRST_LIST_DELAY_MS: u64 = 350;
/// Margin past one scan period for clock skew and wake delivery, strictly below two scan periods.
const RETRY_MARGIN_MS: u64 = 15_000;
const TICK_MS: u64 = 1_000;
/// Long enough for any scanner record from the faulted phase to expire (60 s + 20 s renew + 4 s skew).
const SETTLE_SCANNER_TICKS: usize = 90;
const FIND_SCANNER_TICKS: usize = 90;
const ARM_ATTEMPTS: usize = 6;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this scenario's app is a name")
}

fn alarm_app() -> App {
    const STATUSES: [&str; 2] = ["Waiting", "Fired"];
    let status = |variant: &str| Expr::Variant {
        name: name(variant),
        payload: None,
    };
    let set_status = |variant: &str| {
        vec![Effect::Set {
            on: Target::This,
            field: name("status"),
            value: status(variant),
        }]
    };
    let actions = vec![
        Action {
            name: name("Arm"),
            record: name("Alarm"),
            sources: Sources::Absent,
            input: InputSchema { keys: vec![] },
            guard: vec![],
            effects: set_status("Waiting"),
            follow_ons: vec![FollowOn::ArmTimer {
                timer: name("due"),
                input: Default::default(),
            }],
            published: false,
            sentence: None,
        },
        Action {
            name: name("Fire"),
            record: name("Alarm"),
            sources: Sources::Statuses(vec![name("Waiting")]),
            input: InputSchema { keys: vec![] },
            guard: vec![],
            effects: set_status("Fired"),
            follow_ons: vec![],
            published: false,
            sentence: None,
        },
    ];
    App {
        records: vec![Record {
            name: name("Alarm"),
            fields: vec![Field {
                name: name("status"),
                ty: Type::Sum(STATUSES.iter().map(|s| (name(s), None)).collect()),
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
            status_sentences: Default::default(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![Statement {
                decision: Decision::Permit,
                who: Who::Caller(CallerKind::AgentForPerson),
                what: What::Moves {
                    record: RecordRef(name("Alarm")),
                    actions: actions.iter().map(|a| ActionRef(a.name.clone())).collect(),
                },
                condition: None,
            }],
        },
        actions,
        rules: vec![],
        timers: vec![Timer {
            name: name("due"),
            record: name("Alarm"),
            when: TimerWhen::Wait {
                after: Expr::Literal(Value::Milliseconds(Int::from_i128(DUE_IN_MS))),
            },
            fires: name("Fire"),
        }],
        imports: vec![],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

#[derive(Debug)]
struct AlarmFixture;
impl MoveTable for AlarmFixture {
    fn table() -> TransitionTable {
        TransitionTable::new(alarm_app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-alarm-rewake".to_owned(),
            control_position: 1,
        }
    }
}
type AlarmMachine = MachineFrom<AlarmFixture>;

fn arm_move(record: &str, key: &str) -> Vec<u8> {
    MoveRequest {
        set: name("Alarm"),
        action: name("Arm"),
        record: OpaqueId::new(record.to_owned()),
        input: vec![],
        principal: Principal::verified(
            CallerKind::AgentForPerson,
            OpaqueId::new("agent-1".to_owned()),
            Some(OpaqueId::new("person-1".to_owned())),
        ),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    }
    .to_bytes()
    .expect("an alarm request encodes")
}

fn alarm_actor(record: &str) -> String {
    actor_name(&name("Alarm"), record)
}

#[derive(Default)]
struct Watch {
    next_under: usize,
    target_actor: String,
    replies: BTreeMap<u64, Vec<u8>>,
    unloaded_target: bool,
    first_wake: Option<(u64, u64)>,
    fired_actors: BTreeSet<String>,
    fired_target: bool,
}

impl Scenario for Watch {
    fn next_request(&mut self, _rng: &mut Schedule) -> Option<Request> {
        if self.next_under >= UNDER_ALARMS {
            return None;
        }
        let id = format!("under-{}", self.next_under);
        self.next_under += 1;
        Some(Request {
            actor: alarm_actor(&id),
            body: arm_move(&id, &format!("arm-{id}")),
        })
    }

    fn heard(&mut self, event: &Event, _world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { call, reply, .. } => {
                self.replies.insert(*call, reply.clone());
            }
            Event::Unloaded { actor, .. } if *actor == self.target_actor => {
                self.unloaded_target = true;
            }
            Event::WakeSent { from, to, actor, .. } if *actor == self.target_actor && self.first_wake.is_none() => {
                self.first_wake = Some((*from, *to));
            }
            Event::Committed { actor, made, .. } => {
                for (key, value) in made {
                    if !key.starts_with(LOG_PREFIX) {
                        continue;
                    }
                    let Ok(commit) = CommitRecord::from_row(value) else {
                        continue;
                    };
                    if commit.fired.as_ref().map(Name::as_str) == Some("due") {
                        if !self.fired_actors.insert(actor.clone()) {
                            return Err(format!("alarm {actor} fired its timer more than once"));
                        }
                        if *actor == self.target_actor {
                            self.fired_target = true;
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}

pub fn a_failed_first_wake_fires_within_one_scan(seed: u64) -> Ending {
    let options = Options {
        nodes: NODES.to_vec(),
        idle_ms: IDLE_MS,
        ..Options::default()
    };
    let mut watch = Watch {
        target_actor: alarm_actor("after-quiet"),
        ..Watch::default()
    };
    let judged = Sim::<AlarmMachine>::start(seed, options, &mut watch)
        .and_then(|mut sim| run_scenario(&mut sim, &mut watch, seed).map(|()| sim.trace_hash()));
    match judged {
        Ok(trace) => Ending::passed(trace),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

fn failed(sim: &Sim<AlarmMachine>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

/// One step of time in the quiet liveness tail, with both nodes' timers running and work settled.
fn pass_ms(sim: &mut Sim<AlarmMachine>, ms: u64, watch: &mut Watch) -> Result<(), Failure> {
    sim.pass(ms, &NODES, watch)
}

/// Drive work while holding back steps matching `hold`.
fn drive_holding(
    sim: &mut Sim<AlarmMachine>,
    watch: &mut Watch,
    allowed: impl Fn(&Step) -> bool,
) -> Result<(), Failure> {
    let _ = sim.drive(watch, allowed, |_| false)?;
    Ok(())
}

fn run_scenario(sim: &mut Sim<AlarmMachine>, watch: &mut Watch, seed: u64) -> Result<(), Failure> {
    // Phase 1: run under the seed's full faults, judging safety continuously.
    sim.run_for(UNDER_STEPS, watch)?;

    // Phase 2: faults stop and any residual wall-clock skew from Phase 1 is slewed back to zero in
    // sub-lease steps so nodes renew cleanly instead of expiring their own leases, allowing the 1-scan
    // retry bound after a failed first wake to be judged without cross-node clock-skew artifacts.
    sim.quiet(watch)?;
    let max_skew_step = i64::try_from((sim.lease_ms() / 4).max(1)).unwrap_or(500);
    let renew_wait_ms = (sim.lease_ms() / 2).max(TICK_MS);
    loop {
        let mut slewed = false;
        for node in NODES {
            let skew = sim.skew_ms(node);
            if skew != 0 {
                let delta = (-skew).clamp(-max_skew_step, max_skew_step);
                sim.apply(Step::SkewWall(node, delta), watch)?;
                slewed = true;
            }
        }
        if !slewed {
            break;
        }
        pass_ms(sim, renew_wait_ms, watch)?;
    }

    // Let any scanner record left over from the faulted phase expire and settle on one live scanner,
    // so the scanner does not change hands mid-test.
    for _ in 0..SETTLE_SCANNER_TICKS {
        pass_ms(sim, TICK_MS, watch)?;
    }

    // Find the elected scanner node by waiting for a `wake/` listing.
    let mut scanner = None;
    for _ in 0..FIND_SCANNER_TICKS {
        sim.apply(Step::Advance(TICK_MS), watch)?;
        for node in NODES {
            sim.apply(Step::Timer(node), watch)?;
        }
        if let Some(op) = sim
            .pending_store_ops()
            .into_iter()
            .find(|op| op.kind == StoreKind::List && op.key == "wake/")
        {
            scanner = Some(op.node);
            drive_holding(sim, watch, |_| true)?;
            break;
        }
        drive_holding(sim, watch, |_| true)?;
    }
    let Some(scanner) = scanner else {
        return Err(failed(
            sim,
            seed,
            "no scanner listed wake/ after the cluster healed: nothing tested".to_owned(),
        ));
    };
    let holder = if scanner == NODES[0] { NODES[1] } else { NODES[0] };

    // Arm the target alarm on `holder` (the non-scanner node).
    let target = watch.target_actor.clone();
    let body = arm_move("after-quiet", "arm-after-quiet");
    let mut armed = false;
    for _ in 0..ARM_ATTEMPTS {
        let call = sim.send(holder, &target, &body, watch)?;
        drive_holding(sim, watch, |_| true)?;
        if let Some(reply) = watch.replies.get(&call)
            && matches!(
                MoveReply::from_bytes(reply),
                Ok(MoveReply::Applied { .. } | MoveReply::Replayed { .. })
            )
        {
            armed = true;
            break;
        }
        pass_ms(sim, TICK_MS, watch)?;
    }
    if !armed {
        return Err(failed(
            sim,
            seed,
            format!("could not arm {target} on node {holder} once quiet: nothing tested"),
        ));
    }

    // Let `holder` unload the idle alarm before its due minute.
    let unload_ticks = usize::try_from((IDLE_MS + 15_000) / TICK_MS).unwrap_or(90);
    for _ in 0..unload_ticks {
        if watch.unloaded_target {
            break;
        }
        pass_ms(sim, TICK_MS, watch)?;
    }
    if !watch.unloaded_target {
        return Err(failed(
            sim,
            seed,
            format!("{target} did not unload before its timer came due: nothing tested"),
        ));
    }

    // Advance until the scanner's due listing wakes `target`. Hold each `wake/` listing for
    // `FIRST_LIST_DELAY_MS` (350 ms) before answering, then break the connection and lose the first wake.
    let due_ticks = usize::try_from((DUE_IN_MS as u64 + WAKE_SCAN_EVERY.value().0 + 30_000) / TICK_MS).unwrap_or(300);
    for _ in 0..due_ticks {
        sim.apply(Step::Advance(TICK_MS), watch)?;
        for node in NODES {
            sim.apply(Step::Timer(node), watch)?;
        }
        let lists: Vec<_> = sim
            .pending_store_ops()
            .into_iter()
            .filter(|op| op.kind == StoreKind::List && op.key == "wake/")
            .map(|op| op.id)
            .collect();
        if !lists.is_empty() {
            drive_holding(sim, watch, |step| {
                !matches!(step, Step::Apply(id) if lists.contains(id)) && !matches!(step, Step::NetCarry(_))
            })?;
            sim.apply(Step::Advance(FIRST_LIST_DELAY_MS), watch)?;
        }
        drive_holding(sim, watch, |step| !matches!(step, Step::NetCarry(_)))?;
        if let Some((from, to)) = watch.first_wake {
            let frames = sim.wake_frames();
            sim.apply(Step::NetBreak(from, to), watch)?;
            for frame in frames {
                sim.apply(Step::NetLose(frame), watch)?;
            }
            drive_holding(sim, watch, |_| true)?;
            break;
        }
        drive_holding(sim, watch, |_| true)?;
    }
    if watch.first_wake.is_none() {
        return Err(failed(
            sim,
            seed,
            format!("no wake left the scanner for unloaded {target}: nothing tested"),
        ));
    }

    // Align back to the 1 s tick grid so `sim.pass` (which steps in 1 s ticks) wakes the scanner
    // right at `s1 + WAKE_SCAN_EVERY` (as production's `next_wakeup_ms()` does), rather than 350 ms late.
    sim.apply(Step::Advance(TICK_MS - FIRST_LIST_DELAY_MS), watch)?;

    // Now the next scan answers without the extra 350 ms delay. The failed first wake must retry on
    // that next scan and fire within one scan period plus margin (well under two scans).
    let retry_bound_ms = WAKE_SCAN_EVERY.value().0 + RETRY_MARGIN_MS;
    let retry_ticks = usize::try_from(retry_bound_ms / TICK_MS).unwrap_or(75);
    for _ in 0..retry_ticks {
        if watch.fired_target {
            return Ok(());
        }
        pass_ms(sim, TICK_MS, watch)?;
    }
    if watch.fired_target {
        return Ok(());
    }
    Err(failed(
        sim,
        seed,
        format!(
            "unloaded alarm {target} whose first wake failed did not fire within one scan ({retry_bound_ms} ms; \
             WAKE_SCAN_EVERY={} ms)",
            WAKE_SCAN_EVERY.value().0
        ),
    ))
}
