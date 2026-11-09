//! What the scenarios of due timers share (S-WORK-03): a small real app, the real machine serving it, and
//! each node's view of each ticket's log, read on its own terms and not through the machine's fold.
//!
//! A ticket is an actor of its own, with two timers: `expiry` and the sooner `reminder`. The rule every
//! scenario here holds on every view of every log is that every commit names its actor's next due time, a
//! fire's and a give-up's included: an unloaded holder reads nothing else to know when to wake.
//!
//! [`Tickets`] is the real machine as a host makes one, and nothing here stands in for any part of it. A ticket
//! made by `Doom` is what no I/O fault can bring about on one actor alone: every delivery of its timer fails, since
//! the move that timer fires arms another past the year 9999, which the real host refuses inside the real
//! commit, as a failed commit would, for the whole of its retries. A fault at the disk would not do, since it
//! fails the retry's own write too and spends none. `Mend` lets a delivery through again.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Expr};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_kernel::commit::{
    CommitCause, CommitRecord, KernelCause, MachineFrom, MoveReply, MoveRequest, MoveTable, Serving,
};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::{
    Event, Failure, FaultKind, NodeView, Options, Request, Scenario, Schedule, Sim, WIDEST_SKEW_MS, World,
};
use temper_step::{Planned, TransitionTable};

use crate::Ending;

/// How long after the move that arms it a ticket's `expiry` comes due: well past an idle actor's unload.
pub const EXPIRY_MS: i128 = 30_000;
/// How long after the move that arms it a ticket's `reminder` comes due.
pub const REMINDER_MS: i128 = 12_000;
/// From any time a run reaches, past the year 9999, where the host refuses to set a timer.
const PAST_ANY_DEADLINE_MS: i128 = 253_402_300_800_000;
/// How long a ticket stays loaded with nothing to do.
pub const IDLE_MS: u64 = 5_000;
/// Past the longest lease a seed can draw.
pub const PAST_ANY_LEASE_MS: u64 = 25_000;
/// Long past any due time here, through many scans and their backoff, with nothing asking.
pub const WATCHED_MS: u64 = 20 * MINUTE_MS;
pub const MINUTE_MS: u64 = 60_000;
pub const NODES: [u64; 3] = [1, 2, 3];
/// How many times a scenario asks to see a log, once the faults have ended.
const LOOKS: usize = 5;
/// How many runs with no faults a roll under way may take to finish.
const SETTLING_RUNS: usize = 5;

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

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

fn from(statuses: &[&str]) -> Sources {
    Sources::Statuses(statuses.iter().map(|one| name(one)).collect())
}

fn arm(timer: &str) -> FollowOn {
    FollowOn::ArmTimer {
        timer: name(timer),
        input: BTreeMap::new(),
    }
}

fn cancel(timer: &str) -> FollowOn {
    FollowOn::CancelTimer { timer: name(timer) }
}

fn action(called: &str, sources: Sources, effects: Vec<Effect>, follow_ons: Vec<FollowOn>) -> Action {
    Action {
        name: name(called),
        record: name("Ticket"),
        sources,
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects,
        follow_ons,
        published: false,
        sentence: None,
    }
}

fn millis(ms: i128) -> Expr {
    Expr::Literal(Value::Milliseconds(Int::from_i128(ms)))
}

fn timer(called: &str, after: Expr, fires: &str) -> Timer {
    Timer {
        name: name(called),
        record: name("Ticket"),
        when: TimerWhen::Wait { after },
        fires: name(fires),
    }
}

/// How long `beyond` waits: longer than the host will take while the ticket is doomed, and a minute once it is mended.
fn until_beyond() -> Expr {
    let its_status = Expr::Field {
        of: Box::new(Expr::This),
        record: name("Ticket"),
        field: name("status"),
    };
    Expr::If {
        condition: Box::new(Expr::Binary(
            BinaryOp::Equal,
            Box::new(its_status),
            Box::new(status("Doomed")),
        )),
        then: Box::new(millis(PAST_ANY_DEADLINE_MS)),
        otherwise: Box::new(millis(i128::from(MINUTE_MS))),
    }
}

/// The app: `Hold` makes a ticket straight into a timed status, and `Rehold` moves one back to it. `Note` leaves
/// its timers alone. `Expire` and `Reminded` are what the timers fire, and no request here asks for either. `Doom`
/// makes a ticket whose `doom` comes due when an `expiry` would, and `Fall`, which that fires, can't commit
/// until `Mend` has mended it.
pub fn app() -> App {
    const ANY: &[&str] = &["Held", "Released", "Expired", "Doomed", "Mended"];
    let sum = Type::Sum(ANY.iter().map(|one| (name(one), None)).collect());
    let status_field = Field {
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
    };
    let actions = vec![
        action("Hold", Sources::Absent, to_status("Held"), vec![arm("expiry")]),
        action("Rehold", from(&["Released"]), to_status("Held"), vec![arm("expiry")]),
        action(
            "Release",
            from(&["Held"]),
            to_status("Released"),
            vec![cancel("expiry")],
        ),
        action("Remind", from(&["Held"]), vec![], vec![arm("reminder")]),
        action("Quiet", from(&["Held"]), vec![], vec![cancel("reminder")]),
        action("Note", from(ANY), vec![], vec![]),
        action("Expire", from(&["Held"]), to_status("Expired"), vec![]),
        action("Reminded", from(ANY), vec![], vec![]),
        action("Doom", Sources::Absent, to_status("Doomed"), vec![arm("doom")]),
        action("Mend", from(&["Doomed"]), to_status("Mended"), vec![]),
        action("Fall", from(&["Doomed", "Mended"]), vec![], vec![arm("beyond")]),
        action("Passed", from(ANY), vec![], vec![]),
    ];
    let everyone = |who: CallerKind| Statement {
        decision: Decision::Permit,
        who: Who::Caller(who),
        what: What::Moves {
            record: RecordRef(name("Ticket")),
            actions: actions.iter().map(|one| ActionRef(one.name.clone())).collect(),
        },
        condition: None,
    };
    App {
        records: vec![Record {
            name: name("Ticket"),
            fields: vec![status_field],
            status: name("status"),
            status_sentences: BTreeMap::new(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![everyone(CallerKind::AgentForPerson)],
        },
        actions,
        rules: vec![],
        timers: vec![
            timer("expiry", millis(EXPIRY_MS), "Expire"),
            timer("reminder", millis(REMINDER_MS), "Reminded"),
            timer("doom", millis(EXPIRY_MS), "Fall"),
            timer("beyond", until_beyond(), "Passed"),
        ],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

/// What the tickets' actors serve: this app's table, under this bundle and control position.
#[derive(Debug)]
pub struct TicketsApp;
impl MoveTable for TicketsApp {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-tickets".to_owned(),
            control_position: 1,
        }
    }
}

/// The real machine serving that app, as a host makes one.
pub type Tickets = MachineFrom<TicketsApp>;

/// This move on this ticket, under this key.
pub fn move_of(called: &str, ticket: &str, key: &str) -> Vec<u8> {
    let request = MoveRequest {
        action: name(called),
        record: OpaqueId::new(ticket.to_owned()),
        input: vec![],
        principal: Principal::verified(
            CallerKind::AgentForPerson,
            OpaqueId::new("agent-1".to_owned()),
            Some(OpaqueId::new("person-1".to_owned())),
        ),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
    };
    request.to_bytes().expect("a request of this app has a form")
}

/// One timer that is armed and has neither fired, been cancelled or been given up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arming {
    pub armed_at: u64,
    pub due: Time,
}

fn timer_fired_by(action: &Name) -> Option<Name> {
    match action.as_str() {
        "Expire" => Some(name("expiry")),
        "Reminded" => Some(name("reminder")),
        "Fall" => Some(name("doom")),
        "Passed" => Some(name("beyond")),
        _ => None,
    }
}

pub fn is_fire(commit: &CommitRecord) -> bool {
    commit.cause == CommitCause::Move(Cause::TimerFire)
}

pub fn is_give_up(commit: &CommitRecord) -> bool {
    matches!(commit.cause, CommitCause::Kernel(KernelCause::GiveUp { .. }))
}

/// What one more commit leaves live.
fn follow(live: &mut BTreeMap<Name, Arming>, commit: &CommitRecord) {
    if is_fire(commit)
        && let Some(timer) = timer_fired_by(&commit.action)
    {
        live.remove(&timer);
    }
    if let CommitCause::Kernel(KernelCause::GiveUp { arming }) = commit.cause {
        live.retain(|_, one| one.armed_at != arming);
    }
    for follow_on in &commit.follow_ons {
        match follow_on {
            Planned::ArmTimer {
                timer,
                at: Value::Time(due),
                ..
            } => {
                let armed_at = commit.position;
                let due = due.clone();
                live.insert(timer.clone(), Arming { armed_at, due });
            }
            Planned::CancelTimer { timer } => {
                live.remove(timer);
            }
            _ => {}
        }
    }
}

/// The armings a log leaves live.
pub fn live_armings(commits: &[CommitRecord]) -> BTreeMap<Name, Arming> {
    let mut live = BTreeMap::new();
    for commit in commits {
        follow(&mut live, commit);
    }
    live
}

/// Every commit names its actor's next due time: a fire's and a give-up's too, once its arming is gone.
fn each_commit_names_the_next_due_time(where_: &str, commits: &[CommitRecord]) -> Result<(), String> {
    let mut live = BTreeMap::new();
    for commit in commits {
        follow(&mut live, commit);
        let soonest = live.values().map(|one: &Arming| &one.due).min();
        if commit.next_due.as_ref() != soonest {
            return Err(format!(
                "{where_}, {} at position {}: its commit says the actor is next due at {:?}, and what its log leaves live says {soonest:?}",
                commit.action.as_str(),
                commit.position,
                commit.next_due
            ));
        }
    }
    Ok(())
}

/// Moves a seed's workload still has to ask for, each one of these on one of these tickets.
#[derive(Debug)]
pub struct Work {
    pub tickets: &'static [&'static str],
    pub actions: &'static [&'static str],
    pub left: u64,
}

/// One node's committed log of a ticket and the timers beside it.
#[derive(Debug, Default)]
pub struct View {
    pub commits: Vec<CommitRecord>,
    pub timers: Vec<String>,
}

/// A scenario's eyes: the rule on every view of every log, and what it saw go by.
#[derive(Debug, Default)]
pub struct Watching {
    /// The seed's workload, if the scenario has one.
    pub work: Option<Work>,
    /// A log with a live arming must have a timer set beside it (L2-046). A host's give-up leaves a gap here,
    /// until its commit, so a ticket in `may_give_up` is left out, and a scenario looks at it once it has settled.
    pub live_arming_has_its_timer: bool,
    /// Tickets whose every delivery fails, so that the host gives up on them.
    pub may_give_up: BTreeSet<String>,
    /// The longest log each ticket's views have held, the latest among equals.
    pub longest: BTreeMap<String, View>,
    /// When a view first held a fire of this ticket, in simulated ms since the run began.
    pub first_fire_ms: BTreeMap<String, u64>,
    /// When a view first held a give-up of this ticket.
    pub first_give_up_ms: BTreeMap<String, u64>,
    /// The nodes whose views held a fire of this ticket.
    pub fired_on: BTreeMap<String, BTreeSet<u64>>,
    /// Tickets some node unloaded.
    pub unloaded: BTreeSet<String>,
    /// How many runs of a timer began, by ticket.
    pub deliveries: BTreeMap<String, u64>,
    /// How many views have held a live arming and a timer beside it.
    pub timers_seen_beside_armings: u64,
    /// Every request sent by a script or a workload, so a key is never used twice.
    pub keys: u64,
    unread: BTreeSet<(u64, String)>,
    reply: Option<Vec<u8>>,
    not_answered: Option<String>,
    /// The node whose handler last took a message for this ticket.
    ran_on: BTreeMap<String, u64>,
}
impl Watching {
    pub fn with_work(work: Work) -> Self {
        Self {
            work: Some(work),
            ..Self::default()
        }
    }

    pub fn next_key(&mut self) -> String {
        self.keys += 1;
        format!("key-{}", self.keys)
    }

    fn read(&mut self, node: &NodeView<'_>, actor: &str, elapsed_ms: u64) -> Result<bool, String> {
        let (Some(rows), Some(timers)) = (node.rows(actor, LOG_PREFIX)?, node.timers(actor)?) else {
            return Ok(false);
        };
        let where_ = format!("{actor} on node {}", node.id());
        let mut commits = Vec::with_capacity(rows.len());
        for (_, row) in &rows {
            let commit = CommitRecord::from_row(row)
                .map_err(|why| format!("{where_}: a row of its log does not read: {why:?}"))?;
            commits.push(commit);
        }
        each_commit_names_the_next_due_time(&where_, &commits)?;
        if commits.iter().any(is_fire) {
            self.first_fire_ms.entry(actor.to_owned()).or_insert(elapsed_ms);
            self.fired_on.entry(actor.to_owned()).or_default().insert(node.id());
        }
        if commits.iter().any(is_give_up) {
            self.first_give_up_ms.entry(actor.to_owned()).or_insert(elapsed_ms);
        }
        let live = live_armings(&commits);
        if self.live_arming_has_its_timer && !live.is_empty() && !self.may_give_up.contains(actor) {
            if timers.is_empty() {
                return Err(format!(
                    "{where_}: its log leaves {live:?} live and no timer is set beside it"
                ));
            }
            self.timers_seen_beside_armings += 1;
        }
        let longest = self.longest.entry(actor.to_owned()).or_default();
        if commits.len() >= longest.commits.len() {
            *longest = View { commits, timers };
        }
        Ok(true)
    }
}
impl Scenario for Watching {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let work = self.work.as_mut()?;
        work.left = work.left.checked_sub(1)?;
        let ticket = work.tickets[rng.choose(work.tickets.len())];
        let action = work.actions[rng.choose(work.actions.len())];
        let key = format!("work-{}", work.left);
        Some(Request {
            actor: ticket.to_owned(),
            body: move_of(action, ticket, &key),
        })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            Event::Started { node, actor, .. } => {
                self.ran_on.insert(actor.clone(), *node);
            }
            Event::Answered { reply, .. } => self.reply = Some(reply.clone()),
            Event::NotAnswered { error, .. } => self.not_answered = Some(error.clone()),
            Event::Unloaded { actor, .. } => {
                self.unloaded.insert(actor.clone());
            }
            Event::TimerStarted { actor, .. } => {
                *self.deliveries.entry(actor.clone()).or_default() += 1;
            }
            _ => {}
        }
        Ok(())
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        let elapsed_ms = world.elapsed_ms();
        for node in world.nodes() {
            let here: Vec<String> = self
                .unread
                .iter()
                .filter(|(id, _)| *id == node.id())
                .map(|(_, actor)| actor.clone())
                .collect();
            for actor in here {
                if self.read(&node, &actor, elapsed_ms)? {
                    self.unread.remove(&(node.id(), actor));
                }
            }
        }
        Ok(())
    }
}

/// A script stopped on this.
pub fn stopped(sim: &Sim<Tickets>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

pub fn up_nodes(sim: &Sim<Tickets>) -> Vec<u64> {
    sim.world().nodes().iter().map(NodeView::id).collect()
}

/// A request, with no faults drawn and no time passing unless the work needs it, and its answer or what was
/// said in place of one. An `Err` outside is a rule broken on the way.
fn answer_to(
    sim: &mut Sim<Tickets>,
    checks: &mut Watching,
    (from, actor): (u64, &str),
    body: &[u8],
) -> Result<Result<Vec<u8>, String>, Failure> {
    checks.reply = None;
    checks.not_answered = None;
    sim.send(from, actor, body, checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    if checks.reply.is_none() && checks.not_answered.is_none() {
        let up = up_nodes(sim);
        sim.pass(PAST_ANY_LEASE_MS, &up, checks)?;
    }
    if let Some(reply) = checks.reply.take() {
        return Ok(Ok(reply));
    }
    let said = checks.not_answered.take().unwrap_or_else(|| "nothing".to_owned());
    Ok(Err(format!("{actor} was asked from node {from} and said {said}")))
}

/// A request a script needs answered.
fn ask(
    sim: &mut Sim<Tickets>,
    checks: &mut Watching,
    seed: u64,
    to: (u64, &str),
    body: &[u8],
) -> Result<Vec<u8>, Failure> {
    answer_to(sim, checks, to, body)?.map_err(|said| stopped(sim, seed, said))
}

/// A request safe to send twice, once the faults have ended. A node that stopped since or is on its way out may
/// turn it away, so it goes again, from another, with stopped nodes brought back.
pub fn ask_again(
    sim: &mut Sim<Tickets>,
    checks: &mut Watching,
    seed: u64,
    actor: &str,
    body: &[u8],
) -> Result<Vec<u8>, Failure> {
    let mut said = String::new();
    for look in 0..LOOKS {
        sim.quiet(checks)?;
        let up = up_nodes(sim);
        let Some(from) = up.get(look % up.len().max(1)).copied() else {
            return Err(stopped(sim, seed, "no node is up".to_owned()));
        };
        match answer_to(sim, checks, (from, actor), body)? {
            Ok(reply) => return Ok(reply),
            Err(why) => said = why,
        }
    }
    Err(stopped(sim, seed, format!("after {LOOKS} tries: {said}")))
}

/// A move a script needs, which must commit, from this node. Returns its position.
pub fn moved(
    sim: &mut Sim<Tickets>,
    checks: &mut Watching,
    seed: u64,
    (from, ticket): (u64, &str),
    action: &str,
) -> Result<u64, Failure> {
    let key = checks.next_key();
    let reply = ask(sim, checks, seed, (from, ticket), &move_of(action, ticket, &key))?;
    match MoveReply::from_bytes(&reply) {
        Ok(MoveReply::Applied { position }) => Ok(position),
        other => Err(stopped(
            sim,
            seed,
            format!("{action} on {ticket} did not commit: it answered {other:?}"),
        )),
    }
}

/// This ticket's log once it is asked: a request that writes nothing wakes it if it sleeps, and the reply says
/// its holder serves it. A scenario asks only once it has looked at what happened with nothing asking.
pub fn log_when_asked(
    sim: &mut Sim<Tickets>,
    checks: &mut Watching,
    seed: u64,
    ticket: &str,
) -> Result<Vec<CommitRecord>, Failure> {
    let key = checks.next_key();
    ask_again(sim, checks, seed, ticket, &move_of("Look", ticket, &key))?;
    log_where_it_ran(sim, checks, seed, ticket)
}

/// The real log of a ticket, and all of it from before anyone asked. A view is no way to see it: a view can hold a
/// tail lost with its node that no one was answered for, and a node can be lost holding a commit no view read. So a
/// request asks, and a request wakes a ticket that sleeps, which fires what is still due, and a fire that came only
/// then would read as one that came with nothing asking. So nothing in the log may be that new: a commit made once
/// the request came reads no earlier than the asking, less the widest a clock can stand behind.
pub fn log_from_before_asking(
    sim: &mut Sim<Tickets>,
    checks: &mut Watching,
    seed: u64,
    ticket: &str,
) -> Result<Vec<CommitRecord>, Failure> {
    let asked_ms = sim.world().elapsed_ms();
    let log = log_when_asked(sim, checks, seed, ticket)?;
    let could_follow_the_asking = Time(Int::from_i128(i128::from(asked_ms.saturating_sub(WIDEST_SKEW_MS))));
    match log.iter().find(|commit| commit.commit_time >= could_follow_the_asking) {
        None => Ok(log),
        Some(commit) => Err(stopped(
            sim,
            seed,
            format!(
                "{ticket}'s {} at position {}, committed at {:?}, came only once a request asked at {asked_ms} ms: with nothing asking it had not happened",
                commit.action.as_str(),
                commit.position,
                commit.commit_time
            ),
        )),
    }
}

fn log_where_it_ran(
    sim: &Sim<Tickets>,
    checks: &Watching,
    seed: u64,
    ticket: &str,
) -> Result<Vec<CommitRecord>, Failure> {
    let Some(node) = checks.ran_on.get(ticket).copied() else {
        return Err(stopped(sim, seed, format!("{ticket} answered and no handler ran it")));
    };
    let read = {
        let world = sim.world();
        let nodes = world.nodes();
        let view = nodes.iter().find(|view| view.id() == node);
        view.map(|view| view.rows(ticket, LOG_PREFIX))
    };
    let Some(Ok(Some(rows))) = read else {
        return Err(stopped(
            sim,
            seed,
            format!("node {node} has no log of {ticket} to read"),
        ));
    };
    let mut commits = Vec::with_capacity(rows.len());
    for (_, row) in &rows {
        match CommitRecord::from_row(row) {
            Ok(commit) => commits.push(commit),
            Err(why) => {
                return Err(stopped(
                    sim,
                    seed,
                    format!("a row of {ticket}'s log does not read: {why:?}"),
                ));
            }
        }
    }
    Ok(commits)
}

/// The longest log any view of this ticket has held and the timers beside it, as of the last look at it. Nothing
/// asked to see it, so nothing woke it by looking, and an unloaded ticket's database is on no node to read.
pub fn longest_view<'a>(
    sim: &Sim<Tickets>,
    checks: &'a Watching,
    seed: u64,
    ticket: &str,
) -> Result<&'a View, Failure> {
    let no_view = || stopped(sim, seed, format!("no view of {ticket}'s log: nothing tested"));
    checks.longest.get(ticket).ok_or_else(no_view)
}

/// What a ticket that was armed once and left alone must show: its one arming ended in one fire.
pub fn fired_once(sim: &Sim<Tickets>, seed: u64, ticket: &str, commits: &[CommitRecord]) -> Result<(), Failure> {
    let live = live_armings(commits);
    let fires = commits.iter().filter(|commit| is_fire(commit)).count();
    if !live.is_empty() {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{ticket} has {live:?} still live {} ms in, with nothing asking",
                sim.world().elapsed_ms()
            ),
        ));
    }
    if fires != 1 {
        return Err(stopped(
            sim,
            seed,
            format!("{ticket} was armed once and its log holds {fires} fires"),
        ));
    }
    Ok(())
}

/// The faults end, and what they left is over. Only the scheduler's own moves take a version roll under way to
/// its end, and a node it left draining would turn requests away for good.
pub fn settle(sim: &mut Sim<Tickets>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    sim.quiet(checks)?;
    for _ in 0..SETTLING_RUNS {
        if sim.watch().rolls.iter().all(|roll| roll.finished_ms.is_some()) {
            return Ok(());
        }
        sim.run(checks)?;
        sim.quiet(checks)?;
    }
    Err(stopped(
        sim,
        seed,
        format!("a roll had not finished after {SETTLING_RUNS} runs with no faults"),
    ))
}

/// Time passes with nothing asking and no more faults, with nodes kept running as a supervisor would: a stopped
/// node stays stopped through a mere passing of time, and the promise holds while at least one node runs.
pub fn watch(sim: &mut Sim<Tickets>, checks: &mut Watching, ms: u64) -> Result<(), Failure> {
    let mut left = ms;
    while left > 0 {
        let by = left.min(MINUTE_MS);
        left -= by;
        sim.pass(by, &NODES, checks)?;
        sim.quiet(checks)?;
    }
    Ok(())
}

/// The seed's faults, but for a full disk. A due timer on a full disk fails its run and then its retry's own write,
/// spends no retry and runs again at once, with no time passing, so that a drive through it never ends. That is
/// news for whoever owns the pinned runtime.
pub fn faults_here() -> Vec<FaultKind> {
    let on = Options::default().faults.into_iter();
    on.filter(|kind| *kind != FaultKind::DiskFull).collect()
}

/// What a run came to, the failure in it if there was one.
fn ended(sim: &Sim<Tickets>, failure: Option<Failure>) -> Ending {
    match failure {
        Some(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
        None => Ending::passed(sim.trace_hash()),
    }
}

/// A seed's script from its first boot.
pub fn scripted(
    seed: u64,
    options: Options,
    mut checks: Watching,
    script: fn(&mut Sim<Tickets>, &mut Watching, u64) -> Result<(), Failure>,
) -> Ending {
    let mut sim = match Sim::<Tickets>::start(seed, options, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut sim, &mut checks, seed);
    ended(&sim, went.err())
}
