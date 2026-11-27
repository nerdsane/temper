//! Each move a node's actor commits is told once as a typed view, from that commit, holding no record's field value
//! (S-DOOR-09, the per-move span of S-OBSERVE-03 that the operator's monitors read; Rita's approval of typed non-secret
//! telemetry, 24 November 2026). When the runtime confirms a commit, the node that confirmed it says one `move` line for
//! each move the commit made, as serve's node writes it for its collector, and the simulator keeps what each node said
//! (`Sim::node_said`).
//!
//! The run's first tenant installs the cards (scenarios/suite/apps/carried.qnt), whose `note` field the import action
//! writes from its input, through the front, by the storm's own setup with the seed's faults held, and the faults then
//! begin (`Run::start_set_up_before_the_faults`, decision 207). Under the seed's faults, through the fronts the client's
//! tries choose: `CARDS` cards are brought in open (`bring_in`), each with a note holding `PLANTED`, and each with times
//! long past, so its timer on Open is due at once and the kernel's own `late` move (a timer's fire) may commit beside
//! the callers'; every second card is then finished, from Open or Late, so moves apply that change a status. One more
//! card is brought in done and asked to finish, which its app refuses for its status, so that request commits nothing.
//! A wait is also opened and poked in each tenant's own waits app, so moves apply that keep a status (a poke leaves its
//! wait waiting), and the run holds several apps with moves, each by the id the kernel drew for it: hex, which may start
//! with a digit (such an app was once told nothing). Then the run goes on, faults and all, until those waits are past
//! their timer, so the kernel's own lapse moves may commit and be told too. Each move is asked under its own key, again
//! while a front tells it no end (no answer, a 503, or a 202 still under way), at most `ASKS` times.
//!
//! Safety is judged under the faults, liveness after them (t-v2-dst-liveness, Sesh and Rita, hub chat, 21 November
//! 2026). A seed's faults can keep every move of the workload from its end: on seed 5 at a5f97455 no card's or wait's
//! commit was confirmed at all, red and green alike, so no line could be judged and the seed tested nothing. So the
//! faults then stop (`Sim::quiet`, its row in checks/dst-guards/fault-free.txt names S-DOOR-09), each move no ask under
//! them ended is asked again under its key, `ASKS` times, in the order it was first asked, and the run goes on past the
//! timer of any wait opened then. Every move must end there, and each app the workload moves (the cards, and each
//! tenant's waits) must have had a move its caller was told committed, under the faults or once quiet, or the run fails
//! as not live. The lines are judged once, after all this, and every line is held to everything below, whether it was
//! said under the faults or once quiet.
//!
//! What it holds the run to, line by line, of every `move` line any node said:
//! - at least one was said;
//! - each is `move` and then `label=value` words, each label once, the labels exactly the view's: `trace_id`, `span_id`,
//!   `start_unix_nano`, `end_unix_nano`, `app_id`, `title` and `name.` (its span's name, the record type and the
//!   action again), `entity_type`, `entity_id`, `temper.action`, `temper.position`, `temper.principal`, `success`, `temper.outcome`, `factory.transition_ms`, and only
//!   these beside them:
//!   `parent_span_id`, `temper.from_status`, `temper.to_status`;
//! - none tells a move of `kernel_commit`, the kernel's own record type, which no app declares;
//! - none holds `PLANTED` anywhere, the one text value the workload writes into records, and some line tells a move
//!   whose commit wrote it;
//! - its app is one the run installed, and its record's actor's log, as some node's disk or the bucket's files hold it,
//!   holds a commit at its position (one below the earliest any of them holds was compacted away, and is passed over),
//!   and it is that commit's move: its action and record, applied or refused as it says (`success`, and
//!   `temper.outcome` is `applied` exactly when it applied), starting at the commit's time in milliseconds times
//!   1,000,000 and ending no earlier, its from-status the status the record's last earlier applied commit wrote (none
//!   before a first move, one its app declares from no status: an open, a bring-in), its to-status the status the
//!   commit wrote, only if it applied (both judged for the cards and the waits, whose statuses the run reads off their
//!   apps), and `factory.transition_ms` the commit's time;
//! - its ids are lower-case hex, 32 digits a trace's and 16 a span's; with the commit's traceparent its trace and parent
//!   span are that traceparent's, and with none it has no parent span and both ids are drawn from the SHA-256 of the
//!   actor's name and the position, big-endian, a trace's the digest's first 16 bytes and a span's its last 8, so a
//!   commit told again is told the same;
//! - no two lines, on any node, name the same actor and position;
//! - no line tells the refused finish;
//! - each app a move of which its caller was told committed (a 200) has at least one line.
//!
//! Exactly once is not held: a node that crashes between a confirmation and its line loses that line, so not every
//! commit has one. No request through a front carries a traceparent today (the shell asks with none), so the traceparent
//! case is judged only if a commit holds one. A refused move's code is not matched against the refusal's own: main has
//! no word for each refusal below the API for a scenario to read.
//!
//! It claims nothing (docs/DST-CLAIMS.md): S-DOOR-09's route is structure, and S-OBSERVE-03's dst route asks of the
//! event what this does not judge, its field values and principal and its replay from the log.

use std::collections::{BTreeMap, BTreeSet};

use crate::client::To;
use crate::suite::apps::{self, Place};
use crate::suite::storm::Run;
use crate::{Ending, Entry};
use temper_ir::hash::sha256;
use temper_ir::kinds::App;
use temper_ir::kinds::action::Sources;
use temper_ir::kinds::principal::CallerKind;
use temper_ir::values::{Name, Value};
use temper_kernel::commit::CommitRecord;
use temper_kernel::log::LOG_PREFIX;
use temper_sim::{Failure, NodeView, Rows};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "moves_are_told_once_as_typed_views",
    run: moves_are_told_once_as_typed_views,
}];

/// The text each note holds, which no line may.
const PLANTED: &str = "PLANTED-SECRET-7f3a";
/// The cards' record type, and the waits' each tenant's own app holds.
const CARD: &str = "Card";
const WAIT: &str = "Wait";
/// How many cards the run brings in open and moves.
const CARDS: usize = 4;
/// A card's carried times, in milliseconds since the epoch: long before any commit of the run, each card's its own, its
/// entry into Open before its last move, so its timer on Open is due when it comes in.
const FIRST_AT: u64 = 1_000;
const ENTERED_AFTER_FIRST: u64 = 2_000;
const LAST_AFTER_FIRST: u64 = 4_000;
/// One card's times from the next's.
const APART: u64 = 10_000;
/// How many times a request the front told nothing (a 503, or no answer) is asked again under its key.
const ASKS: usize = 3;
/// How far past their open the run goes on, on its clock, so the waits left waiting are past their 30 s timer.
const PAST_THE_TIMER_MS: u64 = 45_000;
/// How many steps the run takes between looks at its clock, and how many such stretches at most.
const STRETCH: usize = 200;
const STRETCHES: usize = 40;

/// The labels every `move` line holds, and those it may hold beside them.
const ALWAYS: [&str; 15] = [
    "trace_id",
    "span_id",
    "start_unix_nano",
    "end_unix_nano",
    "app_id",
    "title",
    "name.",
    "entity_type",
    "entity_id",
    "temper.action",
    "temper.position",
    "temper.principal",
    "success",
    "temper.outcome",
    "factory.transition_ms",
];
const SOMETIMES: [&str; 3] = ["parent_span_id", "temper.from_status", "temper.to_status"];
/// The record type of the kernel's own commits, which no app declares and no line tells.
const KERNEL_SET: &str = "kernel_commit";

/// A card's import input: how it comes in, its note, and its carried times, the `n`th card's.
fn brought(into: &str, note: &str, n: usize) -> Vec<(String, Value)> {
    let first = u64::try_from(n)
        .unwrap_or(u64::MAX)
        .saturating_mul(APART)
        .saturating_add(FIRST_AT);
    let time = |ms: u64| apps::int(i128::from(ms));
    vec![
        ("into".to_owned(), apps::text(into)),
        ("note".to_owned(), apps::text(note)),
        ("first_at".to_owned(), time(first)),
        ("last_at".to_owned(), time(first.saturating_add(LAST_AFTER_FIRST))),
        ("entered_at".to_owned(), time(first.saturating_add(ENTERED_AFTER_FIRST))),
    ]
}

pub fn moves_are_told_once_as_typed_views(seed: u64) -> Ending {
    let (cards, waits) = match apps::carried().and_then(|cards| apps::waits().map(|waits| (cards, waits))) {
        Ok(loaded) => loaded,
        Err(why) => return Ending::failed(String::new(), why),
    };
    let declared = cards.app.clone();
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![("carried", cards)]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = told(&mut run, seed, (&declared, &waits.app)).err();
    run.ended(failure)
}

fn told(run: &mut Run, seed: u64, (cards, waits): (&App, &App)) -> Result<(), Failure> {
    let Some(place) = run.more.first().copied().flatten() else {
        return Err(failed(run, "nothing tested: the cards were not installed".to_owned()));
    };
    let mut asked = Asked::default();
    let ids: Vec<String> = (0..CARDS).map(|at| format!("tc-{seed}-{at}")).collect();
    for (at, id) in ids.iter().enumerate() {
        let note = format!("{PLANTED}-{id}");
        asked.ask(run, place, (CARD, id, "bring_in"), brought("open", &note, at))?;
    }
    // Every second card finished, from Open, or from Late if its timer, due when it came in, fired first.
    for (at, id) in ids.iter().enumerate() {
        if at.checked_rem(2) == Some(1) {
            asked.ask(run, place, (CARD, id, "finish"), vec![])?;
        }
    }
    let refused = format!("tc-{seed}-refused");
    let note = format!("{PLANTED}-{refused}");
    asked.ask(run, place, (CARD, &refused, "bring_in"), brought("done", &note, CARDS))?;
    let mut finish_told = asked.ask(run, place, (CARD, &refused, "finish"), vec![])?;
    // A wait opened and poked in each tenant's own waits app too, so a move keeps a status, and the run holds several
    // apps with moves, each by an id the kernel drew: an id that starts with a digit was once told nothing.
    let base: Vec<Place> = run.places.iter().filter_map(|tenant| tenant.waits).collect();
    let opened_ms = run.sim.world().elapsed_ms();
    for tenant in &base {
        let id = format!("tw-{seed}-base");
        for action in ["open", "poke"] {
            asked.ask(run, *tenant, (WAIT, &id, action), vec![])?;
        }
    }
    // The run goes on under its faults until the waits left waiting are past their timer.
    past_their_timer(run, opened_ms)?;
    // Liveness after the faults: a seed's faults can keep every move of the workload from its end (seed 5 at a5f97455:
    // no app record's commit was confirmed at all, so no line could be judged), so once they stop each move no ask ended
    // is asked again under its key, in the order it was first asked, and must end; and then the run goes past the
    // timer of any wait opened now.
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    let again = std::mem::take(&mut asked.open);
    let quiet_ms = run.sim.world().elapsed_ms();
    let mut not_ended = vec![];
    for (at, (set, id, action, input)) in &again {
        let told = moved(run, *at, (set, id, action), input.clone())?;
        asked.told(*at, told);
        if *at == place && *id == refused && *action == "finish" {
            finish_told = told;
        }
        if !ended(told) {
            not_ended.push(format!("{set} {id} {action} (told {told:?})"));
        }
    }
    if !again.is_empty() {
        past_their_timer(run, quiet_ms)?;
    }
    if !not_ended.is_empty() {
        return Err(failed(
            run,
            format!(
                "not live: asked {ASKS} times under the faults and {ASKS} once quiet, under its key, no front ended {}",
                not_ended.join(", ")
            ),
        ));
    }
    // Every app the workload moves had a move told committed, under the faults or once quiet, so each is judged below.
    if let Some(none) = base
        .iter()
        .chain([&place])
        .find(|one| !asked.committed.contains(&one.app))
    {
        return Err(failed(
            run,
            format!(
                "nothing tested: no move of app {:032x} was told committed, under the faults or once quiet",
                none.app
            ),
        ));
    }
    let declared: Vec<(Place, &App)> = base
        .iter()
        .map(|tenant| (*tenant, waits))
        .chain([(place, cards)])
        .collect();
    let judged = judged(run, place, &declared, &refused)?;
    let committed = &asked.committed;
    let digits = |id: u128| format!("{id:032x}").starts_with(|first: char| first.is_ascii_digit());
    // Every app a move of which its caller was told committed (200, a receipt the kernel gives only for a confirmed
    // commit) has at least one line, whatever its id starts with.
    for app_id in committed {
        if judged.by_app.get(app_id).copied().unwrap_or_default() == 0 {
            return Err(failed(
                run,
                format!(
                    "app {app_id:032x} (its id starts with a digit: {}) had a move told committed, and no node said a \
                     move line of it: {:?} lines by app",
                    digits(*app_id),
                    judged.by_app
                ),
            ));
        }
    }
    let digit_apps = committed.iter().filter(|app_id| digits(**app_id)).count();
    eprintln!(
        "note: seed {seed}: {} moves asked again once quiet; {} apps with a move told committed, {digit_apps} of them \
         by an id that starts with a digit; {} move lines judged, {} on a compacted position, {} keeping a status, {} \
         changing one, {} of the kernel's timers, {} telling a note's move; the refused finish was told {finish_told:?}",
        again.len(),
        committed.len(),
        judged.lines,
        judged.compacted,
        judged.kept,
        judged.changed,
        judged.fired,
        judged.noted
    );
    if judged.noted == 0 {
        return Err(failed(
            run,
            format!(
                "nothing tested: of {} move lines none told a move that wrote a note",
                judged.lines
            ),
        ));
    }
    Ok(())
}

/// The run goes on, faults and all while they are on, until it is `PAST_THE_TIMER_MS` on its clock past `from_ms`.
fn past_their_timer(run: &mut Run, from_ms: u64) -> Result<(), Failure> {
    for _ in 0..STRETCHES {
        if run.sim.world().elapsed_ms() >= from_ms.saturating_add(PAST_THE_TIMER_MS) {
            break;
        }
        run.steps(STRETCH)?;
    }
    Ok(())
}

/// A move of the workload: its record's type and id, its action, and its input.
type Move = (&'static str, String, &'static str, Vec<(String, Value)>);

/// What the workload's moves were told: each app a move of which its caller was told committed (200), and each move no
/// ask ended, by its app's place, to be asked again under its key once the run is quiet.
#[derive(Default)]
struct Asked {
    committed: BTreeSet<u128>,
    open: Vec<(Place, Move)>,
}

impl Asked {
    /// This move asked under the faults, kept to be asked again if no ask ended it: what it was last told.
    fn ask(
        &mut self,
        run: &mut Run,
        place: Place,
        (set, id, action): (&'static str, &str, &'static str),
        input: Vec<(String, Value)>,
    ) -> Result<Option<u16>, Failure> {
        let told = moved(run, place, (set, id, action), input.clone())?;
        self.told(place, told);
        if !ended(told) {
            self.open.push((place, (set, id.to_owned(), action, input)));
        }
        Ok(told)
    }

    fn told(&mut self, place: Place, told: Option<u16>) {
        if told == Some(200) {
            self.committed.insert(place.app);
        }
    }
}

/// Whether a front told a move an end: anything but no answer, a 503 (its node can't answer now) or a 202 (still under
/// way).
fn ended(told: Option<u16>) -> bool {
    told.is_some_and(|status| status != 503 && status != 202)
}

/// A move of this record by the tenant's first person, under a key of its own, asked again while the front told it
/// no end, at most `ASKS` times: the status it was last told.
fn moved(
    run: &mut Run,
    place: Place,
    (set, id, action): (&str, &str, &str),
    input: Vec<(String, Value)>,
) -> Result<Option<u16>, Failure> {
    let principal = apps::caller(place.tenant, CallerKind::Person);
    let request = apps::a_move(place, (set, id), (action, input), principal, &format!("{id}-{action}"))
        .map_err(|why| failed(run, why))?;
    let mut told = None;
    for _ in 0..ASKS {
        told = run.ask(To::Any, &request)?.told;
        if ended(told) {
            break;
        }
    }
    Ok(told)
}

/// What the judging of every line counted.
#[derive(Default)]
struct Judged {
    lines: usize,
    compacted: usize,
    kept: usize,
    changed: usize,
    fired: usize,
    noted: usize,
    /// How many lines were judged of each app, by its id.
    by_app: BTreeMap<u128, usize>,
}

/// Every `move` line any node said, judged: its statuses by what its app declares, for each app `declared` names.
fn judged(run: &Run, place: Place, declared: &[(Place, &App)], refused: &str) -> Result<Judged, Failure> {
    let said: Vec<(u64, String)> = run.sim.node_said().to_vec();
    let moves: Vec<&(u64, String)> = said
        .iter()
        .filter(|(_, line)| line.split(' ').next() == Some("move"))
        .collect();
    if moves.is_empty() {
        return Err(failed(
            run,
            format!(
                "no node said a move line: {} lines said in all, none a typed view of a committed move",
                said.len()
            ),
        ));
    }
    let installed = installed(run);
    let mut logs: BTreeMap<String, Vec<Vec<CommitRecord>>> = BTreeMap::new();
    let mut seen: BTreeSet<(String, u64)> = BTreeSet::new();
    let mut judged = Judged::default();
    for (node, line) in moves {
        let why = |what: String| failed(run, format!("node {node} said `{line}`: {what}"));
        if line.contains(PLANTED) {
            return Err(why(format!("it holds a record's field value, {PLANTED}")));
        }
        let fields = fields_of(line).map_err(why)?;
        let field = |label: &str| fields.get(label).copied().unwrap_or_default();
        if field("entity_type") == KERNEL_SET {
            return Err(why(format!(
                "it tells a move of {KERNEL_SET}, the kernel's own record type, which no app declares"
            )));
        }
        let number = |label: &str| field(label).parse::<u64>().ok();
        let Some(&line_place) = installed
            .iter()
            .find(|one| format!("{:032x}", one.app) == field("app_id"))
        else {
            return Err(why("its app_id names no app the run installed".to_owned()));
        };
        let (set, record) = (field("entity_type"), field("entity_id"));
        let actor = line_place.record(set, record);
        *judged.by_app.entry(line_place.app).or_default() += 1;
        let Some(position) = number("temper.position") else {
            return Err(why("its temper.position is no number".to_owned()));
        };
        if !seen.insert((actor.clone(), position)) {
            return Err(why(format!(
                "{actor} at {position} was told before, by this node or another"
            )));
        }
        if line_place == place && record == refused && field("temper.action") == "finish" {
            return Err(why(
                "it tells a finish its app refused, a request that commits nothing".to_owned()
            ));
        }
        let sources = logs.entry(actor.clone()).or_insert_with(|| logs_of(run, &actor));
        // Each copy of the log that holds the position: a fenced holder's own disk can hold a commit there that was
        // never confirmed, so the line need match only one, and the bucket's copy, which holds what was confirmed, is
        // tried first.
        let held: Vec<(&CommitRecord, &[CommitRecord])> = sources
            .iter()
            .filter_map(|log| {
                let at = log.iter().position(|commit| commit.position == position)?;
                Some((log.get(at)?, log.get(..at)?))
            })
            .collect();
        if held.is_empty() {
            let earliest = sources
                .iter()
                .filter_map(|log| log.first())
                .map(|commit| commit.position)
                .min();
            if earliest.is_some_and(|earliest| position < earliest) {
                judged.compacted = judged.compacted.saturating_add(1);
                judged.lines = judged.lines.saturating_add(1);
                continue;
            }
            return Err(why(format!(
                "no log of {actor}, on any node's disk or in the bucket, holds a commit at {position} (the earliest \
                 held: {earliest:?})"
            )));
        }
        // Its record type's status field and whether its action is a first move (from no status: an open, a bring-in),
        // as its app declares them.
        let app = declared.iter().find(|(one, _)| *one == line_place).map(|(_, app)| *app);
        let set_name = Name::parse(set).ok();
        let status_field = app
            .zip(set_name.as_ref())
            .and_then(|(app, set)| app.record(set).map(|declared| declared.status.clone()));
        let first = app
            .zip(set_name.as_ref())
            .zip(Name::parse(field("temper.action")).ok())
            .and_then(|((app, set), action)| app.action(set, &action))
            .is_some_and(|action| matches!(action.sources, Sources::Absent | Sources::Imported));
        let mut not = vec![];
        let mut what = None;
        for (commit, before) in held {
            match the_commits(
                &fields,
                &actor,
                (commit, before),
                status_field.as_ref().map(|status| (status, first)),
            ) {
                Ok(told) => {
                    what = Some(told);
                    break;
                }
                Err(why_not) => not.push(why_not),
            }
        }
        let Some(what) = what else {
            return Err(why(not.join("; and in another copy of its log, ")));
        };
        judged.lines = judged.lines.saturating_add(1);
        judged.kept = judged.kept.saturating_add(usize::from(what.kept));
        judged.changed = judged.changed.saturating_add(usize::from(what.changed));
        judged.fired = judged.fired.saturating_add(usize::from(what.fired));
        judged.noted = judged.noted.saturating_add(usize::from(what.noted));
    }
    Ok(judged)
}

/// What one line told of its commit, once it is held to it.
struct Told {
    kept: bool,
    changed: bool,
    fired: bool,
    noted: bool,
}

/// A line's fields held to the commit at its position and the commits before it in that log, its statuses by its record
/// type's status field and whether its move is a first one, if its app is one whose statuses are judged: why not, if
/// they do not hold.
fn the_commits(
    fields: &BTreeMap<&str, &str>,
    actor: &str,
    (commit, before): (&CommitRecord, &[CommitRecord]),
    status: Option<(&Name, bool)>,
) -> Result<Told, String> {
    let status_field = status.map(|(field, _)| field);
    let field = |label: &str| fields.get(label).copied();
    let (set, record) = (
        field("entity_type").unwrap_or_default(),
        field("entity_id").unwrap_or_default(),
    );
    let applied = commit.refused.is_none();
    if field("title") != field("entity_type") || field("name.") != field("temper.action") {
        return Err("its name is not its record type and action".to_owned());
    }
    if field("temper.action") != Some(commit.action.as_str()) {
        return Err(format!(
            "its commit at {} is a move {}",
            commit.position,
            commit.action.as_str()
        ));
    }
    if field("success") != Some(if applied { "true" } else { "false" })
        || (field("temper.outcome") == Some("applied")) != applied
    {
        return Err(format!(
            "its commit at {} was {}",
            commit.position,
            commit
                .refused
                .as_ref()
                .map_or_else(|| "applied".to_owned(), |why| format!("refused: {why:?}"))
        ));
    }
    let Ok(commit_ms) = commit.commit_time.0.to_decimal().parse::<u64>() else {
        return Err(format!(
            "its commit's time is no number of milliseconds: {:?}",
            commit.commit_time
        ));
    };
    let number = |label: &str| field(label).and_then(|value| value.parse::<u64>().ok());
    let (start, end) = (number("start_unix_nano"), number("end_unix_nano"));
    if start != commit_ms.checked_mul(1_000_000) || end.zip(start).is_none_or(|(end, start)| end < start) {
        return Err(format!(
            "its commit's time is {commit_ms} ms, and it starts at {start:?} and ends at {end:?}"
        ));
    }
    // What the record's status was before and after, by the commits as its app declares its status field.
    let status_in = |written: &CommitRecord| {
        let status = status_field?;
        let one = written
            .written
            .iter()
            .find(|one| one.record.as_str() == set && one.id.as_str() == record)?;
        match one.fields.get(status)? {
            Value::Sum { variant, .. } => Some(variant.as_str().to_owned()),
            _ => None,
        }
    };
    let wrote_it = |one: &&CommitRecord| {
        one.refused.is_none()
            && one
                .written
                .iter()
                .any(|w| w.record.as_str() == set && w.id.as_str() == record)
    };
    let (from, to) = (field("temper.from_status"), field("temper.to_status"));
    if let Some((_, first)) = status {
        let was = before.iter().rev().find(wrote_it).map(status_in);
        let from_holds = match (&was, first) {
            (_, true) => from.is_none(),
            (Some(was), false) => from == was.as_deref(),
            (None, false) => from.is_some(),
        };
        if !from_holds {
            return Err(format!(
                "its record's status before it was {was:?}, and it says {from:?}"
            ));
        }
        let now = if applied { status_in(commit) } else { None };
        if to != now.as_deref() {
            return Err(format!(
                "its commit left its record's status {now:?}, and it says {to:?}"
            ));
        }
    }
    if number("factory.transition_ms") != Some(commit_ms) {
        return Err(format!(
            "its factory.transition_ms is not its commit's time, {commit_ms} ms"
        ));
    }
    // Its ids: the traceparent's, or drawn from the actor and the position.
    let hex = |label: &str, digits: usize| {
        field(label).is_some_and(|id| id.len() == digits && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
    };
    if !hex("trace_id", 32) || !hex("span_id", 16) || (field("parent_span_id").is_some() && !hex("parent_span_id", 16))
    {
        return Err("its trace_id is not 32 lower-case hex digits, or a span id not 16".to_owned());
    }
    let traceparent = String::from_utf8_lossy(&commit.trace_context).into_owned();
    let mut named = actor.as_bytes().to_vec();
    named.extend_from_slice(&commit.position.to_be_bytes());
    let drawn: String = sha256(&named).0.iter().map(|byte| format!("{byte:02x}")).collect();
    let span = drawn.get(48..).unwrap_or_default();
    let ids_hold = if traceparent.is_empty() {
        field("trace_id") == drawn.get(..32) && field("parent_span_id").is_none()
    } else {
        let mut parts = traceparent.split('-').skip(1);
        field("trace_id") == parts.next() && field("parent_span_id") == parts.next()
    };
    if !ids_hold || field("span_id") != Some(span) {
        return Err(format!(
            "its commit's traceparent is {traceparent:?}, and its ids are not that traceparent's or drawn from {actor} \
             and {}: trace {drawn:.32}, span {span}",
            commit.position
        ));
    }
    let kept = from.is_some() && from == to;
    let changed = from.is_some() && to.is_some() && from != to;
    let noted = applied
        && commit.written.iter().any(|one| {
            one.fields
                .values()
                .any(|value| matches!(value, Value::Text(text) if text.as_str().contains(PLANTED)))
        });
    Ok(Told {
        kept,
        changed,
        fired: commit.fired.is_some(),
        noted,
    })
}

/// A `move` line's fields by label: each word after `move` one `label=value`, each label once, the labels the view's.
fn fields_of(line: &str) -> Result<BTreeMap<&str, &str>, String> {
    let mut words = line.split(' ');
    if words.next() != Some("move") {
        return Err("it is no move line".to_owned());
    }
    let mut fields = BTreeMap::new();
    for word in words {
        let Some((label, value)) = word
            .split_once('=')
            .filter(|(label, value)| !label.is_empty() && !value.is_empty())
        else {
            return Err(format!("`{word}` is no label=value"));
        };
        if !ALWAYS.contains(&label) && !SOMETIMES.contains(&label) {
            return Err(format!("{label} is no label of a move's view"));
        }
        if fields.insert(label, value).is_some() {
            return Err(format!("it names {label} twice"));
        }
    }
    if let Some(missing) = ALWAYS.iter().find(|label| !fields.contains_key(*label)) {
        return Err(format!("it names no {missing}"));
    }
    Ok(fields)
}

/// Every app the run installed, by its place.
fn installed(run: &Run) -> Vec<Place> {
    run.places
        .iter()
        .flat_map(|tenant| {
            [
                tenant.counter,
                tenant.relay,
                tenant.pager,
                tenant.waits,
                tenant.keyed,
                tenant.teller,
                tenant.ledger,
            ]
        })
        .chain(run.more.iter().copied())
        .flatten()
        .collect()
}

/// This actor's log as the bucket's files rebuild it and as each node's disk holds it now, each in position order: one
/// that can't be read, or whose rows don't decode, is left out.
fn logs_of(run: &Run, actor: &str) -> Vec<Vec<CommitRecord>> {
    let world = run.sim.world();
    let mut read: Vec<Rows> = vec![world.rebuilt_rows(actor)];
    read.extend(
        world
            .nodes()
            .iter()
            .map(|view: &NodeView<'_>| view.rows(actor, LOG_PREFIX)),
    );
    read.into_iter()
        .filter_map(|rows| {
            let rows = rows.ok()??;
            let mut log: Vec<CommitRecord> = rows
                .iter()
                .filter(|(key, _)| key.starts_with(LOG_PREFIX))
                .map(|(_, row)| CommitRecord::from_row(row).ok())
                .collect::<Option<_>>()?;
            log.sort_by_key(|commit| commit.position);
            Some(log)
        })
        .collect()
}

fn failed(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.swarm.seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}
