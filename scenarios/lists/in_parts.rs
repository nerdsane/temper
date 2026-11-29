//! A list catches up with an actor whose records together are more than one ask carries (S-READ-04, S-READ-02). An
//! app's index is fed each actor's records as they stand, in one answer, and the feeds that carry those answers to the
//! index each fit in one ask (`ASK_BODY`). On staging, Seed's session actor, a session and its turns and tool calls,
//! grew past that at 20:39Z: its answer went into no feed, was asked again for ever, and its records were never listed
//! again, while a single read of each stayed live.
//!
//! The app is one of waits that hold notes (apps/pens.qnt), loaded under the waits app's verdict: child records in the
//! wait's own actor, each made by the wait's `jot` with the text a pen's message gives it, and given a second text by
//! the wait's `add`; a pen is a record of its own whose `write` (or `write_more`) sends that message, so no caller's
//! move lands on an actor holding more than its own record. The run installs it with the seed's faults held, which then
//! begin (`Run::start_set_up_before_the_faults`, decision 207), opens two waits under the faults and reads the whole
//! list of waits beside a single read of each, round after round, judging that no row is ahead of its record. Once the
//! faults have ended (`Sim::quiet`) it opens both again under their keys, jots `NOTES` notes of `NOTE_CHARS` characters
//! each on one, more than an ask carries together, each jot well under a request's body (`REQUEST_BODY`), and one short
//! note on the other; then one more short jot on each, so each actor moves after the big one has passed what one ask
//! carries.
//!
//! What it holds the list to, as an observer at the front sees it:
//! - in every round, no row is ahead of its record: a single read of it, made after the list, reflects that position or
//!   a later one, and at the same position it holds the same fields;
//! - once the faults have ended, within [`CATCH_UP_MS`] both waits are listed at the positions their single reads
//!   reflect, and the total (`$count=true`) is the number of rows the pages held.
//!
//! Why the moves that grow the actor are made only after the faults: what is judged is that a list catches up with an
//! actor too large for one ask, which can be seen to come in bounded time only once faults stop; under the faults, a
//! write of a large note may not be told its end, and is asked again under its key once they stop.
//!
//! check = "a_list_catches_up_with_an_actor_past_an_ask"
//! covers = ["S-READ-04", "S-READ-02"]
//! route = "dst"
//!
//! A record no feed can carry is said (S-READ-04): one note whose two texts together are more than one ask carries, so
//! no feed can hold its actor's records however they are split. The index can't be fed it, and the node says so, naming
//! the app's index and the actor, rather than asking it again for ever with nothing said but a count. The run installs
//! the same app as above, ends the faults once a wait is opened, writes the note's two texts, and then lists the waits,
//! which takes the index up, and looks, for as long as the index may take to be fed the wait's other moves, for the
//! line a node says of that actor.
//!
//! check = "a_record_no_feed_can_carry_is_said"
//! covers = ["S-READ-04"]
//! route = "dst"
//!
//! A refused part holds the actor's place (S-READ-04): the index refuses a feed while an actor's parts are in flight,
//! and no later part sets the actor's place until every part has come. The run installs the same app, ends the faults
//! once a wait is opened, jots `NOTES` notes on it, more than an ask carries together, and lists the waits, which takes
//! the index up. Its pass feeds the pens first, then the wait's first part alone, then its others; once the index has
//! placed every pen, its node's disk has no room until the next run of the index there, the first part's, has ended, so
//! that feed is refused and the later ones go on once the index's wait ends. The moment the index's log there places
//! the wait, the node stops, as a deploy stops it, so nothing it held to ask again is asked; it starts again, and the
//! run lists the waits round after round, which takes the index up again.
//!
//! What it holds the index to, as its log shows it: within [`CATCH_UP_MS`] it holds every note of the wait. An index
//! that places an actor on a part but the last, or on a last part sent after an earlier part was refused, holds the
//! actor caught up with a part's records missing, and no pass after asks it again.
//!
//! check = "a_refused_part_holds_the_actors_place"
//! covers = ["S-READ-04", "S-LOG-03"]
//! route = "dst"

use temper_ir::kinds::principal::CallerKind;
use temper_ir::values::{Name, Value};
use temper_kernel::claims::name_at_the_door;
use temper_kernel::commit::CommitRecord;
use temper_kernel::commit::index::{INDEX_ACTOR, entries_of};
use temper_kernel::log::LOG_PREFIX;

use super::checkpoints::stored_log;
use super::converges::the_whole_list;
use super::{Read, WAIT_SET, Waits, failure_of, read_of, value_after};
use crate::Ending;
use crate::client::To;
use crate::suite::apps;
use crate::suite::storm::Run;
use temper_sim::{Failure, Step};

/// How many notes the large wait is given.
const NOTES: usize = 6;
/// How many characters each of its notes holds: `NOTES` of them are more than one ask carries (`ASK_BODY`, 4 MiB), and
/// each is well under a request's body (`REQUEST_BODY`, 4 MiB).
const NOTE_CHARS: usize = 800_000;
/// How many characters each of the two texts of the note no feed can carry holds: both together are more than one ask
/// carries, and each is well under a request's body.
const HALF_CHARS: usize = 2_400_000;
/// How many rounds the list is read with the run's faults on.
const ROUNDS_UNDER_FAULTS: usize = 4;
/// How many steps of the run go by between rounds.
pub(super) const BETWEEN_ROUNDS: usize = 60;
/// How many batches of `BETWEEN_ROUNDS` steps may go by with the run's clock standing still before the run is taken for
/// stuck: a large write's moves, bucket confirms and messages can fall at one instant, and on seed 1 at 8ceb281471 61
/// to 120 steps did (a probe, warm job v2-kernel-b1p-1795910894-95044), so one batch is too few; 100 batches is fifty
/// times that, and no run that moves on stands still so long.
const STILL_BATCHES: usize = 100;
/// How long on the run's clock, once the last move is asked, the list may take to catch up: three of the index's
/// catch-up passes (`temper_ir::limits::INDEX_PASS_EVERY`), as converges.rs gives it.
pub(super) const CATCH_UP_MS: u64 = 15 * 60 * 1_000;
/// What a node says of a round of its index's passes (`temper_host::node_task`).
const ROUND: &str = "index: a round of its passes";
/// What an index's log names an actor's place by (commit/index.rs `word::PLACE`).
const PLACE: &str = "index_place";

pub fn a_list_catches_up_with_an_actor_past_an_ask(seed: u64) -> Ending {
    let mut run = match started(seed) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = caught_up(&mut run, seed);
    run.ended(judged.err())
}

pub fn a_record_no_feed_can_carry_is_said(seed: u64) -> Ending {
    let mut run = match started(seed) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = said(&mut run, seed);
    run.ended(judged.err())
}

pub fn a_refused_part_holds_the_actors_place(seed: u64) -> Ending {
    let mut run = match started(seed) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = held(&mut run, seed);
    run.ended(judged.err())
}

fn started(seed: u64) -> Result<Run, Ending> {
    apps::pens()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|notes| Run::start_set_up_before_the_faults(seed, vec![("notes", notes)]))
}

/// The edited app of the first tenant that has one, as the API named it.
fn notes_of(run: &Run) -> Option<Waits> {
    let place = run.more.first().copied().flatten()?;
    let hex = |id: &str| u128::from_str_radix(id, 16).ok();
    let made = run.made.iter().find(|made| hex(&made.tenant) == Some(place.tenant))?;
    let app = made.apps.iter().find(|(_, id)| hex(id) == Some(place.app))?;
    Some(Waits {
        place,
        app: app.1.clone(),
        made: made.clone(),
    })
}

/// A move of a record of this type by the tenant's first person, under its one key, so a move asked again is the same
/// move: its end does not matter here, since every judgement is of what the reads and the nodes say after it.
pub(super) fn asked(
    run: &mut Run,
    notes: &Waits,
    (set, id, action): (&str, &str, &str),
    input: Vec<(String, Value)>,
    key: &str,
) -> Result<(), Failure> {
    let principal = apps::caller(notes.place.tenant, CallerKind::Person);
    let request =
        apps::a_move(notes.place, (set, id), (action, input), principal, key).map_err(|why| failure_of(run, why))?;
    run.ask(To::Any, &request).map(drop)
}

/// A text of this many characters, the same for the same part.
pub(super) fn text_of(part: &str, chars: usize) -> Value {
    let text: String = part.chars().chain(core::iter::repeat('n')).take(chars).collect();
    apps::text(&text)
}

/// A pen's message to this wait of a note of this part and this many characters, by a pen of its own under one key:
/// `write` jots the note, `write_more` adds its second text.
fn penned(run: &mut Run, notes: &Waits, (id, part, action): (&str, &str, &str), chars: usize) -> Result<(), Failure> {
    let wait = apps::id(WAIT_SET, id).ok_or_else(|| failure_of(run, format!("no set {WAIT_SET}")))?;
    let input = vec![
        ("wait".to_owned(), wait),
        ("part".to_owned(), apps::text(part)),
        ("text".to_owned(), text_of(part, chars)),
    ];
    let pen = format!("{id}-{action}-{part}");
    asked(run, notes, ("Pen", &pen, action), input, &format!("{pen}-key"))
}

/// A note of this part and this many characters jotted on this wait.
fn jotted(run: &mut Run, notes: &Waits, (id, part): (&str, &str), chars: usize) -> Result<(), Failure> {
    penned(run, notes, (id, part, "write"), chars)
}

/// A wait opened, under its one key.
pub(super) fn opened(run: &mut Run, notes: &Waits, id: &str) -> Result<(), Failure> {
    asked(run, notes, (WAIT_SET, id, "open"), Vec::new(), &format!("{id}-open"))
}

pub(super) fn notes_installed(run: &Run) -> Result<Waits, Failure> {
    notes_of(run).ok_or_else(|| {
        failure_of(
            run,
            "nothing tested: the setup installed no app of notes through the front to list".to_owned(),
        )
    })
}

fn caught_up(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let notes = notes_installed(run)?;
    let (large, small) = (format!("ip-{seed}-large"), format!("ip-{seed}-small"));
    let ids = [large.clone(), small.clone()];
    for id in &ids {
        opened(run, &notes, id)?;
    }
    for round in 0..ROUNDS_UNDER_FAULTS {
        run.steps(BETWEEN_ROUNDS)?;
        judged_round(run, &notes, &ids, round)?;
    }
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    for id in &ids {
        opened(run, &notes, id)?;
    }
    for at in 0..NOTES {
        jotted(run, &notes, (&large, &format!("n{at}")), NOTE_CHARS)?;
    }
    jotted(run, &notes, (&small, "n0"), 16)?;
    for id in &ids {
        jotted(run, &notes, (id, "last"), 16)?;
    }
    let moved_at = run.sim.world().elapsed_ms();
    let mut last = String::from("no round after the last move");
    let mut round = ROUNDS_UNDER_FAULTS;
    while run.sim.world().elapsed_ms() <= moved_at.saturating_add(CATCH_UP_MS) {
        stepped(run, round)?;
        match judged_round(run, &notes, &ids, round)? {
            None => return Ok(()),
            Some(why) => last = why,
        }
        round = round.saturating_add(1);
    }
    let too_long = rounds_with_too_long(run, &notes);
    Err(failure_of(
        run,
        format!(
            "in {CATCH_UP_MS} ms after the last move, the list never caught up with the single reads: {last}; the \
             index's passes told rows no feed could carry in {too_long}"
        ),
    ))
}

/// The run stepped `BETWEEN_ROUNDS` at a time until its clock moves, up to `STILL_BATCHES` batches.
pub(super) fn stepped(run: &mut Run, round: usize) -> Result<(), Failure> {
    let before = run.sim.world().elapsed_ms();
    for _ in 0..STILL_BATCHES {
        run.steps(BETWEEN_ROUNDS)?;
        if run.sim.world().elapsed_ms() != before {
            return Ok(());
        }
    }
    let steps = STILL_BATCHES.saturating_mul(BETWEEN_ROUNDS);
    Err(failure_of(
        run,
        format!("the run's clock stood still for {steps} steps in round {round}"),
    ))
}

/// One round: the whole list of waits, and a single read of each of these after it. A row ahead of its record fails the
/// run; why the list is behind, or none if it has caught up.
fn judged_round(run: &mut Run, notes: &Waits, ids: &[String], round: usize) -> Result<Option<String>, Failure> {
    let (rows, count) = match the_whole_list(run, notes)? {
        Ok(Some(listed)) => listed,
        Ok(None) => return Ok(Some(format!("a page of the list was not answered in round {round}"))),
        Err(why) => return Err(failure_of(run, why)),
    };
    let mut behind = Vec::new();
    for id in ids {
        let row = rows.iter().find(|row| row.id == *id);
        let read = match read_of(run, notes, id)? {
            Read::Record(read) => read,
            Read::NoRecord => {
                if let Some(row) = row {
                    let said = format!(
                        "the list holds {id} at {}, and a later single read finds no such record",
                        row.position
                    );
                    return Err(failure_of(run, said));
                }
                behind.push(format!("{id}: no record yet"));
                continue;
            }
            Read::NotNow => {
                behind.push(format!("{id}: no single read"));
                continue;
            }
        };
        match row {
            Some(row) if row.position > read.position => {
                let said = format!(
                    "the list holds {id} at {}, past where a later single read finds its log: {}",
                    row.position, read.position
                );
                return Err(failure_of(run, said));
            }
            Some(row) if row.position == read.position && row.fields != read.fields => {
                let said = format!(
                    "at {} the list holds {id} as {} and a single read as {}",
                    row.position, row.fields, read.fields
                );
                return Err(failure_of(run, said));
            }
            Some(row) if row.position == read.position => {}
            Some(row) => behind.push(format!("{id}: listed at {}, read at {}", row.position, read.position)),
            None => behind.push(format!("{id}: not listed, read at {}", read.position)),
        }
    }
    if round < ROUNDS_UNDER_FAULTS {
        return Ok(Some(format!("round {round} is under the faults")));
    }
    if !behind.is_empty() {
        return Ok(Some(format!("round {round}: {behind:?}")));
    }
    let held = u64::try_from(rows.len()).unwrap_or(u64::MAX);
    if count != Some(held) {
        let said = format!("the list's total says {count:?} and its pages held {held} rows");
        return Err(failure_of(run, said));
    }
    Ok(None)
}

/// The tenant and app a node's views name this app's index by.
pub(super) fn index_named(notes: &Waits) -> (String, String) {
    let index = notes.place.actor(INDEX_ACTOR);
    let mut parts = index.split('-');
    let (tenant, app) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    (tenant.to_owned(), app.to_owned())
}

/// Whether a node's line is a view of this, about this app's index.
fn of_the_index(line: &str, what: &str, (tenant, app): (&str, &str)) -> bool {
    line.starts_with(what) && line.contains(&format!(" tenant={tenant} ")) && line.contains(&format!(" app={app} "))
}

/// How many rounds of this app's index's passes told an actor's rows no feed could carry, of how many.
fn rounds_with_too_long(run: &Run, notes: &Waits) -> String {
    let (tenant, app) = index_named(notes);
    let rounds: Vec<&str> = run
        .sim
        .node_said()
        .iter()
        .map(|(_, line)| line.as_str())
        .filter(|line| of_the_index(line, ROUND, (&tenant, &app)))
        .collect();
    let told = rounds
        .iter()
        .filter(|line| line.split_whitespace().any(|field| field == "too_long=1"))
        .count();
    format!("{told} of {} rounds (too_long=1)", rounds.len())
}

/// Steps until a single read of this wait finds it has taken this many of its pens' messages: a pen's message is
/// taken after its write is answered, and a note's second text can only be added once the note is there.
pub(super) fn jots_reach(run: &mut Run, notes: &Waits, id: &str, jots: u64) -> Result<(), Failure> {
    let asked_at = run.sim.world().elapsed_ms();
    let mut last = String::from("no read");
    while run.sim.world().elapsed_ms() <= asked_at.saturating_add(CATCH_UP_MS) {
        run.steps(BETWEEN_ROUNDS)?;
        match read_of(run, notes, id)? {
            Read::Record(read) if value_after(&read.fields, "jots") == Some(jots.to_string()) => return Ok(()),
            Read::Record(read) => last = read.fields,
            Read::NoRecord | Read::NotNow => {}
        }
    }
    Err(failure_of(
        run,
        format!("nothing tested: in {CATCH_UP_MS} ms {id} never took {jots} pens' messages; last read {last}"),
    ))
}

fn said(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let notes = notes_installed(run)?;
    let huge = format!("ip-{seed}-huge");
    opened(run, &notes, &huge)?;
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    opened(run, &notes, &huge)?;
    jotted(run, &notes, (&huge, "one"), HALF_CHARS)?;
    jots_reach(run, &notes, &huge, 1)?;
    penned(run, &notes, (&huge, "one", "write_more"), HALF_CHARS)?;
    jots_reach(run, &notes, &huge, 2)?;
    let actor = Name::parse(WAIT_SET)
        .map(|set| name_at_the_door(&set, &huge))
        .map_err(|why| failure_of(run, format!("no set {WAIT_SET}: {why:?}")))?;
    let (tenant, app) = index_named(&notes);
    let moved_at = run.sim.world().elapsed_ms();
    while run.sim.world().elapsed_ms() <= moved_at.saturating_add(CATCH_UP_MS) {
        stepped(run, 0)?;
        // A list takes the index up, as an observer's would; what it answers is not judged here.
        the_whole_list(run, &notes)?.map_err(|why| failure_of(run, why))?;
        let told = run.sim.node_said().iter().any(|(_, line)| {
            line.starts_with("index: ")
                && line.contains(&format!(" tenant={tenant} "))
                && line.contains(&format!(" app={app} "))
                && line.split_whitespace().any(|field| field == format!("actor={actor}"))
        });
        if told {
            return Ok(());
        }
    }
    let too_long = rounds_with_too_long(run, &notes);
    Err(failure_of(
        run,
        format!(
            "in {CATCH_UP_MS} ms after a note of {} characters was written on {actor}, no node said its index could \
             not be fed it; the index's passes told rows no feed could carry in {too_long}",
            HALF_CHARS.saturating_mul(2)
        ),
    ))
}

fn held(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let notes = notes_installed(run)?;
    let wait = format!("ip-{seed}-held");
    opened(run, &notes, &wait)?;
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    opened(run, &notes, &wait)?;
    for at in 0..NOTES {
        jotted(run, &notes, (&wait, &format!("n{at}")), NOTE_CHARS)?;
    }
    jots_reach(run, &notes, &wait, u64::try_from(NOTES).unwrap_or(u64::MAX))?;
    let actor = Name::parse(WAIT_SET)
        .map(|set| name_at_the_door(&set, &wait))
        .map_err(|why| failure_of(run, format!("no set {WAIT_SET}: {why:?}")))?;
    let index = notes.place.actor(INDEX_ACTOR);
    the_whole_list(run, &notes)?.map_err(|why| failure_of(run, why))?;
    let holder = until(run, "no node took the index up", |run| holder_of(run, &index))?;
    // The pass feeds the pens first, then the wait's first part alone, then its others: once the index places every pen,
    // its node's disk has no room until the next run of the index there, the first part's, has ended.
    let log = |run: &Run| log_of(run, holder, &index);
    let pens_placed = |run: &Run| log(run).iter().filter(|(word, _)| word == PLACE).count() >= NOTES;
    until(run, "the index never placed the pens", |run| {
        pens_placed(run).then_some(())
    })?;
    run.apply(Step::NoRoom(holder, None))?;
    let open = |run: &Run| on(run, holder, |node| node.run_open(&index)) == Some(true);
    until(run, "the pens' last run never ended", |run| (!open(run)).then_some(()))?;
    until(run, "no run of the index opened after the pens'", |run| {
        open(run).then_some(())
    })?;
    until(run, "the first part's run never ended", |run| {
        (!open(run)).then_some(())
    })?;
    run.apply(Step::FreeDisk(holder))?;
    // Its node stops once the place is in the bucket too, so the commit that wrote it outlives the stop.
    let places = |log: &[(String, String)]| log.iter().any(|(word, of)| word == PLACE && *of == actor);
    let stored = |run: &Run| {
        let log = stored_log(run, &index).unwrap_or_default();
        places(&log.iter().flat_map(|commit| entries_of(commit).0).collect::<Vec<_>>())
    };
    let placed = |run: &Run| places(&log_of(run, holder, &index)) && stored(run);
    // The first part was refused if the index held none of its notes when the pass's round ended, or when it placed
    // the wait if that came first.
    let first_in = |run: &Run| {
        let log = log_of(run, holder, &index);
        log.iter().any(|(record, id)| record == "Note" && id.contains("n0"))
    };
    let (tenant, app) = index_named(&notes);
    let ended = |run: &Run| {
        let mut said = run.sim.node_said().iter();
        said.any(|(node, line)| *node == holder && of_the_index(line, ROUND, (&tenant, &app)))
    };
    let what = "the index's first pass never ended or placed the wait";
    until(run, what, |run| (ended(run) || placed(run)).then_some(()))?;
    if first_in(run) {
        let said = run
            .sim
            .node_said()
            .iter()
            .rev()
            .find(|(_, line)| of_the_index(line, ROUND, (&tenant, &app)));
        return Err(failure_of(
            run,
            format!("nothing tested: the wait's first part got through in its pass's first feeds: {said:?}"),
        ));
    }
    until(run, "the index never placed the wait", |run| placed(run).then_some(()))?;
    run.apply(Step::Crash(holder))?;
    run.apply(Step::Boot(holder))?;
    let stopped_at = run.sim.world().elapsed_ms();
    let parts: Vec<String> = (0..NOTES).map(|at| format!("n{at}")).collect();
    let mut missing = parts.clone();
    let mut round = 0;
    while run.sim.world().elapsed_ms() <= stopped_at.saturating_add(CATCH_UP_MS) {
        stepped(run, round)?;
        // A list takes the index up, as an observer's would; what it answers is not judged here.
        the_whole_list(run, &notes)?.map_err(|why| failure_of(run, why))?;
        let log = holder_of(run, &index)
            .map(|node| log_of(run, node, &index))
            .unwrap_or_default();
        let copied = |part: &String| {
            log.iter()
                .any(|(record, id)| record == "Note" && id.contains(part.as_str()))
        };
        missing = parts.iter().filter(|part| !copied(part)).cloned().collect();
        if missing.is_empty() {
            return Ok(());
        }
        round = round.saturating_add(1);
    }
    let what = if parts.last().is_some_and(|last| !missing.contains(last)) {
        "part 1 refused, the last part set the place, part 1's records stay stale"
    } else {
        "a part before the last set the place, the last part's records stay stale"
    };
    Err(failure_of(
        run,
        format!(
            "in {CATCH_UP_MS} ms after the index's node stopped, its log held no copy of the wait's notes {missing:?}: \
             {what}"
        ),
    ))
}

/// Steps one at a time until this finds something, for as long as the list may take to catch up.
fn until<T>(run: &mut Run, never: &str, mut found: impl FnMut(&Run) -> Option<T>) -> Result<T, Failure> {
    let from = run.sim.world().elapsed_ms();
    while run.sim.world().elapsed_ms() <= from.saturating_add(CATCH_UP_MS) {
        if let Some(it) = found(run) {
            return Ok(it);
        }
        run.steps(1)?;
    }
    Err(failure_of(run, format!("nothing tested: in {CATCH_UP_MS} ms {never}")))
}

/// What this node shows, if it is up.
fn on<T>(run: &Run, node: u64, show: impl Fn(&temper_sim::NodeView<'_>) -> T) -> Option<T> {
    run.sim.world().nodes().iter().find(|view| view.id() == node).map(show)
}

/// The node that holds this actor, if one does.
fn holder_of(run: &Run, actor: &str) -> Option<u64> {
    let world = run.sim.world();
    let nodes = world.nodes();
    nodes
        .iter()
        .find(|view| view.actors().iter().any(|held| held == actor))
        .map(temper_sim::NodeView::id)
}

/// What each commit of this node's copy of the index's log writes: a copy's type and id, or a place and its actor.
fn log_of(run: &Run, node: u64, index: &str) -> Vec<(String, String)> {
    let rows = on(run, node, |view| view.rows(index, LOG_PREFIX)).and_then(|rows| rows.ok().flatten());
    rows.unwrap_or_default()
        .iter()
        .filter_map(|(_, row)| CommitRecord::from_row(row).ok())
        .flat_map(|commit| entries_of(&commit).0)
        .collect()
}
