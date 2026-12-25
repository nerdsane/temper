//! `checks/49-group-reads` (S-IR-04, decision 204 (c)): a child's move reads the records of its own entity group and
//! asks a later move of another record there, through the one generator, the one loader, the one loader's checks and
//! the production machine, on a Quint app, through the seam. What this program stands in for is what a shell does: the rows
//! behind one actor's transactions, what its timers heard, and the deliveries it makes of what they heard.
//!
//! The script builds this file against the crates and runs it. Exit 1 is a broken rule, and anything else that
//! stops it exits 2.

use std::collections::BTreeMap;
use std::process::ExitCode;

use temper_check::loader::{BundleFile, load};
use temper_check::loader_checks::{Ceilings, LoaderRefusal, Problem, check_app};
use temper_ir::kinds::App;
use temper_ir::kinds::Sentence;
use temper_ir::kinds::action::{Effect, FollowOn, Require, Target};
use temper_ir::kinds::expr::{BinaryOp, Expr};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::limits::{DESTINATION_DEADLINE_CEILING, POLICY_WORK};
use temper_ir::values::{Int, Name, OpaqueId, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::{CommitRecord, MoveMachine, MoveReply, MoveRequest, RefusedFor, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::policy::Authority;
use temper_kernel::{ActorMachine, DueTimer, MachineError, Row, Txn};
use temper_policy::CedarAuthorizer;
use temper_step::{Planned, TransitionTable};

const SPACE: &str = include_str!("space.qnt");
const PEG: &str = include_str!("peg.qnt");
const SHELF: &str = include_str!("shelf.qnt");
const HALL: &str = include_str!("hall.qnt");
/// The timer the machine sets to run its pending work, an intent among it.
const WAKE: &str = "kernel-wake";

/// What a check here could not do, which is no finding.
struct Stopped(String);

impl From<MachineError> for Stopped {
    fn from(why: MachineError) -> Self {
        Self(format!("the machine could not go on: {why:?}"))
    }
}

/// One actor's rows behind the transaction, and the wake-up its timers last heard.
#[derive(Default)]
struct Seam {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    now_ms: u64,
    wake: Option<(u64, Vec<u8>)>,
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
        if name == WAKE {
            self.wake = Some((deadline_ms, payload.to_vec()));
        }
        Ok(())
    }
    fn cancel_timer(&mut self, name: &str) -> Result<(), MachineError> {
        if name == WAKE {
            self.wake = None;
        }
        Ok(())
    }
}

/// The space `s1`'s actor, which holds its seats and tasks: the production machine serving the app, and the seam it runs on.
struct Group {
    machine: MoveMachine,
    seam: Seam,
    moves: usize,
}

/// What one run of the machine left: its reply to a request, and the commits it wrote.
struct Ran {
    reply: Option<MoveReply>,
    commits: Vec<CommitRecord>,
}

fn name(text: &str) -> Result<Name, Stopped> {
    Name::parse(text).map_err(|why| Stopped(format!("{text} is no name: {why:?}")))
}

fn person() -> Principal {
    Principal::verified(
        CallerKind::Person,
        OpaqueId::new("person".to_string()),
        Some(OpaqueId::new("person".to_string())),
    )
}

/// The fixture through the one generator and the one loader, as an author's file is admitted.
fn loaded(text: &str) -> Result<App, String> {
    let written = text.to_string();
    let files = [BundleFile {
        path: "space.qnt".to_string(),
        text: written,
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    load(&files, &ceilings)
        .map(|admitted| admitted.ir)
        .map_err(|why| format!("{why:?}"))
}

impl Group {
    /// The space's actor under the app's own policy, through the authorizer: its statements let a person make each move and
    /// read each record type, which a child's guard reading its group asks of the authorizer first (S-READ-01).
    fn of(app: &App) -> Self {
        let serving = Serving {
            bundle: "a fixture's bundle".to_string(),
            control_position: 0,
        };
        let authorizer = CedarAuthorizer::new(app, POLICY_WORK.value());
        let machine = MoveMachine::new(TransitionTable::new(app.clone()), serving);
        Self {
            machine: machine.under_policy(Box::new(authorizer), Authority::default()),
            seam: Seam {
                now_ms: 10_000,
                ..Seam::default()
            },
            moves: 0,
        }
    }

    /// What this run wrote to the log, read as commits.
    fn commits_since(&self, before: &BTreeMap<Vec<u8>, Vec<u8>>) -> Result<Vec<CommitRecord>, Stopped> {
        let mut commits = Vec::new();
        for (key, row) in &self.seam.rows {
            if !before.contains_key(key) && key.starts_with(LOG_PREFIX) {
                commits.push(CommitRecord::from_row(row)?);
            }
        }
        Ok(commits)
    }

    /// One request of this move on this record of the group, a second later.
    fn ask(&mut self, set: &str, called: &str, record: &str, input: Vec<(String, Value)>) -> Result<Ran, Stopped> {
        self.seam.now_ms += 1_000;
        self.moves += 1;
        let before = self.seam.rows.clone();
        let request = MoveRequest {
            set: name(set)?,
            action: name(called)?,
            record: OpaqueId::new(record.to_string()),
            input,
            principal: person(),
            key: format!("move-{}", self.moves),
            trace_context: Vec::new(),
            platform_positions: Vec::new(),
            stored_bytes: None,
            only_roles: None,
            standing: CauseStanding::MayChangeApps,
            asked: None,
        };
        let reply = MoveReply::from_bytes(&self.machine.handle(&request.to_bytes()?, &mut self.seam)?)?;
        Ok(Ran {
            reply: Some(reply),
            commits: self.commits_since(&before)?,
        })
    }

    /// The wake-up the machine last set, delivered at its deadline, as the runtime delivers one: it runs the actor's
    /// next pending intent.
    fn wake(&mut self) -> Result<Ran, Stopped> {
        let Some((deadline_ms, payload)) = self.seam.wake.take() else {
            return Ok(Ran {
                reply: None,
                commits: Vec::new(),
            });
        };
        self.seam.now_ms = self.seam.now_ms.max(deadline_ms);
        let before = self.seam.rows.clone();
        let due = DueTimer {
            name: WAKE.to_string(),
            deadline_ms,
            attempt: 0,
            payload,
        };
        self.machine.on_timer(&due, &mut self.seam)?;
        Ok(Ran {
            reply: None,
            commits: self.commits_since(&before)?,
        })
    }
}

/// The one commit of this action that a run applied, or what broke.
fn applied<'a>(said: &str, ran: &'a Ran, action: &str, broken: &mut Vec<String>) -> Option<&'a CommitRecord> {
    let found = ran
        .commits
        .iter()
        .find(|commit| commit.action.as_str() == action && commit.refused.is_none());
    if found.is_none() {
        broken.push(format!(
            "{said} left {:?} and answered {:?}, not an applied {action}",
            ran.commits, ran.reply
        ));
    }
    found
}

/// A request the guard refused, with this sentence, and that wrote nothing.
fn refused_by(said: &str, ran: &Ran, sentence: &str, broken: &mut Vec<String>) {
    let wanted = RefusedFor::Guard {
        sentence: Sentence(sentence.to_string().into()),
    };
    let wrote = ran.commits.iter().any(|commit| !commit.written.is_empty());
    match &ran.reply {
        Some(MoveReply::Refused { reason }) if *reason == wanted && !wrote => {}
        other => broken.push(format!(
            "{said} answered {other:?} with {:?}, not refused: {sentence}",
            ran.commits
        )),
    }
}

/// The intent a commit holds: the move it asks of which record of the group.
fn intent_of(commit: &CommitRecord) -> Vec<(String, String, String)> {
    commit
        .follow_ons
        .iter()
        .filter_map(|one| match one {
            Planned::Intent {
                action,
                on: Some((record, Value::Id { id, .. })),
                ..
            } => Some((
                record.as_str().to_string(),
                id.as_str().to_string(),
                action.as_str().to_string(),
            )),
            _ => None,
        })
        .collect()
}

/// The status a commit wrote of a record.
fn status_written(commit: &CommitRecord, record: &str, id: &str) -> Option<String> {
    let row = commit
        .written
        .iter()
        .find(|written| written.record.as_str() == record && written.id.as_str() == id)?;
    row.fields
        .iter()
        .find_map(|(field, value)| match (field.as_str(), value) {
            ("status", Value::Sum { variant, .. }) => Some(variant.as_str().to_string()),
            _ => None,
        })
}

/// A space with one seat and two tasks, each made by the space's intent: the first move of each runs when its wake-up
/// comes.
fn made(app: &App, broken: &mut Vec<String>) -> Result<Group, Stopped> {
    let mut group = Group::of(app);
    let part = |of: &str| vec![("part".to_string(), Value::Text(of.to_string().into()))];
    applied(
        "the space's open",
        &group.ask("Space", "open", "s1", Vec::new())?,
        "open",
        broken,
    );
    applied(
        "the space's add_seat",
        &group.ask("Space", "add_seat", "s1", part("a"))?,
        "add_seat",
        broken,
    );
    applied(
        "the seat's place, by the space's intent",
        &group.wake()?,
        "place",
        broken,
    );
    for task in ["t", "u"] {
        applied(
            "the space's add_task",
            &group.ask("Space", "add_task", "s1", part(task))?,
            "add_task",
            broken,
        );
        applied("a task's post, by the space's intent", &group.wake()?, "post", broken);
    }
    Ok(group)
}

fn served(app: &App, broken: &mut Vec<String>) -> Result<(), Stopped> {
    let mut group = made(app, broken)?;
    // A seat and a task read their parent: while their space is paused neither moves.
    applied(
        "the space's pause",
        &group.ask("Space", "pause", "s1", Vec::new())?,
        "pause",
        broken,
    );
    let paused = group.ask("Seat", "take", "s1.a", Vec::new())?;
    refused_by(
        "a seat's take while its space is paused",
        &paused,
        "Its space is open.",
        broken,
    );
    let paused = group.ask("Task", "start", "s1.t", Vec::new())?;
    refused_by(
        "a task's start while its space is paused",
        &paused,
        "Its space is open.",
        broken,
    );
    applied(
        "the space's resume",
        &group.ask("Space", "resume", "s1", Vec::new())?,
        "resume",
        broken,
    );
    // Open again, a task starts while a seat of its space, its sibling, is free.
    applied(
        "a task's start in an open space",
        &group.ask("Task", "start", "s1.t", Vec::new())?,
        "start",
        broken,
    );
    // The seat's take asks its parent's noted, which runs as a later move of the group's one actor.
    let taken = group.ask("Seat", "take", "s1.a", Vec::new())?;
    if let Some(commit) = applied("a seat's take in an open space", &taken, "take", broken) {
        let wanted = vec![("Space".to_string(), "s1".to_string(), "noted".to_string())];
        if intent_of(commit) != wanted {
            broken.push(format!(
                "the seat's take asked {:?}, not its parent's noted",
                intent_of(commit)
            ));
        }
    }
    noted_once("the seat's take", &mut group, broken)?;
    // The second task reads its siblings: no seat of its space is free now, so it does not start.
    let after = group.ask("Task", "start", "s1.u", Vec::new())?;
    refused_by(
        "a second task's start with no seat free",
        &after,
        "A seat of its space is free.",
        broken,
    );
    Ok(())
}

/// The space's noted, run by the wake-up its seat's take left, writes its count as 1.
fn noted_once(after: &str, group: &mut Group, broken: &mut Vec<String>) -> Result<(), Stopped> {
    let noted = group.wake()?;
    if let Some(commit) = applied(
        &format!("the space's noted, by {after}'s intent"),
        &noted,
        "noted",
        broken,
    ) {
        let space = commit.written.iter().find(|written| written.record.as_str() == "Space");
        let count = space.and_then(|written| written.fields.iter().find(|(field, _)| field.as_str() == "noted"));
        if count.map(|(_, value)| value) != Some(&Value::Int(Int::from_i128(1))) {
            broken.push(format!(
                "the space's noted after {after} wrote {count:?} of its count, not 1"
            ));
        }
    }
    Ok(())
}

/// A child's intent on its sibling, on the production machine only: a task's claim names a seat of its space by the
/// input its caller gives, and asks that seat's take. Admission's explorer offers an id input of a child type only
/// root-shaped slot ids, so it never runs the claim on a seat of a space (docs/NOT-WIRED.md): this runs the same app
/// with the move added.
fn served_with_a_sibling_intent(broken: &mut Vec<String>) -> Result<(), Stopped> {
    let claims = SPACE
        .replacen(
            "    { name: \"start\", from: Statuses([Waiting]) },\n",
            "    { name: \"start\", from: Statuses([Waiting]) },\n    { name: \"claim\", from: Statuses([Waiting, Running]) },\n",
            1,
        )
        .replacen(
            "  pure def post_guard",
            "  type ClaimIn = { seat: seat_record::SeatId }\n  pure def claim_guard(v: View, i: ClaimIn, c: Ctx): bool =\n    \
             require(v.seat_record_rows.keys().contains(i.seat), \"The seat is its space's.\")\n  pure def claim_apply(v: View, \
             i: ClaimIn, c: Ctx): Move[Row, Do, Msg, Ask] = {\n    next: v.self,\n    follow: [IntentOnChild({ child: i.seat, msg: \
             DoTake(Nothing) })],\n  }\n  pure def post_guard",
            1,
        )
        .replacen("moves: [\"post\", \"start\"]", "moves: [\"post\", \"start\", \"claim\"]", 1);
    let added = ["\"claim\", from", "claim_apply", "\"start\", \"claim\"]"];
    if !added.iter().all(|one| claims.contains(one)) {
        broken.push("a sibling's intent: the fixture's text no longer holds what this changes".to_string());
        return Ok(());
    }
    let app = loaded(&claims).map_err(|why| Stopped(format!("the one loader refused the claim: {why}")))?;
    let mut group = made(&app, broken)?;
    let seat = Value::Id {
        record: name("Seat")?,
        id: OpaqueId::new("s1.a".to_string()),
    };
    let claimed = group.ask("Task", "claim", "s1.t", vec![("seat".to_string(), seat)])?;
    if let Some(commit) = applied("a task's claim of its sibling seat", &claimed, "claim", broken) {
        let wanted = vec![("Seat".to_string(), "s1.a".to_string(), "take".to_string())];
        if intent_of(commit) != wanted {
            broken.push(format!(
                "a task's claim asked {:?}, not its seat's take",
                intent_of(commit)
            ));
        }
    }
    let taken = group.wake()?;
    if let Some(commit) = applied("the seat's take, by the task's intent", &taken, "take", broken)
        && status_written(commit, "Seat", "s1.a").as_deref() != Some("Taken")
    {
        broken.push(format!(
            "the seat's take wrote {:?}, not its seat Taken",
            commit.written
        ));
    }
    noted_once("the task's claim", &mut group, broken)
}

/// The key of the seat's take's lookup of its space's table, which the loader writes as the parent of the move's own
/// id. This reads it from the IR, so this file names no form main's IR lacks, and builds on main.
fn parent_id(app: &App) -> Result<Expr, Stopped> {
    fn key_of_space(expr: &Expr, found: &mut Option<Expr>) {
        if let Expr::Binary(BinaryOp::Get, table, key) = expr
            && matches!(table.as_ref(), Expr::Table(record) if record.as_str() == "Space")
        {
            *found = Some(key.as_ref().clone());
        }
        expr.parts().into_iter().for_each(|part| key_of_space(part, found));
    }
    let take = app.action(&name("Seat")?, &name("take")?);
    let mut found = None;
    take.into_iter()
        .flat_map(|take| &take.guard)
        .for_each(|link| key_of_space(&link.condition, &mut found));
    match found {
        Some(key) if format!("{key:?}") == "Unary(ParentOf, OwnId)" => Ok(key),
        other => Err(Stopped(format!(
            "a seat's take looks its space up by {other:?}, not by its own id's parent"
        ))),
    }
}

/// What the loaded IR says of the group's reads and intents, which the step, the explorer and the prover all read.
fn reads_in_the_ir(app: &App, broken: &mut Vec<String>) -> Result<(), Stopped> {
    let parent_id = parent_id(app)?;
    let of_the_parent = Expr::Binary(
        BinaryOp::Get,
        Box::new(Expr::Table(name("Space")?)),
        Box::new(parent_id.clone()),
    );
    let start = app.action(&name("Task")?, &name("start")?);
    let take = app.action(&name("Seat")?, &name("take")?);
    let (Some(start), Some(take)) = (start, take) else {
        return Err(Stopped("the loaded fixture has no Task start or Seat take".to_string()));
    };
    let reads = |links: &[Require], part: &Expr| links.iter().any(|link| holds(&link.condition, part));
    if !reads(&start.guard, &of_the_parent) || !reads(&take.guard, &of_the_parent) {
        broken.push("a child's guard does not read its parent's record by the parent's id".to_string());
    }
    if !reads(&start.guard, &Expr::Table(name("Seat")?)) {
        broken.push("a task's guard does not read its group's seats".to_string());
    }
    let parent_target = Target::Child {
        record: name("Space")?,
        id: parent_id,
    };
    if !take
        .follow_ons
        .iter()
        .any(|one| matches!(one, FollowOn::Intent { on, .. } if *on == parent_target))
    {
        broken.push(format!(
            "a seat's take holds {:?}, not an intent on its parent",
            take.follow_ons
        ));
    }
    Ok(())
}

/// Does this expression hold that one, anywhere inside it?
fn holds(expr: &Expr, part: &Expr) -> bool {
    expr == part || expr.parts().into_iter().any(|inner| holds(inner, part))
}

/// What the one loader refuses of the parent's id, which only a lookup of its parent's table and an intent's target
/// take, in a child's move: asked of in a guard, an intent of a sibling's move on it, which its checks refuse in the IR
/// it reads, and a root's, which names no parent.
fn refused_forms(broken: &mut Vec<String>) {
    let free = "      \"A seat of its space is free.\"\n    ),\n";
    let compared = SPACE.replacen(
        free,
        &format!("{free}    require(v.space_record_rows.keys().contains(parent_of(v.id)), \"Its space is there.\"),\n"),
        1,
    );
    let sibling = SPACE.replacen(
        "status: Running }, follow: [] }",
        "status: Running }, follow: [IntentOnChild({ child: parent_of(v.id), msg: DoTake(Nothing) })] }",
        1,
    );
    let root = SPACE.replacen(
        "next: { ...v, self: { ...v.self, status: Paused } },\n    follow: [],",
        "next: { ...v, self: { ...v.self, status: Paused } },\n    follow: [IntentOnChild({ child: parent_of(v.id), msg: DoPlace(Nothing) })],",
        1,
    );
    let checks = "ParentIdOutsideALookup";
    for (said, text, refusal) in [
        ("a guard that asks whether the parent's id is a key", compared, checks),
        ("an intent of a sibling's move on the parent's id", sibling, checks),
        ("a root's move that names its parent", root, "ParentOfOutsideAChild"),
    ] {
        if text == SPACE {
            broken.push(format!("{said}: the fixture's text no longer holds what this changes"));
            continue;
        }
        match loaded(&text) {
            Err(why) if why.contains(refusal) => {}
            Err(why) => broken.push(format!("{said} was refused, but as {why}, not {refusal}")),
            Ok(_) => broken.push(format!("{said} was admitted")),
        }
    }
}

/// What the one loader's checks refuse of the parent's id in the IR, whatever skin wrote it: in a rule, as the record a
/// write sets, as the key of a sibling's table, and in a root's move.
fn refused_ir(app: &App, broken: &mut Vec<String>) -> Result<(), Stopped> {
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    if let Err(why) = check_app(app, &ceilings) {
        broken.push(format!("the loaded fixture is refused as IR: {why:?}"));
        return Ok(());
    }
    let parent = parent_id(app)?;
    let parent_id = || parent.clone();
    let lookup = |table: &str| -> Result<Expr, Stopped> {
        let read = Expr::Binary(
            BinaryOp::Get,
            Box::new(Expr::Table(name(table)?)),
            Box::new(parent_id()),
        );
        Ok(Expr::Field {
            of: Box::new(read),
            record: name(table)?,
            field: name("status")?,
        })
    };
    let link = |condition: Expr| Require {
        condition: Expr::Binary(BinaryOp::Equal, Box::new(condition.clone()), Box::new(condition)),
        sentence: Sentence("It reads.".to_string().into()),
    };
    let (task, start, space, pause) = (name("Task")?, name("start")?, name("Space")?, name("pause")?);
    let mut cases: Vec<(&str, App)> = Vec::new();
    let mut in_a_rule = app.clone();
    in_a_rule.rules.push(Rule {
        name: name("reads_a_parent")?,
        sentence: Sentence("A rule reads a parent.".to_string().into()),
        form: RuleForm::CrossRecord {
            holds: Expr::Binary(BinaryOp::Equal, Box::new(lookup("Space")?), Box::new(lookup("Space")?)),
        },
        helper_facts: Vec::new(),
        proof_steps: Vec::new(),
        leads_to_outline: Vec::new(),
    });
    cases.push(("a rule that reads the parent's id", in_a_rule));
    let mut set_to_it = app.clone();
    if let Some(action) = set_to_it
        .actions
        .iter_mut()
        .find(|one| one.record == task && one.name == start)
    {
        let parent = Target::Child {
            record: space.clone(),
            id: parent_id(),
        };
        action.effects.push(Effect::Set {
            on: parent,
            field: name("noted")?,
            value: Expr::Literal(Value::Int(Int::from_i128(0))),
        });
        cases.push(("a write to the parent by its id", set_to_it));
    }
    let mut of_a_sibling = app.clone();
    if let Some(action) = of_a_sibling
        .actions
        .iter_mut()
        .find(|one| one.record == task && one.name == start)
    {
        action.guard.push(link(lookup("Seat")?));
        cases.push(("the parent's id as the key of a sibling's table", of_a_sibling));
    }
    let mut of_a_root = app.clone();
    if let Some(action) = of_a_root
        .actions
        .iter_mut()
        .find(|one| one.record == space && one.name == pause)
    {
        action.guard.push(link(lookup("Space")?));
        cases.push(("a root's move that reads its parent", of_a_root));
    }
    if cases.len() != 4 {
        broken.push(format!(
            "only {} of the four IR cases could be made from the fixture",
            cases.len()
        ));
    }
    for (said, app) in cases {
        match check_app(&app, &ceilings) {
            Err(LoaderRefusal {
                problem: Problem::ParentIdOutsideALookup,
                ..
            }) => {}
            Err(other) => broken.push(format!("{said} was refused as {other:?}, not ParentIdOutsideALookup")),
            Ok(()) => broken.push(format!("{said} was admitted")),
        }
    }
    Ok(())
}

/// A peg a request makes: under an id that names its board it is made, and its ping asks its board's pinged, which runs
/// as a later move of the board's actor; under an id that names no board, none is made, so no peg stands as an actor of
/// its own with no parent in it, and a later move there is not found.
fn pegs(broken: &mut Vec<String>) -> Result<(), Stopped> {
    let app = loaded(PEG).map_err(|why| Stopped(format!("the one loader refused the pegs: {why}")))?;
    let mut alone = Group::of(&app);
    let rootless = alone.ask("Peg", "put", "p1", Vec::new())?;
    let wrote = rootless.commits.iter().any(|commit| !commit.written.is_empty());
    match &rootless.reply {
        Some(MoveReply::Refused {
            reason: RefusedFor::CouldNotRun { why },
        }) if why == "NotAChildId" && !wrote => {}
        other => broken.push(format!(
            "a peg's put under p1, an id that names no board, answered {other:?} with {:?}, not refused as no child's id",
            rootless.commits
        )),
    }
    // A later move under such an id finds no record, as S-COMMIT-04 answers any move but a make on an absent id.
    let later = alone.ask("Peg", "ping", "p1", Vec::new())?;
    match &later.reply {
        Some(MoveReply::Refused {
            reason: RefusedFor::NoSuchRecord,
        }) if later.commits.iter().all(|commit| commit.written.is_empty()) => {}
        other => broken.push(format!(
            "a peg's ping under p1 answered {other:?} with {:?}, not refused as not found",
            later.commits
        )),
    }
    let mut board = Group::of(&app);
    applied(
        "the board's set_up",
        &board.ask("Board", "set_up", "b1", Vec::new())?,
        "set_up",
        broken,
    );
    applied(
        "a peg's put under its board's id",
        &board.ask("Peg", "put", "b1.p", Vec::new())?,
        "put",
        broken,
    );
    let pinged = board.ask("Peg", "ping", "b1.p", Vec::new())?;
    if let Some(commit) = applied("a peg's ping", &pinged, "ping", broken) {
        let wanted = vec![("Board".to_string(), "b1".to_string(), "pinged".to_string())];
        if intent_of(commit) != wanted {
            broken.push(format!("a peg's ping asked {:?}, not its board's pinged", intent_of(commit)));
        }
    }
    applied("the board's pinged, by its peg's intent", &board.wake()?, "pinged", broken);
    Ok(())
}

/// A book's lend reads the other books of its shelf, its own type's records in its group: one book of a shelf is lent
/// at a time, and once it is given back the next is lent.
fn shelves(broken: &mut Vec<String>) -> Result<(), Stopped> {
    let app = match loaded(SHELF) {
        Ok(app) => app,
        Err(why) => {
            broken.push(format!("the one loader refused a book's move that reads its shelf's books: {why}"));
            return Ok(());
        }
    };
    let mut shelf = Group::of(&app);
    let part = |of: &str| vec![("part".to_string(), Value::Text(of.to_string().into()))];
    applied("the shelf's put_up", &shelf.ask("Shelf", "put_up", "s1", Vec::new())?, "put_up", broken);
    for book in ["a", "b"] {
        applied("the shelf's shelve", &shelf.ask("Shelf", "shelve", "s1", part(book))?, "shelve", broken);
    }
    applied("a book's lend", &shelf.ask("Book", "lend", "s1.a", Vec::new())?, "lend", broken);
    // Another shelf is a group of its own, in an actor of its own, so its book is lent while s1's is.
    let mut other = Group::of(&app);
    applied("another shelf's put_up", &other.ask("Shelf", "put_up", "s2", Vec::new())?, "put_up", broken);
    applied("another shelf's shelve", &other.ask("Shelf", "shelve", "s2", part("a"))?, "shelve", broken);
    applied("a book of another shelf's lend", &other.ask("Book", "lend", "s2.a", Vec::new())?, "lend", broken);
    let second = shelf.ask("Book", "lend", "s1.b", Vec::new())?;
    refused_by(
        "a second book's lend while the first is lent",
        &second,
        "One book of a shelf is lent at a time.",
        broken,
    );
    applied("the first book's bring_back", &shelf.ask("Book", "bring_back", "s1.a", Vec::new())?, "bring_back", broken);
    applied("the second book's lend, the first back", &shelf.ask("Book", "lend", "s1.b", Vec::new())?, "lend", broken);
    Ok(())
}

/// A room's guard counts the seats of its whole hall, every room's (S-IR-04: the group's records): with three seats in
/// a hall, no room adds a fourth, though the room asked has one.
fn halls(broken: &mut Vec<String>) -> Result<(), Stopped> {
    let app = loaded(HALL).map_err(|why| Stopped(format!("the one loader refused the hall: {why}")))?;
    let mut hall = Group::of(&app);
    let part = |of: &str| vec![("part".to_string(), Value::Text(of.to_string().into()))];
    applied("the hall's build", &hall.ask("Hall", "build", "h1", Vec::new())?, "build", broken);
    for room in ["a", "b"] {
        applied("the hall's add_room", &hall.ask("Hall", "add_room", "h1", part(room))?, "add_room", broken);
    }
    for (room, seat) in [("h1.a", "a"), ("h1.a", "b"), ("h1.b", "a")] {
        applied("a room's add_seat", &hall.ask("Room", "add_seat", room, part(seat))?, "add_seat", broken);
    }
    let fourth = hall.ask("Room", "add_seat", "h1.b", part("b"))?;
    refused_by("a fourth seat in the hall", &fourth, "A hall seats three at most.", broken);
    Ok(())
}

/// A spawn's id names the spawning record as its parent, as `child_id(v.id, part)` builds it (S-COMMIT-04: a child of a
/// group has an id that includes its parent's): a hall that spawns a room under another hall's id, or under its own
/// room's, is refused by the one loader, or else the machine stores that room in the hall's actor under an id that
/// names another record as its parent.
fn spawns_under_its_own_id(broken: &mut Vec<String>) -> Result<(), Stopped> {
    let room = "put(child_id(v.id, i.part), { status: room_record::Open })";
    let hall_input = "  type PartIn = { part: str }\n\n  pure val record: RecordDecl = { name: \"Hall\"";
    let foreign = HALL
        .replacen(hall_input, &hall_input.replace("{ part: str }", "{ part: str, under: HallId }"), 1)
        .replacen(room, &room.replace("child_id(v.id,", "child_id(i.under,"), 1);
    let nested = HALL.replacen(room, &room.replace("child_id(v.id,", "child_id(child_id(v.id, i.part),"), 1);
    let under = Value::Id {
        record: name("Hall")?,
        id: OpaqueId::new("h2".to_string()),
    };
    for (said, text, input) in [
        ("under another hall's id", foreign, Some(under)),
        ("under its own room's id", nested, None),
    ] {
        if !text.contains("child_id(i.under,") && !text.contains("child_id(child_id(") {
            broken.push(format!("a spawn {said}: the fixture's text no longer holds what this changes"));
            continue;
        }
        let app = match loaded(&text) {
            Err(why) if why.contains("SpawnsNonChild") => continue,
            Err(why) => {
                broken.push(format!("a hall's spawn of a room {said} was refused as {why}, not SpawnsNonChild"));
                continue;
            }
            Ok(app) => app,
        };
        let mut hall = Group::of(&app);
        applied("the hall's build", &hall.ask("Hall", "build", "h1", Vec::new())?, "build", broken);
        let mut given = vec![("part".to_string(), Value::Text("x".to_string().into()))];
        given.extend(input.map(|under| ("under".to_string(), under)));
        let ran = hall.ask("Hall", "add_room", "h1", given)?;
        let stored: Vec<&str> = ran
            .commits
            .iter()
            .flat_map(|commit| &commit.written)
            .filter(|written| written.record.as_str() == "Room")
            .map(|written| written.id.as_str())
            .collect();
        broken.push(format!(
            "a hall's spawn of a room {said} was admitted, and the machine stored Room {stored:?} in h1's actor"
        ));
    }
    Ok(())
}

fn check(broken: &mut Vec<String>) -> Result<(), Stopped> {
    let app = match loaded(SPACE) {
        Ok(app) => app,
        Err(why) => {
            broken.push(format!(
                "the one loader refused a child's move that reads its group and asks a move there: {why}"
            ));
            return Ok(());
        }
    };
    reads_in_the_ir(&app, broken)?;
    refused_forms(broken);
    refused_ir(&app, broken)?;
    served(&app, broken)?;
    served_with_a_sibling_intent(broken)?;
    pegs(broken)?;
    shelves(broken)?;
    halls(broken)?;
    spawns_under_its_own_id(broken)
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    if let Err(Stopped(why)) = check(&mut broken) {
        eprintln!("group-reads: {why}");
        return ExitCode::from(2);
    }
    for line in &broken {
        println!("group-reads: {line}");
    }
    if broken.is_empty() {
        println!("group-reads: ok");
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
