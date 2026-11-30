//! A read of a record whose actor's log a checkpoint has taken out is still held to its log at the position it names
//! (S-LOG-03, a_read_holds_its_log_at_its_position, scenarios/suite/inv_reads.rs): a run that installs the jots
//! (heavy.rs: the waits app with a text field `note` and a move `jot` that rewrites it on a settled wait) through the
//! front with the seed's faults held (`Run::start_set_up_before_the_faults`, decision 207), ends the faults
//! (`Sim::quiet`), opens one wait and settles it, and rewrites its note, each time with about `NOTE_BYTES` of text that
//! differs from the last, until the wait's log in the bucket starts past 0: a checkpoint took out the commits before
//! it (S-LOG-10). It then reads the wait once at the front, and rewrites its note again until the log starts past the
//! position that read names, so a later checkpoint lands between the read's answer and the run's end look.
//!
//! What it holds the run to is the suite's: the one read is judged against its log, at the step it is answered or
//! later, and a read no look could judge breaks a_read_holds_its_log_at_its_position at the run's end, as 'reads not
//! judged: N'. Of its own it holds only that the run reached what it tests: the log started past 0 before the read, the
//! read was answered at a position at or past that start, and the log started past that position before the end.
//!
//! Why: with WRITES_CHECKPOINTS true (release 2, 261d728943) every record actor's log starts at its one checkpoint once
//! a second checkpoint has taken out the commits before it, and the judge held a read only to a log from position 0, so
//! such a read stayed waiting for good and was retried at every look: every_cap_holds_under_small_caps seed 69 went from
//! 780 s at 9ca426d765 to past 2400 s, and S-LOG-03 judged none of those reads (focus, a Forum post,
//! t-v2-judge-decodes-only-new-rows).
//!
//! check = "a_read_past_its_checkpoint_is_judged"
//! covers = ["S-LOG-03"]
//! route = "dst"

use super::heavy::{ASKS, BETWEEN_ASKS, installed_jots, jots, jotted, note_of, posted, stored_rows};
use super::{WAIT_SET, Waits, failure_of, moved, read_one};
use crate::Ending;
use crate::suite::apps;
use crate::suite::front;
use crate::suite::storm::Run;
use temper_sim::Failure;

/// How many jots the run makes at most for its wait's log to start past a position: a checkpoint of the wait holds
/// about one note, and the next is due once the commits after it hold `INDEX_CHECKPOINT_AFTER` times its bytes, so
/// about 11 jots apart.
const MOST_JOTS: usize = 40;

pub fn a_read_past_its_checkpoint_is_judged(seed: u64) -> Ending {
    let started = jots()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|jots| Run::start_set_up_before_the_faults(seed, vec![("jots", jots)]));
    let mut run = match started {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let reached = read_between_checkpoints(&mut run, seed);
    run.ended(reached.err())
}

fn read_between_checkpoints(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let jots = installed_jots(run)?;
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    let id = format!("rc-{seed}");
    let body = apps::json_of(&[]).unwrap_or_default();
    let opened = posted(run, &jots, (&id, "open"), (&body, &format!("{id}-open")))?.filter(front::done);
    if opened.is_none() {
        return Err(failure_of(
            run,
            format!("nothing tested: the open of {id} was told no receipt, once the faults had ended"),
        ));
    }
    moved(run, &jots, (&id, "settle"), &format!("{id}-settle"))?;
    let actor = jots.place.record(WAIT_SET, &id);
    let mut jot = 0;
    let start = jotted_past(run, (&jots, &id, &actor), &mut jot, 0)?;
    let mut read = None;
    for _ in 0..ASKS {
        read = read_one(run, &jots, &id)?;
        if read.is_some() {
            break;
        }
        run.steps(BETWEEN_ASKS)?;
    }
    let Some(read) = read else {
        return Err(failure_of(
            run,
            format!("nothing tested: a single read of {id} was not answered in {ASKS} asks"),
        ));
    };
    if read.position < start {
        return Err(failure_of(
            run,
            format!(
                "nothing tested: a single read of {id} names position {}, before {start}, where its log in the bucket \
                 already started",
                read.position
            ),
        ));
    }
    jotted_past(run, (&jots, &id, &actor), &mut jot, read.position.saturating_add(1)).map(drop)
}

/// The wait's note rewritten, the next jot numbered `jot`, until its log in the bucket starts at `past` or later: where
/// it starts then.
fn jotted_past(
    run: &mut Run,
    (jots, id, actor): (&Waits, &str, &str),
    jot: &mut usize,
    past: u64,
) -> Result<u64, Failure> {
    let least = past.max(1);
    for _ in 0..MOST_JOTS {
        jotted(run, jots, id, (&note_of(*jot), &format!("{id}-jot-{jot}")))?;
        *jot = jot.saturating_add(1);
        let start = stored_rows(run, actor)?.first().map(|(commit, _)| commit.position);
        if let Some(start) = start.filter(|start| *start >= least) {
            return Ok(start);
        }
    }
    Err(failure_of(
        run,
        format!(
            "nothing tested: after {MOST_JOTS} more jots {id}'s log in the bucket does not start at {least} or later"
        ),
    ))
}
