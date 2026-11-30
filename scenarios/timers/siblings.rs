//! Each record arms its own timer (S-WORK-01: "fire action A on record R at time T"), so records of one actor that
//! arm a timer of the same name each have it fire. Four bells of one tower, a child type whose actor is its tower's
//! (S-COMMIT-04), are armed one after another, a second apart, each with the bell's `toll`. Once the faults stop
//! (`Sim::quiet`), the run passes the time until every toll is due and holds the run to each bell's `toll` firing
//! once, on that bell, in the order they were armed. An actor that keeps its armings by timer name alone keeps only the
//! last bell's, and the first three never ring.
//!
//! check = "each_record_s_timer_fires_beside_its_siblings"
//! covers = ["S-WORK-01"]
//! route = "dst"

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::claims::actor_at_the_door;
use temper_kernel::commit::{CommitRecord, MachineFrom, MoveReply, MoveRequest, MoveTable, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::{Event, Failure, Options, Request, Scenario, Schedule, Sim, World};
use temper_step::TransitionTable;

use crate::Ending;

/// The tower whose bells are armed, and each bell's own part, in the order they are armed.
const TOWER: &str = "t";
const BELLS: [&str; 4] = ["a", "b", "c", "d"];
/// How long after its arming a bell's toll is due.
const DUE_IN_MS: u64 = 30_000;
const TICK_MS: u64 = 1_000;
/// Time passed after the last arming: past its due time, with room for a scan and a wake.
const AFTER_MS: u64 = DUE_IN_MS + 90_000;
const ARM_ATTEMPTS: usize = 6;
const NODES: [u64; 3] = [1, 2, 3];

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this scenario's app is a name")
}

fn status_field(statuses: &[&str]) -> Field {
    Field {
        name: name("status"),
        ty: Type::Sum(statuses.iter().map(|s| (name(s), None)).collect()),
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

fn record(set: &str, statuses: &[&str], parent: Option<&str>) -> Record {
    Record {
        name: name(set),
        fields: vec![status_field(statuses)],
        status: name("status"),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: parent.map(name),
    }
}

fn belfry_app() -> App {
    let set_status = |variant: &str| {
        vec![Effect::Set {
            on: Target::This,
            field: name("status"),
            value: Expr::Variant {
                name: name(variant),
                payload: None,
            },
        }]
    };
    let actions = vec![
        Action {
            name: name("Arm"),
            record: name("Bell"),
            sources: Sources::Absent,
            input: InputSchema { keys: vec![] },
            guard: vec![],
            effects: set_status("Armed"),
            follow_ons: vec![FollowOn::ArmTimer {
                timer: name("toll"),
                input: Default::default(),
            }],
            published: false,
            sentence: None,
        },
        Action {
            name: name("Ring"),
            record: name("Bell"),
            sources: Sources::Statuses(vec![name("Armed")]),
            input: InputSchema { keys: vec![] },
            guard: vec![],
            effects: set_status("Rung"),
            follow_ons: vec![],
            published: false,
            sentence: None,
        },
    ];
    App {
        records: vec![
            record("Tower", &["Standing"], None),
            record("Bell", &["Armed", "Rung"], Some("Tower")),
        ],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![Statement {
                decision: Decision::Permit,
                who: Who::Caller(CallerKind::AgentForPerson),
                what: What::Moves {
                    record: RecordRef(name("Bell")),
                    actions: actions.iter().map(|a| ActionRef(a.name.clone())).collect(),
                },
                condition: None,
            }],
        },
        actions,
        rules: vec![],
        timers: vec![Timer {
            name: name("toll"),
            record: name("Bell"),
            when: TimerWhen::Wait {
                after: Expr::Literal(Value::Milliseconds(Int::from_i128(i128::from(DUE_IN_MS)))),
            },
            fires: name("Ring"),
        }],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

#[derive(Debug)]
struct BelfryFixture;
impl MoveTable for BelfryFixture {
    fn table() -> TransitionTable {
        TransitionTable::new(belfry_app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-belfry".to_owned(),
            control_position: 1,
        }
    }
}
type BelfryMachine = MachineFrom<BelfryFixture>;

fn bell_id(bell: &str) -> OpaqueId {
    OpaqueId::of_child(&OpaqueId::new(TOWER.to_owned()), bell)
}

fn arm_move(bell: &str) -> Vec<u8> {
    MoveRequest {
        set: name("Bell"),
        action: name("Arm"),
        record: bell_id(bell),
        input: vec![],
        principal: Principal::verified(
            CallerKind::AgentForPerson,
            OpaqueId::new("agent-1".to_owned()),
            Some(OpaqueId::new("person-1".to_owned())),
        ),
        key: format!("arm-{bell}"),
        trace_context: vec![],
        platform_positions: vec![],
        stored_bytes: None,
    }
    .to_bytes()
    .expect("an arming request encodes")
}

#[derive(Default)]
struct Watch {
    tower: String,
    replies: std::collections::BTreeMap<u64, Vec<u8>>,
    /// Each bell whose toll fired, in the order the tower's log journals the fires.
    rung: Vec<String>,
}

impl Scenario for Watch {
    fn next_request(&mut self, _rng: &mut Schedule) -> Option<Request> {
        None
    }

    fn heard(&mut self, event: &Event, _world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { call, reply, .. } => {
                self.replies.insert(*call, reply.clone());
            }
            Event::Committed { actor, made, .. } if *actor == self.tower => {
                for (key, value) in made {
                    if !key.starts_with(LOG_PREFIX) {
                        continue;
                    }
                    let Ok(commit) = CommitRecord::from_row(value) else {
                        continue;
                    };
                    if commit.fired.as_ref().map(Name::as_str) != Some("toll") {
                        continue;
                    }
                    for written in &commit.written {
                        let bell = written.id.as_str().to_owned();
                        if self.rung.contains(&bell) {
                            return Err(format!("{bell}'s toll fired more than once"));
                        }
                        self.rung.push(bell);
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}

pub fn each_record_s_timer_fires_beside_its_siblings(seed: u64) -> Ending {
    let app = belfry_app();
    let mut watch = Watch {
        tower: actor_at_the_door(&app, &name("Bell"), &bell_id(BELLS[0])),
        ..Watch::default()
    };
    let judged = Sim::<BelfryMachine>::start(
        seed,
        Options {
            nodes: NODES.to_vec(),
            ..Options::default()
        },
        &mut watch,
    )
    .and_then(|mut sim| run_scenario(&mut sim, &mut watch, seed).map(|()| sim.trace_hash()));
    match judged {
        Ok(trace) => Ending::passed(trace),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

fn failed(sim: &Sim<BelfryMachine>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

fn run_scenario(sim: &mut Sim<BelfryMachine>, watch: &mut Watch, seed: u64) -> Result<(), Failure> {
    sim.quiet(watch)?;
    let tower = watch.tower.clone();
    for bell in BELLS {
        let body = arm_move(bell);
        let mut armed = false;
        for _ in 0..ARM_ATTEMPTS {
            let call = sim.send(NODES[0], &tower, &body, watch)?;
            let _ = sim.drive(watch, |_| true, |_| false)?;
            if let Some(reply) = watch.replies.get(&call)
                && matches!(
                    MoveReply::from_bytes(reply),
                    Ok(MoveReply::Applied { .. } | MoveReply::Replayed { .. })
                )
            {
                armed = true;
                break;
            }
            sim.pass(TICK_MS, &NODES, watch)?;
        }
        if !armed {
            return Err(failed(
                sim,
                seed,
                format!("could not arm {} once quiet: nothing tested", bell_id(bell).as_str()),
            ));
        }
        sim.pass(TICK_MS, &NODES, watch)?;
    }
    for _ in 0..AFTER_MS / TICK_MS {
        if watch.rung.len() == BELLS.len() {
            break;
        }
        sim.pass(TICK_MS, &NODES, watch)?;
    }
    let armed: Vec<String> = BELLS.iter().map(|bell| bell_id(bell).as_str().to_owned()).collect();
    if watch.rung != armed {
        return Err(failed(
            sim,
            seed,
            format!(
                "four bells of tower {TOWER} each armed toll, in the order {armed:?}, and {}s after the last the \
                 tolls that fired were {:?}: S-WORK-01, a timer fires on the record that armed it, beside a sibling's \
                 of the same name",
                AFTER_MS / 1_000,
                watch.rung
            ),
        ));
    }
    Ok(())
}
