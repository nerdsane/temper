//! Every cap holds under the small-cap profile (t-v2-dst-small-caps; S-READ-02, S-READ-04). Two of Seed's faults got past
//! every run because no run's payloads reached a production node's byte caps: an index whose log ran past its database's
//! cap (`ACTOR_DATABASE`) as its checkpoints counted entries and not bytes, and feeds past one ask (`ASK_BODY`) dropped
//! for good. This run's nodes are under the small-cap profile (`Caps::Small`), where every size and count a node reads
//! under it is `SMALL_CAPS_DIVISOR` times smaller, and its workload's sizes are those caps' own, so a short run crosses
//! each.
//!
//! The app is apps/pens.qnt's, as in_parts.rs installs it: waits that hold notes, each a child record in its wait's own
//! actor, written by a pen of its own. The run installs it with the seed's faults held, opens its waits under the faults,
//! and once they have ended (`Sim::quiet`) writes:
//! - on each of `ROTATING` waits, one note of most of a part (`ROWS_PART`): its first text in the first of `ROUNDS`
//!   rounds and its second, written again over the one before, in each round after, every round waited on until the
//!   list holds it, so the index's log takes a copy of each note each round while what it holds stays about the same:
//!   Seed's index, many entries and its largest records the ones that move;
//! - on one wait, `MANY` notes that are more than one ask together, each well within a part, so its rows go in parts;
//! - on one wait, one note longer than an ask, written in two halves as no request carries it whole, which no feed can
//!   carry.
//!
//! What it holds the cluster to, once the faults have ended:
//! - every wait whose every record fits in a part is listed at the position a single read of it reflects, within
//!   [`CATCH_UP_MS`](super::in_parts::CATCH_UP_MS), and no row is ahead of its record;
//! - the wait with a note longer than an ask is named by a node's line about the app's index, so no actor stays
//!   skipped without the node saying so;
//! - the log of the app's index and of each wait, as the store's files hold it, stays within what a checkpoint and the
//!   commits after it may hold before the next (`CHECKPOINT_ROOM`) and one commit, at most one feed (`ASK_BODY`);
//! - no message a node sent was refused for its size: every ask fits or goes in parts.
//!
//! check = "every_cap_holds_under_small_caps"
//! covers = ["S-READ-02", "S-READ-04"]
//! route = "dst"

use temper_ir::kinds::principal::CallerKind;
use temper_ir::limits::{ASK_BODY, Bytes, CHECKPOINT_ROOM, Caps, Limit, ROWS_PART};
use temper_ir::values::Name;
use temper_kernel::claims::name_at_the_door;
use temper_kernel::commit::index::INDEX_ACTOR;
use temper_kernel::log::LOG_PREFIX;

use super::converges::the_whole_list;
use super::in_parts::{
    BETWEEN_ROUNDS, CATCH_UP_MS, index_named, jots_reach, notes_installed, opened, stepped, text_of,
};
use super::{Read, WAIT_SET, Waits, failure_of, read_of, value_after};
use crate::Ending;
use crate::client::To;
use crate::suite::apps;
use crate::suite::storm::Run;
use temper_sim::Failure;

/// How many waits hold a note written again each round.
const ROTATING: usize = 10;
/// How many rounds each of their notes is written: with `ROTATING`, more copies of a note in the index's log than a
/// checkpoint and the commits after it may hold (`CHECKPOINT_ROOM`), however few entries they add.
const ROUNDS: usize = 10;
/// How many notes the wait whose rows go in parts holds: together more than one ask carries, each within a part.
const MANY: usize = 4;
/// How many rounds of steps the waits are opened under, with the run's faults on.
const ROUNDS_UNDER_FAULTS: usize = 2;
/// What a node says when its messaging refuses a send for its size (vendor/temperd's `Probe::SendTooLarge`).
const SEND_TOO_LARGE: &str = "messaging: send too large";

/// This cap's bytes under the small-cap profile.
fn under(limit: Limit<Bytes>) -> usize {
    usize::try_from(limit.under(Caps::Small).value().0).unwrap_or(usize::MAX)
}

pub fn every_cap_holds_under_small_caps(seed: u64) -> Ending {
    let started = apps::pens()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|notes| Run::start_under_small_caps(seed, vec![("notes", notes)]));
    let mut run = match started {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = held(&mut run, seed);
    run.ended(judged.err())
}

fn held(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let notes = notes_installed(run)?;
    let part = under(ROWS_PART);
    let rotating: Vec<String> = (0..ROTATING).map(|at| format!("sc-{seed}-r{at}")).collect();
    let (many, huge) = (format!("sc-{seed}-many"), format!("sc-{seed}-huge"));
    let fits: Vec<String> = rotating.iter().cloned().chain([many.clone()]).collect();
    let every: Vec<String> = fits.iter().cloned().chain([huge.clone()]).collect();
    for id in &every {
        opened(run, &notes, id)?;
    }
    for _ in 0..ROUNDS_UNDER_FAULTS {
        run.steps(BETWEEN_ROUNDS)?;
    }
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    for id in &every {
        opened(run, &notes, id)?;
    }
    for at in 0..MANY {
        written(run, &notes, (&many, &format!("n{at}"), "write"), under(ASK_BODY) / 3)?;
    }
    written(run, &notes, (&huge, "one", "write"), under(ASK_BODY) / 16 * 9)?;
    jots_reach(run, &notes, &huge, 1)?;
    written(run, &notes, (&huge, "one", "write_more"), under(ASK_BODY) / 16 * 9)?;
    for round in 0..ROUNDS {
        let action = if round == 0 { "write" } else { "write_more" };
        for id in &rotating {
            written(run, &notes, (id, "big", action), part / 16 * 7)?;
        }
        let jots = u64::try_from(round).unwrap_or(u64::MAX).saturating_add(1);
        listed(run, &notes, &rotating, Some(jots))?;
        within_their_room(run, &notes, &every)?;
    }
    listed(run, &notes, &fits, None)?;
    said(run, &notes, &huge)?;
    within_their_room(run, &notes, &every)?;
    if run.sim.reached(SEND_TOO_LARGE) {
        return Err(failure_of(
            run,
            "a node's messaging refused a send for its size: an ask neither fit nor went in parts".to_owned(),
        ));
    }
    Ok(())
}

/// A text of this many characters on this wait's note of this part, by a new pen of its own under one key: `write` makes
/// the note, and `write_more` puts its second text, over the one written before.
fn written(run: &mut Run, notes: &Waits, (id, part, action): (&str, &str, &str), chars: usize) -> Result<(), Failure> {
    let wait = apps::id(WAIT_SET, id).ok_or_else(|| failure_of(run, format!("no set {WAIT_SET}")))?;
    let input = vec![
        ("wait".to_owned(), wait),
        ("part".to_owned(), apps::text(part)),
        ("text".to_owned(), text_of(action, chars)),
    ];
    let pen = format!("{id}-{part}-{action}-{}", run.sim.world().elapsed_ms());
    let principal = apps::caller(notes.place.tenant, CallerKind::Person);
    let request = apps::a_move(
        notes.place,
        ("Pen", &pen),
        (action, input),
        principal,
        &format!("{pen}-key"),
    )
    .map_err(|why| failure_of(run, why))?;
    let asked = run.ask(To::Any, &request)?;
    match asked.told {
        Some(status) if status >= 400 => Err(failure_of(
            run,
            format!("{pen}'s {action} of {chars} characters was told {status}"),
        )),
        _ => Ok(()),
    }
}

/// Steps until the whole list holds each of these waits at the position a single read of it reflects, having taken
/// `jots` of its pens' messages if that is given, within `CATCH_UP_MS`. A row ahead of its record fails the run.
fn listed(run: &mut Run, notes: &Waits, ids: &[String], jots: Option<u64>) -> Result<(), Failure> {
    let from = run.sim.world().elapsed_ms();
    let mut last = String::from("no round");
    while run.sim.world().elapsed_ms() <= from.saturating_add(CATCH_UP_MS) {
        stepped(run, 0)?;
        match behind(run, notes, ids, jots)? {
            None => return Ok(()),
            Some(why) => last = why,
        }
    }
    Err(failure_of(
        run,
        format!("in {CATCH_UP_MS} ms the list never held every wait whose records fit in a part as read: {last}"),
    ))
}

/// Why the list does not yet hold these waits as their single reads find them, or none.
fn behind(run: &mut Run, notes: &Waits, ids: &[String], jots: Option<u64>) -> Result<Option<String>, Failure> {
    let rows = match the_whole_list(run, notes)? {
        Ok(Some((rows, _))) => rows,
        Ok(None) => return Ok(Some("a page of the list was not answered".to_owned())),
        Err(why) => return Err(failure_of(run, why)),
    };
    let mut behind = Vec::new();
    for id in ids {
        let row = rows.iter().find(|row| row.id == *id);
        let read = match read_of(run, notes, id)? {
            Read::Record(read) => read,
            Read::NoRecord | Read::NotNow => {
                behind.push(format!("{id}: no single read"));
                continue;
            }
        };
        if jots.is_some_and(|jots| value_after(&read.fields, "jots") != Some(jots.to_string())) {
            behind.push(format!("{id}: read as {}", read.fields));
            continue;
        }
        match row {
            Some(row) if row.position > read.position => {
                let said = format!(
                    "the list holds {id} at {}, past its single read at {}",
                    row.position, read.position
                );
                return Err(failure_of(run, said));
            }
            Some(row) if row.position == read.position => {}
            Some(row) => behind.push(format!("{id}: listed at {}, read at {}", row.position, read.position)),
            None => behind.push(format!("{id}: not listed, read at {}", read.position)),
        }
    }
    Ok((!behind.is_empty()).then(|| format!("{behind:?}")))
}

/// Steps until a node says a line about the app's index naming this wait's actor, within `CATCH_UP_MS`.
fn said(run: &mut Run, notes: &Waits, id: &str) -> Result<(), Failure> {
    let actor = Name::parse(WAIT_SET)
        .map(|set| name_at_the_door(&set, id))
        .map_err(|why| failure_of(run, format!("no set {WAIT_SET}: {why:?}")))?;
    let (tenant, app) = index_named(notes);
    let from = run.sim.world().elapsed_ms();
    while run.sim.world().elapsed_ms() <= from.saturating_add(CATCH_UP_MS) {
        let told = run.sim.node_said().iter().any(|(_, line)| {
            line.starts_with("index: ")
                && line.contains(&format!(" tenant={tenant} "))
                && line.contains(&format!(" app={app} "))
                && line.split_whitespace().any(|field| field == format!("actor={actor}"))
        });
        if told {
            return Ok(());
        }
        stepped(run, 0)?;
        the_whole_list(run, notes)?.map_err(|why| failure_of(run, why))?;
    }
    Err(failure_of(
        run,
        format!("{id}'s note is longer than an ask, its actor {actor} was never listed, and no node said so"),
    ))
}

/// The log of the app's index and of each of these waits, as the store's files hold it, within what a checkpoint and the
/// commits after it may hold (`CHECKPOINT_ROOM`) and one commit, which is at most one feed (`ASK_BODY`).
fn within_their_room(run: &Run, notes: &Waits, ids: &[String]) -> Result<(), Failure> {
    let most = under(CHECKPOINT_ROOM).saturating_add(under(ASK_BODY));
    let set = Name::parse(WAIT_SET).map_err(|why| failure_of(run, format!("no set {WAIT_SET}: {why:?}")))?;
    let actors = ids
        .iter()
        .map(|id| name_at_the_door(&set, id))
        .chain([INDEX_ACTOR.to_owned()]);
    for bare in actors {
        let actor = notes.place.actor(&bare);
        let rows = run
            .sim
            .world()
            .rebuilt_rows(&actor)
            .map_err(|why| failure_of(run, format!("{actor}'s files did not rebuild: {why}")))?
            .unwrap_or_default();
        let bytes = rows
            .iter()
            .filter(|(key, _)| key.starts_with(LOG_PREFIX))
            .map(|(_, row)| row.len())
            .fold(0, usize::saturating_add);
        if bytes > most {
            return Err(failure_of(
                run,
                format!("{bare}'s log holds {bytes} bytes, past a checkpoint's room and one commit, {most}"),
            ));
        }
    }
    Ok(())
}
