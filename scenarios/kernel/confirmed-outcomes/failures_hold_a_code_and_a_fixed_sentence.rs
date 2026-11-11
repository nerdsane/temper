//! covers = ["S-COMMIT-02"]
//! route = "dst"
//!
//! An answer to a failure of the store or the runtime holds its code and that code's fixed sentence, and no
//! text from the failure. Three real failures, each of which says something in its own words: a write past the
//! runtime's message limit, which never runs; a request no machine can read, whose handler fails naming what
//! it could not read; and a commit on a full disk, in SQLite's words. Each is failed, nothing of it commits, and
//! what the caller hears holds none of the words. Once the disk has room again the same actor commits.
use super::truth::{Caller, Run, note, number_of, read, scripted, write};
use crate::Ending;
use temper_kernel::outcome::WriteOutcome;
use temper_sim::{Event, Failure, Options, Step};

const ORDER: &str = "failing";
/// Past the runtime's limit on a message.
const TOO_LARGE_BYTES: usize = 5 * 1024 * 1024;
/// More than a commit can put on a disk with no room.
const LARGE_BYTES: usize = 64 * 1024;
const NOT_A_REQUEST: &[u8] = b"no machine reads this";

/// The words whatever failed used, between the quotes of what the caller was told.
fn its_words(error: &str) -> Option<&str> {
    let from = error.find('"')?;
    let to = error.rfind('"')?;
    (from < to).then(|| &error[from + 1..to])
}

/// The caller heard this failure as failed, in the words of the code alone.
fn failed_in_fixed_words(run: &Run<Caller>, what: &str, heard: &Event) -> Result<(), Failure> {
    let Event::NotAnswered { error, .. } = heard else {
        return run.fail(format!("{what} did not fail: {:?}", heard.write_outcome()));
    };
    let outcome = heard.write_outcome();
    let Some(WriteOutcome::Failed { code, .. }) = outcome else {
        return run.fail(format!(
            "{what} failed with {error}, and its caller was told {outcome:?}"
        ));
    };
    let said = format!("{outcome:?} {}", code.sentence());
    if its_words(error).is_some_and(|words| said.contains(words)) {
        return run.fail(format!(
            "{what}: what its caller was told holds what failed said: {said}"
        ));
    }
    if said.contains("database") || said.contains("SQLite") || said.contains("disk") {
        return run.fail(format!("{what}: what its caller was told names the store: {said}"));
    }
    Ok(())
}

fn script(run: &mut Run<Caller>) -> Result<(), Failure> {
    let opened = run.committed(1, ORDER, &write("Open", ORDER, 1))?;

    let too_large = note(ORDER, 2, &"x".repeat(TOO_LARGE_BYTES));
    let heard = run.ask(1, ORDER, &too_large)?;
    failed_in_fixed_words(run, "a write past the message limit", &heard)?;

    let heard = run.ask(1, ORDER, NOT_A_REQUEST)?;
    failed_in_fixed_words(run, "a request no machine can read", &heard)?;

    run.sim.apply(Step::FillDisk(1, Some(0)), &mut run.checks)?;
    let full = note(ORDER, 3, &"x".repeat(LARGE_BYTES));
    let heard = run.ask(1, ORDER, &full)?;
    failed_in_fixed_words(run, "a commit on a full disk", &heard)?;

    let log = run.log_on(1, ORDER)?;
    if log.len() != 1 {
        return run.fail(format!(
            "one move committed and three failed, and the log holds {} commits",
            log.len()
        ));
    }

    // The disk has room again once the time the run gave its fill is up, as the simulator's watcher holds it to.
    if let Some(until_ms) = run.sim.disk_full_until(1) {
        let now_ms = run.sim.world().elapsed_ms();
        let up = run.up();
        run.pass(until_ms.saturating_sub(now_ms).saturating_add(1), &up)?;
    }
    run.sim.apply(Step::FillDisk(1, None), &mut run.checks)?;
    let (fields, reflects) = run.found(1, ORDER, &read(ORDER))?;
    if number_of(&fields, "last") != Some(1) || reflects.position != Some(opened.position) {
        return run.fail(format!(
            "after three failed writes the record holds {:?} at {reflects:?}",
            number_of(&fields, "last")
        ));
    }
    let next = run.committed(1, ORDER, &note(ORDER, 4, "room again"))?;
    if next.position != opened.position + 1 {
        return run.fail(format!(
            "the first commit after three failed writes is at {}, after {}",
            next.position, opened.position
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    scripted(seed, options, Caller::default(), script)
}
