//! covers = ["S-WORK-05"]
//! route = "dst"
//!
//! In v1 reactions ran as separate tasks, so an older Bring landed after a newer one and apps added sequence counters
//! (L2-087). Here one sender tells one receiver two things, first in one commit and then in two: the first its receiver
//! can't apply yet, and the second it could. A receiver gets its next message only once the earlier one's outcome is in
//! its sender's log, so while the first fails the second is never decided, and once the receiver is mended the two are
//! decided in the sender's log order. Then the seed's workload runs the same way under the seed's faults, with no
//! sequence number anywhere, and on every log the faults leave the decisions keep their senders' order. The script and
//! the workload ask each record as a node's door asks it, by its type and id, and each log is read under the name the
//! door gives its actor.
use super::parcels::{
    IDLE_MS, NODES, PAST_ANY_LEASE_MS, SOON_MS, WATCHED_MS, Watching, Work, actions_of, at_the_door, decisions_of,
    faults_here, move_of_type, name, outcomes_of, receiver_of, set_of,
};
use crate::Ending;
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, OutcomePaths, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Expr};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::limits::WAKE_SCAN_EVERY;
use temper_ir::schema::InputSchema;
use temper_ir::values::{Int, OpaqueId, Type, Value};
use temper_kernel::commit::{CommitKey, CommitRecord, MachineFrom, MoveTable, Serving};
use temper_sim::{Failure, Options, Sim};
use temper_step::{Planned, TransitionTable};

/// Told twice in one commit.
const TOGETHER: &str = "k-together";
/// Told once in each of two commits.
const APART: &str = "k-apart";
/// Takes whatever comes, under the seed's faults.
const OPEN: &str = "k-open";
const SENDER: &str = "s-keeps-order";
const SENDERS: [&str; 3] = ["s0", "s1", "s2"];
const ACTIONS: [&str; 2] = ["TellOpen", "TellOpenTwice"];
const MOVES: u64 = 40;
const STEPS: usize = 3_000;
/// From any time a run reaches, past the year 9999, where the host refuses to set a timer.
const PAST_THE_LAST_DEADLINE_MS: i128 = 253_402_300_800_000;

fn status(variant: &str) -> Expr {
    Expr::Variant {
        name: name(variant),
        payload: None,
    }
}

fn to_status(variant: &str) -> Vec<Effect> {
    vec![Effect::Set {
        on: Target::This,
        field: name("status"),
        value: status(variant),
    }]
}

fn record(called: &str, statuses: &[&str]) -> Record {
    let sum = Type::Sum(statuses.iter().map(|one| (name(one), None)).collect());
    Record {
        name: name(called),
        fields: vec![Field {
            name: name("status"),
            ty: sum,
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
    }
}

fn action(called: &str, of: &str, sources: Sources, effects: Vec<Effect>, follow_ons: Vec<FollowOn>) -> Action {
    Action {
        name: name(called),
        record: name(of),
        sources,
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects,
        follow_ons,
        published: false,
        sentence: None,
    }
}

fn from(statuses: &[&str]) -> Sources {
    Sources::Statuses(statuses.iter().map(|one| name(one)).collect())
}

fn tell(called: &str, sink: &str) -> FollowOn {
    FollowOn::Message {
        record: name("Sink"),
        action: name(called),
        to: Expr::Literal(Value::Id {
            record: name("Sink"),
            id: OpaqueId::new(sink.to_owned()),
        }),
        input: Default::default(),
        paths: OutcomePaths::default(),
    }
}

fn millis(ms: i128) -> Expr {
    Expr::Literal(Value::Milliseconds(Int::from_i128(ms)))
}

/// How long `beyond` waits: longer than the host will take while the sink is stuck, and a minute once it is free.
fn until_beyond() -> Expr {
    let its_status = Expr::Field {
        of: Box::new(Expr::This),
        record: name("Sink"),
        field: name("status"),
    };
    Expr::If {
        condition: Box::new(Expr::Binary(
            BinaryOp::Equal,
            Box::new(its_status),
            Box::new(status("Stuck")),
        )),
        then: Box::new(millis(PAST_THE_LAST_DEADLINE_MS)),
        otherwise: Box::new(millis(60_000)),
    }
}

fn app() -> App {
    const SINK: &[&str] = &["Stuck", "Free"];
    let ready = || from(&["Ready"]);
    let actions = vec![
        action("Open", "Sender", Sources::Absent, to_status("Ready"), vec![]),
        action(
            "TellTwice",
            "Sender",
            ready(),
            vec![],
            vec![tell("Jam", TOGETHER), tell("Note", TOGETHER)],
        ),
        action("TellJam", "Sender", ready(), vec![], vec![tell("Jam", APART)]),
        action("TellNote", "Sender", ready(), vec![], vec![tell("Note", APART)]),
        action(
            "TellOpen",
            "Sender",
            Sources::Opening(vec![name("Ready")]),
            to_status("Ready"),
            vec![tell("Note", OPEN)],
        ),
        action(
            "TellOpenTwice",
            "Sender",
            Sources::Opening(vec![name("Ready")]),
            to_status("Ready"),
            vec![tell("Note", OPEN), tell("Note", OPEN)],
        ),
        action("Stick", "Sink", Sources::Absent, to_status("Stuck"), vec![]),
        action("Free", "Sink", from(&["Stuck"]), to_status("Free"), vec![]),
        action(
            "Jam",
            "Sink",
            from(SINK),
            vec![],
            vec![FollowOn::ArmTimer {
                timer: name("beyond"),
                input: Default::default(),
            }],
        ),
        action(
            "Hold",
            "Sink",
            from(SINK),
            vec![],
            vec![FollowOn::Intent {
                action: name("Jam"),
                on: Target::This,
                input: Default::default(),
            }],
        ),
        action("Note", "Sink", from(SINK), vec![], vec![]),
        action("Passed", "Sink", from(SINK), vec![], vec![]),
    ];
    let statement = |who: CallerKind, of: &str| Statement {
        decision: Decision::Permit,
        who: Who::Caller(who),
        what: What::Moves {
            record: RecordRef(name(of)),
            actions: actions
                .iter()
                .filter(|one| one.record == name(of))
                .map(|one| ActionRef(one.name.clone()))
                .collect(),
        },
        condition: None,
    };
    let kinds = [
        CallerKind::Person,
        CallerKind::AgentForPerson,
        CallerKind::App,
        CallerKind::Platform,
    ];
    let statements = kinds
        .into_iter()
        .flat_map(|who| ["Sender", "Sink"].map(|of| statement(who, of)))
        .collect();
    App {
        records: vec![record("Sender", &["Ready"]), record("Sink", SINK)],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements,
        },
        actions,
        rules: vec![],
        timers: vec![Timer {
            name: name("beyond"),
            record: name("Sink"),
            when: TimerWhen::Wait { after: until_beyond() },
            fires: name("Passed"),
        }],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

/// What the actors serve: this app's table, under this bundle and control position.
#[derive(Debug)]
pub struct RelayApp;
impl MoveTable for RelayApp {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-relays".to_owned(),
            control_position: 1,
        }
    }
}

/// The real machine serving that app, as a host makes one.
pub type Relay = MachineFrom<RelayApp>;

pub fn stopped(sim: &Sim<Relay>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

/// A move a script needs, which must commit. Returns its position, read from its log.
pub fn moved(
    sim: &mut Sim<Relay>,
    checks: &mut Watching,
    seed: u64,
    actor: &str,
    called: &str,
) -> Result<u64, Failure> {
    moved_on(sim, checks, seed, (actor, actor), called)
}

/// A move a script needs, asked as a node's door asks it: of the actor the door names for the record its action is on
/// and this id. It must commit. Returns its position, read from that actor's log.
fn moved_at_the_door(
    sim: &mut Sim<Relay>,
    checks: &mut Watching,
    seed: u64,
    id: &str,
    called: &str,
) -> Result<u64, Failure> {
    let app = app();
    let Some(declared) = set_of(&app, called).and_then(|set| app.action(&set, &name(called))) else {
        return Err(stopped(sim, seed, format!("{called} is not this app's action")));
    };
    let actor = at_the_door(declared.record.as_str(), id);
    moved_on(sim, checks, seed, (&actor, id), called)
}

/// This move on the record with this id, asked of this actor, which must commit. Returns its position, read from
/// that actor's log.
fn moved_on(
    sim: &mut Sim<Relay>,
    checks: &mut Watching,
    seed: u64,
    (actor, id): (&str, &str),
    called: &str,
) -> Result<u64, Failure> {
    let key = checks.next_key();
    let set = set_of(&app(), called)
        .ok_or_else(|| stopped(sim, seed, format!("{called} is not this app's action")))?;
    sim.send(1, actor, &move_of_type(set.as_str(), called, id, &key), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    let wanted = CommitKey::Caller(key);
    let position = |checks: &Watching| {
        let log = checks.seen(actor);
        log.iter().find(|one| one.key == wanted).map(|one| one.position)
    };
    if position(checks).is_none() {
        sim.pass(PAST_ANY_LEASE_MS, &NODES, checks)?;
    }
    position(checks).ok_or_else(|| {
        stopped(
            sim,
            seed,
            format!(
                "{called} on {actor} never reached its log: it holds {:?}",
                actions_of(checks.seen(actor))
            ),
        )
    })
}

/// Each message this sender's log holds for this receiver, in its log order, with its place and key.
fn messages_to<'a>(log: &'a [CommitRecord], receiver: &str) -> Result<Vec<(u64, u64, &'a CommitKey)>, String> {
    let mut messages = Vec::new();
    for commit in log {
        for (at, follow_on) in commit.follow_ons.iter().enumerate() {
            let Planned::Message { to, .. } = follow_on else {
                continue;
            };
            if receiver_of(to).as_deref() != Some(receiver) {
                continue;
            }
            let Some(key) = commit.follow_on_keys.get(at) else {
                return Err(format!(
                    "the commit at {} keeps no key for its message",
                    commit.position
                ));
            };
            messages.push((commit.position, u64::try_from(at).unwrap_or(u64::MAX), key));
        }
    }
    Ok(messages)
}

/// M-2: of what this sender sent this receiver, whatever was decided was decided in the sender's log order.
fn decided_in_log_order(sender: &[CommitRecord], to: &str, receiver: &[CommitRecord]) -> Result<usize, String> {
    let mut last: Option<u64> = None;
    let mut decided = 0;
    for (sent_at, step, key) in messages_to(sender, to)? {
        let Some(decision) = receiver.iter().find(|one| one.key == *key) else {
            continue;
        };
        if last.is_some_and(|last| last >= decision.position) {
            return Err(format!(
                "the message at step {step} of the commit at {sent_at} was decided at {} in {to}, and an earlier one at {last:?}: {:?}",
                decision.position,
                actions_of(receiver)
            ));
        }
        last = Some(decision.position);
        decided += 1;
    }
    Ok(decided)
}

/// Both messages to this receiver were decided once, in order, and applied, each with one outcome in its sender.
fn both_landed_in_order(sender: &[CommitRecord], to: &str, receiver: &[CommitRecord]) -> Result<(), String> {
    let decided = decided_in_log_order(sender, to, receiver)?;
    let decisions = decisions_of(receiver);
    let refused = decisions.iter().any(|one| one.refused.is_some());
    if decided != 2 || decisions.len() != 2 || refused {
        return Err(format!(
            "{to} was freed and sent two messages, and its log holds {:?}",
            actions_of(receiver)
        ));
    }
    for (sent_at, step, _) in messages_to(sender, to)? {
        let outcomes = outcomes_of(sender, sent_at, step).len();
        if outcomes != 1 {
            return Err(format!(
                "the message at step {step} of the commit at {sent_at} has {outcomes} outcomes in its sender: {:?}",
                actions_of(sender)
            ));
        }
    }
    Ok(())
}

fn script(sim: &mut Sim<Relay>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    let sink = |id: &str| at_the_door("Sink", id);
    let (sender, open) = (at_the_door("Sender", SENDER), sink(OPEN));
    for id in [TOGETHER, APART, OPEN] {
        moved_at_the_door(sim, checks, seed, id, "Stick")?;
    }
    moved_at_the_door(sim, checks, seed, OPEN, "Free")?;
    moved_at_the_door(sim, checks, seed, SENDER, "Open")?;
    moved_at_the_door(sim, checks, seed, SENDER, "TellTwice")?;
    moved_at_the_door(sim, checks, seed, SENDER, "TellJam")?;
    moved_at_the_door(sim, checks, seed, SENDER, "TellNote")?;
    sim.pass(SOON_MS, &NODES, checks)?;
    for sink in [TOGETHER, APART].map(sink) {
        let log = checks.seen(&sink);
        if !decisions_of(log).is_empty() {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "{sink} can't apply the first of its messages yet, and a later one went ahead of it: {:?}",
                    actions_of(log)
                ),
            ));
        }
    }

    moved_at_the_door(sim, checks, seed, TOGETHER, "Free")?;
    moved_at_the_door(sim, checks, seed, APART, "Free")?;
    sim.pass(WATCHED_MS, &NODES, checks)?;
    for sink in [TOGETHER, APART].map(sink) {
        both_landed_in_order(checks.seen(&sender), &sink, checks.seen(&sink)).map_err(|why| stopped(sim, seed, why))?;
    }

    sim.run(checks)?;
    sim.quiet(checks)?;
    let mut left = WATCHED_MS;
    while left > 0 {
        let by = left.min(WAKE_SCAN_EVERY.value().0);
        left -= by;
        sim.pass(by, &NODES, checks)?;
        sim.quiet(checks)?;
    }
    for sender in SENDERS.map(|id| at_the_door("Sender", id)) {
        decided_in_log_order(checks.seen(&sender), &open, checks.seen(&open)).map_err(|why| stopped(sim, seed, why))?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        steps: STEPS,
        faults: faults_here(),
        idle_ms: IDLE_MS,
        ..Options::default()
    };
    let mut checks = Watching::with_work(Work {
        of: "Sender",
        orders: &SENDERS,
        actions: &ACTIONS,
        left: MOVES,
        asked: vec![],
    });
    let mut sim = match Sim::<Relay>::start(seed, options, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    match script(&mut sim, &mut checks, seed) {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
