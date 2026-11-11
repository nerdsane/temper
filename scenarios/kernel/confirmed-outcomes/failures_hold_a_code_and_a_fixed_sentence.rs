//! covers = ["S-COMMIT-02"]
//! route = "dst"
//!
//! An answer to a failure of the store or the runtime holds its code and that code's fixed sentence, and no text from
//! the failure. Three real failures, each of which says something in its own words: a write past the runtime's message
//! limit, which never runs, and is the runtime's; a request no machine can read, whose handler fails naming what it
//! could not read; and a commit on a full disk, in SQLite's words, which is the store's. Each is failed, nothing of it
//! commits, and what the caller hears holds none of the words. Which code the request no machine can read is told is
//! Sesh's question (DST finding 125): its handler fails before it reads or writes a row, the runtime says only that a
//! handler failed, and that is told the store's, so here it is held to a failure in fixed words with no code named.
//! The run then goes on on that record under the seed's faults, which free the full disk when its time comes.
use super::truth::{Run, Truth, note, script_then_faults, write};
use crate::Ending;
use temper_kernel::outcome::{FailureCode, WriteOutcome};
use temper_sim::{Event, Failure, Step};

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

/// The caller heard this failure as failed, with this code if one is named, in the words of the code alone.
fn failed_in_fixed_words(run: &Run<Truth>, what: &str, of: Option<FailureCode>, heard: &Event) -> Result<(), Failure> {
    let Event::NotAnswered { error, .. } = heard else {
        return run.fail(format!("{what} did not fail: {:?}", heard.write_outcome()));
    };
    let outcome = heard.write_outcome();
    let Some(WriteOutcome::Failed { code, .. }) = outcome else {
        return run.fail(format!(
            "{what} failed with {error}, and its caller was told {outcome:?}"
        ));
    };
    if of.is_some_and(|of| code != of) {
        return run.fail(format!(
            "{what} is a failure of {of:?}, and its caller was told {code:?}: {}",
            code.sentence()
        ));
    }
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

fn script(run: &mut Run<Truth>) -> Result<(), Failure> {
    run.committed(1, ORDER, &write("Open", ORDER, 1))?;

    let too_large = note(ORDER, 2, &"x".repeat(TOO_LARGE_BYTES));
    let heard = run.ask(1, ORDER, &too_large)?;
    failed_in_fixed_words(
        run,
        "a write past the message limit",
        Some(FailureCode::Runtime),
        &heard,
    )?;

    let heard = run.ask(1, ORDER, NOT_A_REQUEST)?;
    failed_in_fixed_words(run, "a request no machine can read", None, &heard)?;

    run.sim.apply(Step::FillDisk(1, Some(0)), &mut run.checks)?;
    let full = note(ORDER, 3, &"x".repeat(LARGE_BYTES));
    let heard = run.ask(1, ORDER, &full)?;
    failed_in_fixed_words(run, "a commit on a full disk", Some(FailureCode::Store), &heard)?;

    let log = run.log_on(1, ORDER)?;
    if log.len() != 1 {
        return run.fail(format!(
            "one move committed and three failed, and the log holds {} commits",
            log.len()
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, script)
}
