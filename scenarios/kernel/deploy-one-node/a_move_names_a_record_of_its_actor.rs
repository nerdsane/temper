//! covers = ["S-COMMIT-04"]
//! route = "dst"
//!
//! A record is committed in the actor its id names. A request that reaches one actor and names a record of another is
//! refused and commits nothing there: its first move makes no second record beside the actor's own, and any other move
//! finds nothing to act on, whatever the caller says it is about. The move on the record it names, in its own actor, goes
//! on as before.
use super::deploying::{NoMore, Run, move_body, on_one_node, order, read_body, scripted_with};
use crate::Ending;
use temper_kernel::commit::{MoveReply, RefusedFor};
use temper_kernel::outcome::{CallEnded, ReadOutcome, read_outcome};
use temper_sim::Failure;

fn script(run: &mut Run<NoMore>) -> Result<(), Failure> {
    let (mine, theirs) = (order("mine"), order("theirs"));
    run.commits("Open", &mine)?;
    run.commits("Open", &theirs)?;
    let rows = run.log(&mine)?.len();

    // A first move on my actor, of a record that names another's.
    let key = run.key();
    let asked = move_body("Open", "a-record-of-no-actor-here", &key);
    let heard = run.ask(&mine, &asked)?;
    let reply = MoveReply::from_bytes(&heard);
    if matches!(reply, Ok(MoveReply::Applied { .. })) {
        let now = run.log(&mine)?;
        let wrote: Vec<String> = now
            .iter()
            .flat_map(|commit| commit.written.iter().map(|one| one.id.as_str().to_owned()))
            .collect();
        let read = run.ask(&mine, &read_body("a-record-of-no-actor-here"))?;
        let found = read_outcome(&mine, CallEnded::Replied(&read));
        return run.fail(format!(
            "a move naming a record of no actor here committed on {mine}, from {rows} rows to {}, writing {wrote:?}; a read of that id there hears {found:?}",
            now.len()
        ));
    }
    if !matches!(
        reply,
        Ok(MoveReply::Refused {
            reason: RefusedFor::NoSuchRecord
        })
    ) {
        return run.fail(format!("a move of a record of no actor here answered {reply:?}"));
    }
    if run.log(&mine)?.len() != rows {
        return run.fail("a refused move left a row");
    }

    // A move of another actor's record, sent to mine.
    let key = run.key();
    let asked = move_body("Touch", &theirs, &key);
    let heard = run.ask(&mine, &asked)?;
    if !matches!(
        MoveReply::from_bytes(&heard),
        Ok(MoveReply::Refused {
            reason: RefusedFor::NoSuchRecord
        })
    ) {
        return run.fail("a move of another actor's record was not refused as finding nothing here");
    }
    let read = run.ask(&mine, &read_body(&theirs))?;
    if !matches!(
        read_outcome(&mine, CallEnded::Replied(&read)),
        ReadOutcome::Absent { .. }
    ) {
        return run.fail("a read here of another actor's record found something");
    }
    if run.log(&mine)?.len() != rows {
        return run.fail("a move of another actor's record left a row here");
    }

    // My own record's move still goes on.
    run.commits("Touch", &mine)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted_with(seed, on_one_node(0), NoMore, script)
}
