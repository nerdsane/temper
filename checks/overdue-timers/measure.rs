//! `checks/84-overdue-timers` (B-10): how a node fires an outage's backlog, and how late every due timer commits.
//!
//! This runs v2's machine on v2's nodes through the simulator, on the slow-drive profile, and reads what they do
//! from what they say as they do it and from the commit records they write, never from the count the pace keeps. Three
//! runs, each on the one seed below:
//!
//! - A backlog. As many timers as production held timed records on 24 October are armed, and every node goes down until
//!   they are all past due. When the nodes come back, on every node and for each app, no more start in any second than the
//!   rate says and no more are out at once than the number says, each from a run's start to its confirmed commit, and each
//!   due timer ends in one fire or one journaled give-up. A second app's numbers are the operator's, stated with their
//!   reasons, so a number is read per app and from what the operator said. Moves on other actors of the app and on actors
//!   still waiting for their turn are answered through all of it.
//! - On time, loaded. Timers come due on actors in memory, with nothing else going on.
//! - On time, unloaded. Timers come due on actors that have unloaded, so a scan has to wake them.
//!
//! A run that never reaches a number tested nothing, so it fails too.
//!
//! What this can't see: the simulator charges only the store for time, so a burst slows nothing by using up a
//! CPU, and "other moves" reads how long a move waits behind the fires and the store. The confirming-bucket profile
//! has no charge until a run measures one (B-03), so only the slow drive is measured. Quarantine doesn't exist yet
//! (S-EVOLVE-15), so nothing here is held on a quarantined record. Each actor here holds several timers, because a run of the checks
//! can't afford a simulated actor per timer: it wakes fewer actors than production's records would be, so the backlog is
//! measured over a few of the runtime's scans and not as many as production's would take.
//!
//! Exit 0 means within budget, exit 1 past it or a rule broken on the way. The script builds this file alone, as a
//! program.

use std::collections::{BTreeMap, VecDeque};
use std::process::ExitCode;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::limits::{
    Count, OVERDUE_FIRES_A_SECOND, OVERDUE_FIRES_AT_ONCE, OVERDUE_RATE_SPAN, Reason, WAKE_SCAN_EVERY,
};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::actor_name;
use temper_kernel::commit::{CommitCause, CommitRecord, KernelCause, MachineFrom, MoveRequest, MoveTable, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::overdue::StatedOverdue;
use temper_sim::{Event, Failure, Options, Scenario, Sim, Step, World};
use temper_step::{Planned, TransitionTable};

// ---- The budget. Each number only tightens, and raising one needs Sesh's words. ----

/// B-10's first number: at most this many overdue fires in flight at once, v1's stated cap.
const FIRST_AT_ONCE: u64 = 8;
/// Where the overdue rate's ratchet starts, as first measured: the backlog drains at the scan's pace and no slower.
const FIRST_RATE: u64 = 8;
/// #122's canary, for actors in memory.
const LOADED_P50_MS: u64 = 5_000;
const LOADED_P90_MS: u64 = 9_000;
/// Each of these is the first measurement on seed `SEED`, of 9 November, a little rounded up: the largest on time on an
/// actor in memory, 3.5 s; on time on one a scan wakes, 15.4, 36.4 and 48.5 s; a backlog from its due time, with the nodes
/// back 300 s after it, 631.5, 982.6 and 1,059.8 s; other moves through it, 0.9 and 1 s.
const LOADED_MOST_MS: u64 = 5_000;
const UNLOADED_P50_MS: u64 = 20_000;
const UNLOADED_P90_MS: u64 = 45_000;
const UNLOADED_MOST_MS: u64 = 60_000;
const BACKLOG_P50_MS: u64 = 700_000;
const BACKLOG_P90_MS: u64 = 1_100_000;
const BACKLOG_MOST_MS: u64 = 1_200_000;
const MOVES_P99_MS: u64 = 1_200;
const MOVES_MOST_MS: u64 = 1_500;

// ---- The fixture ----

const SEED: u64 = 1;
const NODES: [u64; 3] = [1, 2, 3];
/// What production held on 24 October, which the backlog is measured with at least as many of.
const BACKLOG: usize = 15_894;
/// How many actors hold it, and how many timers each holds, so that a run of the checks can pay for it. This many actors is more
/// than one of the runtime's scans wakes.
const BACKLOG_ACTORS: usize = 2_000;
const TIMERS: [&str; 8] = ["t0", "t1", "t2", "t3", "t4", "t5", "t6", "t7"];
/// Tickets whose every delivery fails, so that the host gives up on them.
const DOOMED: usize = 16;
/// The second app's actors, whose timers are far past what its stated numbers let through at once.
const STATED_ACTORS: usize = 20;
/// The second app, as the kernel writes a name.
const STATED_APP: &str = "t00000000000000000000000000000001-a00000000000000000000000000000002-";
const STATED_RATE: u64 = 3;
const STATED_AT_ONCE: u64 = 2;
/// How long a backlog's timer waits to come due. All of them are armed with no time passing.
const DUE_IN_MS: i128 = 600_000;
/// How long a timer on an actor in memory, or one that unloads first, waits to come due.
const SOON_MS: i128 = 60_000;
/// How far past their due time the nodes stay down.
const OUTAGE_PAST_DUE_MS: u64 = 300_000;
/// From any time a run reaches, past the year 9999, where the host refuses to set a timer.
const PAST_ANY_DEADLINE_MS: i128 = 253_402_300_800_000;
/// The nodes' own checks and the assertion library read every actor, and at this size they would take nearly all of the run.
/// The scenarios hold them on every step.
const STEPS_BETWEEN_WHOLE_LOOKS: u64 = 4_096;
const BATCH: usize = 64;
const TICK_MS: u64 = 100;
const A_ROUND_MS: u64 = 1_000;
/// How long a backlog may take before the run gives up on it.
const ROUNDS_AT_MOST: u32 = 7_200;
/// How many timers each of the on-time runs has.
const ON_TIME: usize = 240;
/// Past what a scan's wakes of those take to go at the rate, or one woken waits for a later scan, and short of their due time.
const UNLOADING_IDLE_MS: u64 = 20_000;
const BYSTANDERS: usize = 24;
const STILL_WAITING_EVERY: u32 = 5;
const SAY_EVERY: u32 = 60;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

fn millis(ms: i128) -> Expr {
    Expr::Literal(Value::Milliseconds(Int::from_i128(ms)))
}

fn app() -> App {
    const ANY: [&str; 3] = ["Held", "Expired", "Doomed"];
    let status = |variant: &str| Expr::Variant {
        name: name(variant),
        payload: None,
    };
    let to = |variant: &str| {
        vec![Effect::Set {
            on: Target::This,
            field: name("status"),
            value: status(variant),
        }]
    };
    let arm = |timer: &str| {
        vec![FollowOn::ArmTimer {
            timer: name(timer),
            input: Default::default(),
        }]
    };
    let action = |called: &str, sources: Sources, effects: Vec<Effect>, follow_ons: Vec<FollowOn>| Action {
        name: name(called),
        record: name("Ticket"),
        sources,
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects,
        follow_ons,
        published: false,
        sentence: None,
    };
    let from = |statuses: &[&str]| Sources::Statuses(statuses.iter().map(|one| name(one)).collect());
    let arm_all = TIMERS.iter().flat_map(|one| arm(one)).collect();
    let actions = vec![
        action("Hold", Sources::Absent, to("Held"), arm_all),
        action("HoldSoon", Sources::Absent, to("Held"), arm("soon")),
        action("Open", Sources::Absent, to("Held"), vec![]),
        action("Doom", Sources::Absent, to("Doomed"), arm("doom")),
        action("Note", from(&ANY), vec![], vec![]),
        action("Expire", from(&["Held"]), to("Expired"), vec![]),
        action("Tick", from(&ANY), vec![], vec![]),
        // The timer this arms is past what the host will take, so this never commits and the host gives up on it.
        action("Fall", from(&["Doomed"]), vec![], arm("beyond")),
        action("Passed", from(&ANY), vec![], vec![]),
    ];
    let timer = |called: &str, after: i128, fires: &str| Timer {
        name: name(called),
        record: name("Ticket"),
        when: TimerWhen::Wait { after: millis(after) },
        fires: name(fires),
    };
    App {
        records: vec![Record {
            name: name("Ticket"),
            fields: vec![Field {
                name: name("status"),
                ty: Type::Sum(ANY.iter().map(|one| (name(one), None)).collect()),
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
                    record: RecordRef(name("Ticket")),
                    actions: actions.iter().map(|one| ActionRef(one.name.clone())).collect(),
                },
                condition: None,
            }],
        },
        actions,
        rules: vec![],
        timers: [
            timer("soon", SOON_MS, "Expire"),
            timer("doom", DUE_IN_MS, "Fall"),
            timer("beyond", PAST_ANY_DEADLINE_MS, "Passed"),
        ]
        .into_iter()
        .chain(TIMERS.iter().map(|one| timer(one, DUE_IN_MS, "Tick")))
        .collect(),
        imports: vec![],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

#[derive(Debug)]
struct Fixture;
impl MoveTable for Fixture {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-the-fixture".to_owned(),
            control_position: 1,
        }
    }
}
type Machine = MachineFrom<Fixture>;

/// A move of this action on this record, under this key.
fn move_of(called: &str, record: &str, key: &str) -> Vec<u8> {
    MoveRequest {
        set: name("Ticket"),
        action: name(called),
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
    .expect("a request of this app has a form")
}

/// One ticket: the name its actor goes under, which is what the actor names its record's actor (S-COMMIT-04, DST findings
/// 171), its record's id, and the move that makes it.
struct Ticket {
    actor: String,
    record: String,
    made_by: &'static str,
}

fn tickets_of(count: usize, app: &str, made_by: &'static str) -> Vec<Ticket> {
    (0..count)
        .map(|at| {
            let record = format!("{}-{at}", made_by.to_lowercase());
            Ticket {
                actor: format!("{app}{}", actor_name(&name("Ticket"), &record)),
                record,
                made_by,
            }
        })
        .collect()
}

// ---- What the nodes do, as they do it ----

/// What holds for an app, as this check reads it.
#[derive(Clone, Copy, Debug)]
struct Numbers {
    rate: u64,
    at_once: u64,
}

/// One node's overdue fires of one app.
#[derive(Debug, Default)]
struct Going {
    /// When the latest started, within a second of the newest.
    started: VecDeque<u64>,
    out: u64,
    most_in_a_second: u64,
    most_at_once: u64,
}

/// A run that ended and waits behind its holder's ownership check.
#[derive(Debug)]
struct Waiting {
    /// It is one of the fires held to the numbers.
    counted: bool,
    /// When what it ended was due, if it ended an arming.
    ended_due_ms: Option<u64>,
}

/// One actor on one node.
#[derive(Debug, Default)]
struct Holder {
    /// A fire held to the numbers has started and not finished.
    running: bool,
    /// When what the run going now ended was due, if it ended an arming.
    ends_due_ms: Option<u64>,
    /// Its runs that finished, oldest first.
    waiting: VecDeque<Waiting>,
}

#[derive(Debug, Default)]
struct Watching {
    /// The numbers overdue fires are held to, once the nodes come back from the outage.
    numbers: Option<Numbers>,
    stated_numbers: Option<Numbers>,
    /// By node, and whether it is the stated app.
    going: BTreeMap<(u64, bool), Going>,
    holders: BTreeMap<(u64, String), Holder>,
    /// When each arming is due, by actor and timer.
    due_ms: BTreeMap<(String, String), u64>,
    /// The commits that end an arming, by ticket.
    fires: BTreeMap<String, u64>,
    give_ups: BTreeMap<String, u64>,
    /// How late each arming's end was confirmed, by its due time.
    late_ms: Vec<u64>,
    /// When each of those was confirmed.
    ended_ms: Vec<u64>,
    /// How many armings of each ticket have ended and been confirmed.
    ended_of: BTreeMap<String, u64>,
    unloaded: BTreeMap<String, u64>,
    moves_out: BTreeMap<String, u64>,
    answered: u64,
    moves_ms: Vec<u64>,
    not_answered: Vec<String>,
}

impl Watching {
    fn started(&mut self, node: u64, actor: &str, now_ms: u64) -> Result<(), String> {
        let stated = actor.starts_with(STATED_APP);
        let held_to = if stated { self.stated_numbers } else { self.numbers };
        let Some(numbers) = held_to else {
            return Ok(());
        };
        self.holders.entry((node, actor.to_owned())).or_default().running = true;
        let going = self.going.entry((node, stated)).or_default();
        going.started.push_back(now_ms);
        while going
            .started
            .front()
            .is_some_and(|at| now_ms.saturating_sub(*at) >= OVERDUE_RATE_SPAN.value().0)
        {
            going.started.pop_front();
        }
        let in_a_second = going.started.len() as u64;
        going.most_in_a_second = going.most_in_a_second.max(in_a_second);
        going.out += 1;
        going.most_at_once = going.most_at_once.max(going.out);
        if in_a_second > numbers.rate {
            return Err(format!(
                "node {node} started {in_a_second} overdue fires of {actor}'s app in a second, and its rate is {}",
                numbers.rate
            ));
        }
        if going.out > numbers.at_once {
            return Err(format!(
                "node {node} had {} overdue fires of {actor}'s app out at once, and its number is {}",
                going.out, numbers.at_once
            ));
        }
        Ok(())
    }
    fn one_less_out(&mut self, node: u64, actor: &str) {
        let stated = actor.starts_with(STATED_APP);
        if let Some(going) = self.going.get_mut(&(node, stated)) {
            going.out = going.out.saturating_sub(1);
        }
    }
    fn of_a_commit(
        &mut self,
        (node, actor): (u64, &str),
        rows: &[(Vec<u8>, Vec<u8>)],
        made: &[Vec<u8>],
    ) -> Result<(), String> {
        for (key, row) in rows {
            if !key.starts_with(LOG_PREFIX) || !made.contains(key) {
                continue;
            }
            let commit = CommitRecord::from_row(row).map_err(|why| format!("a row of {actor}'s log: {why:?}"))?;
            let fire = commit.cause == CommitCause::Move(Cause::TimerFire);
            let give_up = matches!(commit.cause, CommitCause::Kernel(KernelCause::GiveUp { .. }));
            if fire {
                *self.fires.entry(actor.to_owned()).or_default() += 1;
            }
            if give_up {
                *self.give_ups.entry(actor.to_owned()).or_default() += 1;
            }
            if fire || give_up {
                let timer = commit.fired.as_ref().map_or("", |name| name.as_str()).to_owned();
                let due = self.due_ms.get(&(actor.to_owned(), timer.clone()));
                let due = due.copied().ok_or(format!("{actor}'s {timer} ended, and no commit armed it"))?;
                self.holders.entry((node, actor.to_owned())).or_default().ends_due_ms = Some(due);
            }
            for follow_on in &commit.follow_ons {
                if let Planned::ArmTimer {
                    timer,
                    at: Value::Time(due),
                    ..
                } = follow_on
                {
                    let due = due.0.to_decimal().parse().map_err(|_| format!("{actor}'s due time"))?;
                    self.due_ms.insert((actor.to_owned(), timer.as_str().to_owned()), due);
                }
            }
        }
        Ok(())
    }
}

impl Scenario for Watching {
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        let now_ms = world.elapsed_ms();
        match event {
            Event::Answered { actor, .. } => {
                self.answered += 1;
                if let Some(sent) = self.moves_out.remove(actor) {
                    self.moves_ms.push(now_ms.saturating_sub(sent));
                }
            }
            Event::NotAnswered { actor, error, .. } => {
                self.moves_out.remove(actor);
                self.not_answered.push(format!("{actor}: {error}"));
            }
            Event::TimerStarted { node, actor, timer, .. } if TIMERS.contains(&timer.as_str()) => {
                self.started(*node, actor, now_ms)?;
            }
            Event::Finished { node, actor, .. } => {
                let holder = self.holders.entry((*node, actor.clone())).or_default();
                let finished = Waiting {
                    counted: std::mem::take(&mut holder.running),
                    ended_due_ms: holder.ends_due_ms.take(),
                };
                holder.waiting.push_back(finished);
            }
            Event::RolledBack { node, actor, .. } => {
                let holder = self.holders.entry((*node, actor.clone())).or_default();
                holder.ends_due_ms = None;
                if std::mem::take(&mut holder.running) {
                    self.one_less_out(*node, actor);
                }
            }
            Event::OutcomesLeft { node, actor, count } => {
                let wall_ms = world.wall_ms();
                for _ in 0..*count {
                    let holder = self.holders.entry((*node, actor.clone())).or_default();
                    let Some(waiting) = holder.waiting.pop_front() else {
                        return Err(format!("{actor} on node {node} let out more than ran"));
                    };
                    if waiting.counted {
                        self.one_less_out(*node, actor);
                    }
                    if let Some(due) = waiting.ended_due_ms {
                        self.late_ms.push(wall_ms.saturating_sub(due));
                        self.ended_ms.push(wall_ms);
                        *self.ended_of.entry(actor.clone()).or_default() += 1;
                    }
                }
            }
            Event::Committing {
                node,
                actor,
                rows: Some(rows),
                made,
                ..
            } => self.of_a_commit((*node, actor), rows, made)?,
            Event::Unloaded { actor, .. } => {
                *self.unloaded.entry(actor.clone()).or_default() += 1;
            }
            _ => {}
        }
        Ok(())
    }
}

// ---- The runs ----

fn at_percent(sorted: &[u64], percent: usize) -> u64 {
    let at = (sorted.len() * percent / 100).min(sorted.len().saturating_sub(1));
    sorted.get(at).copied().unwrap_or(0)
}

/// Says what a number came to, and notes it if it is past what it may be.
fn holds(broken: &mut Vec<String>, what: &str, measured: u64, at_most: u64) {
    println!("overdue-timers: {what}: {measured}, budget {at_most}");
    if measured > at_most {
        broken.push(format!("{what}: {measured} is past its budget of {at_most}"));
    }
}

fn holds_lateness(broken: &mut Vec<String>, what: &str, late: &[u64], (p50, p90, most): (u64, u64, u64)) {
    holds(broken, &format!("{what}, p50 ms"), at_percent(late, 50), p50);
    holds(broken, &format!("{what}, p90 ms"), at_percent(late, 90), p90);
    holds(broken, &format!("{what}, largest ms"), late.last().copied().unwrap_or(0), most);
}

/// Makes these tickets, so many at a time from each node in turn, with this long after each batch.
fn make(
    sim: &mut Sim<Machine>,
    watching: &mut Watching,
    tickets: &[Ticket],
    (batch, between_ms): (usize, u64),
) -> Result<(), Failure> {
    for batch in tickets.chunks(batch) {
        for (at, ticket) in batch.iter().enumerate() {
            let body = move_of(ticket.made_by, &ticket.record, &format!("make-{}", ticket.actor));
            sim.send(NODES[at % NODES.len()], &ticket.actor, &body, watching)?;
        }
        sim.drive(watching, |_| true, |_| false)?;
        if between_ms > 0 {
            sim.pass(between_ms, &NODES, watching)?;
        }
    }
    Ok(())
}

/// Sends a `Note`, the move every other one here stands for, unless this actor has one out.
fn note(
    sim: &mut Sim<Machine>,
    watching: &mut Watching,
    ticket: &Ticket,
    (node, key): (u64, u64),
) -> Result<(), Failure> {
    if watching.moves_out.contains_key(&ticket.actor) {
        return Ok(());
    }
    watching.moves_out.insert(ticket.actor.clone(), sim.world().elapsed_ms());
    let body = move_of("Note", &ticket.record, &format!("note-{key}"));
    sim.send(node, &ticket.actor, &body, watching).map(drop)
}

/// What the runs of the backlog came to, on each node.
fn holds_the_numbers(broken: &mut Vec<String>, watching: &Watching) {
    let mut most_rate = 0;
    let mut most_at_once = 0;
    for ((node, stated), going) in &watching.going {
        let (rate, at_once) = if *stated {
            (STATED_RATE, STATED_AT_ONCE)
        } else {
            (OVERDUE_FIRES_A_SECOND.value().0, OVERDUE_FIRES_AT_ONCE.value().0)
        };
        let app = if *stated { "the stated app" } else { "the app" };
        println!(
            "overdue-timers: node {node}, {app}: at most {} a second of {rate}, at most {} at once of {at_once}",
            going.most_in_a_second, going.most_at_once
        );
        if *stated {
            most_rate = most_rate.max(going.most_in_a_second * OVERDUE_FIRES_A_SECOND.value().0 / STATED_RATE);
            if going.most_in_a_second < STATED_RATE || going.most_at_once < STATED_AT_ONCE {
                broken.push(format!("node {node} never reached the stated numbers, so they were not tested"));
            }
        } else {
            most_rate = most_rate.max(going.most_in_a_second);
            most_at_once = most_at_once.max(going.most_at_once);
        }
    }
    if most_rate < OVERDUE_FIRES_A_SECOND.value().0 || most_at_once < 2 {
        broken.push(format!(
            "the backlog reached {most_rate} a second and {most_at_once} at once, so its numbers were not tested"
        ));
    }
}

/// A backlog, as the promise tells it, on this many actors.
fn backlog(broken: &mut Vec<String>, actors: usize) -> Result<(), Failure> {
    let stated = StatedOverdue::new(
        (Count(STATED_RATE), "a small app whose store takes three fires a second"),
        (Count(STATED_AT_ONCE), "its store takes two writes at once"),
    )
    .expect("these are numbers with their reasons");
    println!(
        "overdue-timers: the stated app: {} a second, since {}; {} at once, since {}",
        stated.fires_a_second().0,
        stated.why_that_rate(),
        stated.at_once().0,
        stated.why_that_many()
    );
    let options = Options {
        faults: vec![],
        overdue_fires: vec![(format!("{STATED_APP}any"), stated)],
        steps_between_whole_looks: STEPS_BETWEEN_WHOLE_LOOKS,
        ..Options::default()
    };
    let mut watching = Watching::default();
    let mut sim = Sim::<Machine>::start(SEED, options, &mut watching)?;
    let mut tickets = tickets_of(actors, "", "Hold");
    tickets.extend(tickets_of(DOOMED, "", "Doom"));
    tickets.extend(tickets_of(STATED_ACTORS, STATED_APP, "Hold"));
    let bystanders = tickets_of(BYSTANDERS, "", "Open");
    make(&mut sim, &mut watching, &tickets, (BATCH, 0))?;
    make(&mut sim, &mut watching, &bystanders, (BATCH, 0))?;
    let armed = (tickets.len() + bystanders.len()) as u64;
    println!("overdue-timers: {armed} made, {} of them answered, at {} ms", watching.answered, sim.world().elapsed_ms());
    if watching.answered < armed {
        broken.push(format!("{} of the {armed} moves that make them were answered", watching.answered));
    }
    let due_last = watching.due_ms.values().copied().max().unwrap_or(0);
    let armings = watching.due_ms.len();
    println!("overdue-timers: {armings} timers armed");

    // The outage.
    for node in NODES {
        sim.apply(Step::Crash(node), &mut watching)?;
    }
    let down_ms = due_last.saturating_add(OUTAGE_PAST_DUE_MS).saturating_sub(sim.world().wall_ms());
    sim.apply(Step::Advance(down_ms), &mut watching)?;
    let back_ms = sim.world().wall_ms();
    sim.apply(Step::SlowStore(SEED), &mut watching)?;
    watching.numbers = Some(Numbers {
        rate: OVERDUE_FIRES_A_SECOND.value().0,
        at_once: OVERDUE_FIRES_AT_ONCE.value().0,
    });
    watching.stated_numbers = Some(Numbers {
        rate: STATED_RATE,
        at_once: STATED_AT_ONCE,
    });
    for node in NODES {
        sim.apply(Step::Boot(node), &mut watching)?;
    }

    // Time passes with moves coming in, some on other actors and some on actors still waiting for their turn.
    let mut key = 0_u64;
    let mut round = 0_u32;
    while watching.ended_ms.len() < armings {
        round += 1;
        if round > ROUNDS_AT_MOST {
            let ended = watching.ended_ms.len();
            broken.push(format!("{ended} of {armings} had ended after {round} rounds"));
            break;
        }
        sim.pass_at_the_stores_pace((A_ROUND_MS, TICK_MS), &NODES, &mut watching)?;
        if round.is_multiple_of(SAY_EVERY) {
            println!("overdue-timers: {round} s back, {} of {armings} ended", watching.ended_ms.len());
        }
        let node = NODES[round as usize % NODES.len()];
        key += 1;
        note(&mut sim, &mut watching, &bystanders[round as usize % BYSTANDERS], (node, key))?;
        if round.is_multiple_of(STILL_WAITING_EVERY) {
            let done = |ticket: &Ticket| {
                let ends = if ticket.made_by == "Doom" { 1 } else { TIMERS.len() as u64 };
                watching.ended_of.get(&ticket.actor).is_some_and(|ended| *ended >= ends)
            };
            let waiting = tickets
                .iter()
                .find(|ticket| !done(ticket) && !watching.moves_out.contains_key(&ticket.actor));
            if let Some(ticket) = waiting {
                key += 1;
                note(&mut sim, &mut watching, ticket, (node, key))?;
            }
        }
    }
    sim.pass_at_the_stores_pace((10 * A_ROUND_MS, TICK_MS), &NODES, &mut watching)?;

    println!(
        "overdue-timers: the backlog took {} s from the nodes' return, trace {}",
        sim.world().wall_ms().saturating_sub(back_ms) / 1_000,
        sim.trace_hash()
    );
    holds_the_numbers(broken, &watching);
    for ticket in &tickets {
        let fires = watching.fires.get(&ticket.actor).copied().unwrap_or(0);
        let give_ups = watching.give_ups.get(&ticket.actor).copied().unwrap_or(0);
        let right = if ticket.made_by == "Doom" {
            (0, 1)
        } else {
            (TIMERS.len() as u64, 0)
        };
        if (fires, give_ups) != right {
            broken.push(format!(
                "{} ended in {fires} fires and {give_ups} give-ups, and it should end in {right:?}",
                ticket.actor
            ));
        }
    }
    let mut late = std::mem::take(&mut watching.late_ms);
    late.sort_unstable();
    if late.len() < armings {
        broken.push(format!("{} of {armings} timers ended and were confirmed", late.len()));
    }
    holds_lateness(broken, "backlog", &late, (BACKLOG_P50_MS, BACKLOG_P90_MS, BACKLOG_MOST_MS));
    let mut since_back: Vec<u64> = watching.ended_ms.iter().map(|at| at.saturating_sub(back_ms)).collect();
    since_back.sort_unstable();
    println!(
        "overdue-timers: from the nodes' return: p50 {} ms, p90 {} ms, largest {} ms",
        at_percent(&since_back, 50),
        at_percent(&since_back, 90),
        since_back.last().copied().unwrap_or(0)
    );
    let mut moves = std::mem::take(&mut watching.moves_ms);
    moves.sort_unstable();
    println!("overdue-timers: {} other moves answered through it", moves.len());
    if moves.len() < 2 {
        broken.push("no other moves were answered, so none was tested".to_owned());
    }
    holds(broken, "other moves, p99 ms", at_percent(&moves, 99), MOVES_P99_MS);
    holds(broken, "other moves, largest ms", moves.last().copied().unwrap_or(0), MOVES_MOST_MS);
    if let Some(said) = watching.not_answered.first() {
        broken.push(format!("{} other moves got no answer, the first {said}", watching.not_answered.len()));
    }
    Ok(())
}

/// Timers that come due with nothing else going on, on actors that stay in memory or leave it first.
fn on_time(
    broken: &mut Vec<String>,
    (idle_ms, unload): (u64, bool),
    what: &str,
    budget: (u64, u64, u64),
) -> Result<(), Failure> {
    let options = Options {
        faults: vec![],
        idle_ms,
        ..Options::default()
    };
    let mut watching = Watching::default();
    let mut sim = Sim::<Machine>::start(SEED, options, &mut watching)?;
    let tickets = tickets_of(ON_TIME, "", "HoldSoon");
    // Their due times spread over a whole scan period, so that a scan's phase says nothing of how late they are.
    let spread = ON_TIME.div_ceil(SOON_MS as usize / A_ROUND_MS as usize);
    make(&mut sim, &mut watching, &tickets, (spread, A_ROUND_MS))?;
    sim.apply(Step::SlowStore(SEED), &mut watching)?;
    let mut rounds = 0_u32;
    while watching.ended_ms.len() < ON_TIME && rounds < ROUNDS_AT_MOST {
        rounds += 1;
        sim.pass_at_the_stores_pace((A_ROUND_MS, TICK_MS), &NODES, &mut watching)?;
    }
    let unloaded = tickets.iter().filter(|one| watching.unloaded.contains_key(&one.actor)).count();
    println!("overdue-timers: {what}: {unloaded} of {ON_TIME} unloaded first, trace {}", sim.trace_hash());
    if unloaded != if unload { ON_TIME } else { 0 } {
        broken.push(format!("{what}: {unloaded} of {ON_TIME} unloaded first, so this did not test what it says"));
    }
    let mut late = std::mem::take(&mut watching.late_ms);
    late.sort_unstable();
    if late.len() < ON_TIME {
        broken.push(format!("{what}: {} of {ON_TIME} timers ended and were confirmed", late.len()));
    }
    holds_lateness(broken, what, &late, budget);
    Ok(())
}

/// Each number holds where its ratchet started and says its reason, and a number of none or with no reason is none.
fn the_numbers_are_stated(broken: &mut Vec<String>) {
    let reason = |limit: Reason| match limit {
        Reason::Resource(words) | Reason::Attack(words) | Reason::Spec(words) => words,
    };
    holds(broken, "at once unless stated", OVERDUE_FIRES_AT_ONCE.value().0, FIRST_AT_ONCE);
    holds(broken, "a second unless stated", OVERDUE_FIRES_A_SECOND.value().0, FIRST_RATE);
    println!("overdue-timers: at once, since {}", reason(OVERDUE_FIRES_AT_ONCE.reason()));
    println!("overdue-timers: a second, since {}", reason(OVERDUE_FIRES_A_SECOND.reason()));
    println!(
        "overdue-timers: a scan every {} ms, since {}",
        WAKE_SCAN_EVERY.value().0,
        reason(WAKE_SCAN_EVERY.reason())
    );
    let unless_stated = StatedOverdue::default();
    if unless_stated.fires_a_second() != OVERDUE_FIRES_A_SECOND.value()
        || unless_stated.at_once() != OVERDUE_FIRES_AT_ONCE.value()
    {
        broken.push("what holds unless the operator states otherwise is not what the limits say".to_owned());
    }
    if unless_stated.why_that_rate().is_empty() || unless_stated.why_that_many().is_empty() {
        broken.push("what holds unless the operator states otherwise has no reason".to_owned());
    }
    let some = (Count(1), "a reason");
    let refused = [
        StatedOverdue::new((Count(0), "a reason"), some),
        StatedOverdue::new(some, (Count(0), "a reason")),
        StatedOverdue::new((Count(1), " "), some),
        StatedOverdue::new(some, (Count(1), "")),
    ];
    if refused.iter().any(Option::is_some) {
        broken.push("a number of none, or a number with no reason, was taken as stated".to_owned());
    }
}

fn run(broken: &mut Vec<String>, actors: usize) -> Result<(), Failure> {
    the_numbers_are_stated(broken);
    let in_memory = (4 * SOON_MS as u64, false);
    on_time(broken, in_memory, "on time, loaded", (LOADED_P50_MS, LOADED_P90_MS, LOADED_MOST_MS))?;
    let unloads = (UNLOADING_IDLE_MS, true);
    on_time(broken, unloads, "on time, unloaded", (UNLOADED_P50_MS, UNLOADED_P90_MS, UNLOADED_MOST_MS))?;
    backlog(broken, actors)
}

fn main() -> ExitCode {
    // By hand, a smaller backlog says sooner what a change does. The checks name none, and so measure all of it.
    let actors = std::env::args().nth(1).and_then(|actors| actors.parse().ok()).unwrap_or(BACKLOG_ACTORS);
    let timers = actors * TIMERS.len();
    let mut broken = vec![];
    if timers < BACKLOG {
        println!("overdue-timers: {timers} timers is short of {BACKLOG}, so this can only fail");
        broken.push(format!("a backlog of {timers} timers is short of {BACKLOG}"));
    }
    if let Err(failure) = run(&mut broken, actors) {
        broken.push(format!("transition {}: {}", failure.transition, failure.message));
    }
    if broken.is_empty() {
        println!("overdue-timers: within budget");
        return ExitCode::SUCCESS;
    }
    for one in &broken {
        println!("overdue-timers: {one}");
    }
    ExitCode::FAILURE
}
