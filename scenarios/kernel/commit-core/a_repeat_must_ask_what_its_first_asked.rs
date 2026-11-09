//! covers = ["S-COMMIT-03"]
//! route = "dst"
//!
//! A repeat is the same key with the same action, the same params and the same principal, and the params hold what the
//! move is for: the record it moves. So one key on another record of the same actor is no repeat of the first: it is a
//! typed conflict, it commits nothing, and it hears nothing of the first's receipt. The same key on the same record is
//! a repeat, whichever order its input came in, and is told its first receipt.
use super::books::{Books, Script, int, move_of, name, script_then_faults};
use super::orders::{LogRule, LogView};
use crate::Ending;
use temper_ir::values::{OpaqueId, Value};
use temper_kernel::commit::{MoveReply, MoveRequest, RefusedFor};
use temper_sim::{Failure, Options};

const ACCOUNT: &str = "keyed";
/// The ids of two children of `ACCOUNT`, by the id type's one constructor.
const FIRST_CHILD: &str = "5:keyeda";
const SECOND_CHILD: &str = "5:keyedb";

#[derive(Debug, Default)]
struct NoRule;
impl LogRule for NoRule {
    fn view(&mut self, _: &LogView) -> Result<(), String> {
        Ok(())
    }
}

type Run = Script<Books, NoRule>;

fn post(part: &str, key: &str) -> MoveRequest {
    move_of(
        "Post",
        ACCOUNT,
        key,
        vec![("amount", int(1)), ("part", Value::Text(part.to_owned()))],
    )
}

fn settle(child: &str) -> MoveRequest {
    MoveRequest {
        record: OpaqueId::new(child.to_owned()),
        ..move_of("Settle", ACCOUNT, "one-key", vec![("amount", int(2))])
    }
}

fn asked(run: &mut Run, request: &MoveRequest) -> Result<MoveReply, Failure> {
    let body = request.to_bytes().expect("a request of this app has a form");
    let told = run.ask(1, ACCOUNT, &body)?;
    match MoveReply::from_bytes(&told) {
        Ok(reply) => Ok(reply),
        Err(why) => run.fail(format!("a reply does not read: {why:?}")),
    }
}

fn script(run: &mut Run) -> Result<(), Failure> {
    run.moved(1, &move_of("Open", ACCOUNT, "open", vec![]))?;
    run.moved(1, &post("a", "post-a"))?;
    run.moved(1, &post("b", "post-b"))?;
    let MoveReply::Applied { position } = asked(run, &settle(FIRST_CHILD))? else {
        return run.fail("a move on a child should have committed");
    };
    let before = run.log_on(1, ACCOUNT)?.len();
    // The same action, the same input and the same caller, on the other child.
    let other = asked(run, &settle(SECOND_CHILD))?;
    if other
        != (MoveReply::Refused {
            reason: RefusedFor::KeyConflict,
        })
    {
        return run.fail(format!(
            "one key on another record answered {other:?}, and the first it holds is at {position}"
        ));
    }
    // The same request again is a repeat, and so is the same input in another order.
    let again = asked(run, &settle(FIRST_CHILD))?;
    if again != (MoveReply::Replayed { position }) {
        return run.fail(format!("a repeat of the move at {position} answered {again:?}"));
    }
    let mut reordered = post("a", "post-a");
    reordered.input.reverse();
    let first_post = run
        .log_on(1, ACCOUNT)?
        .iter()
        .find(|one| one.action == name("Post"))
        .map(|one| one.position);
    let told = asked(run, &reordered)?;
    if !matches!(told, MoveReply::Replayed { position } if Some(position) == first_post) {
        return run.fail(format!("a repeat with its input in another order answered {told:?}"));
    }
    let commit = run.log_on(1, ACCOUNT)?;
    if commit.len() != before {
        return run.fail(format!(
            "a conflict and a repeat took the log from {before} to {} rows",
            commit.len()
        ));
    }
    if !commit
        .iter()
        .any(|one| one.written.iter().any(|written| written.record == name("Entry")))
    {
        return run.fail("no commit wrote a child: nothing tested");
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    script_then_faults::<Books, _>(seed, options, NoRule, script)
}
