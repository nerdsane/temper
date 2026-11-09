//! covers = ["S-COMMIT-02"]
//! route = "dst"
//!
//! A read answers from the fold of its actor's log: what the record it names holds, by type and id, at the last
//! position, and nothing else. A record of another type under the same id is not it, so a read of one that is not
//! there is absent, however like it another is. A child reads under its own type, and a read writes nothing.
use crate::Ending;
use crate::kernel_commit_core::books::{self, Books, Script, int, move_of, name, number, script_then_faults};
use crate::kernel_commit_core::orders::{LogRule, LogView};
use std::collections::BTreeMap;
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::outcome::{CallEnded, ReadOutcome, ReadRequest, read_outcome};
use temper_sim::{Failure, Options};

const ACCOUNT: &str = "named";
/// The id a child made of `ACCOUNT` and this part has.
const CHILD: &str = "5:namedp";

#[derive(Debug, Default)]
struct NoRule;
impl LogRule for NoRule {
    fn view(&mut self, _: &LogView) -> Result<(), String> {
        Ok(())
    }
}

type Run = Script<Books, NoRule>;

fn read(run: &mut Run, record: &str, id: &str) -> Result<ReadOutcome, Failure> {
    let asked = ReadRequest {
        record: name(record),
        id: OpaqueId::new(id.to_owned()),
        principal: books::the_agent(),
    };
    let body = asked.to_bytes().expect("a read of this app has a form");
    let told = run.ask(1, ACCOUNT, &body)?;
    Ok(read_outcome(ACCOUNT, CallEnded::Replied(&told)))
}

fn found(run: &mut Run, record: &str, id: &str) -> Result<(BTreeMap<Name, Value>, Option<u64>), Failure> {
    match read(run, record, id)? {
        ReadOutcome::Found { fields, reflects } => Ok((fields, reflects.position)),
        other => run.fail(format!("a read of {record} {id} answered {other:?}")),
    }
}

fn absent(run: &mut Run, record: &str, id: &str, last: u64) -> Result<(), Failure> {
    match read(run, record, id)? {
        ReadOutcome::Absent { reflects } if reflects.position == Some(last) => Ok(()),
        other => run.fail(format!(
            "a read of {record} {id}, which is not there, answered {other:?}, on a log whose last position is {last}"
        )),
    }
}

fn script(run: &mut Run) -> Result<(), Failure> {
    run.moved(1, &move_of("Open", ACCOUNT, "open", vec![]))?;
    run.moved(
        1,
        &move_of(
            "Post",
            ACCOUNT,
            "post",
            vec![("amount", int(4)), ("part", Value::Text("p".to_owned()))],
        ),
    )?;
    let last = run.moved(1, &move_of("Deposit", ACCOUNT, "deposit", vec![("amount", int(3))]))?;
    let (account, at) = found(run, "Account", ACCOUNT)?;
    if number(account.get(&name("balance"))) != Some(7) || at != Some(last) {
        return run.fail(format!("a read of an account answered {account:?} at {at:?}"));
    }
    let (entry, at) = found(run, "Entry", CHILD)?;
    if number(entry.get(&name("amount"))) != Some(4) || at != Some(last) {
        return run.fail(format!("a read of a child answered {entry:?} at {at:?}"));
    }
    // The same ids under types they are not of.
    absent(run, "Entry", ACCOUNT, last)?;
    absent(run, "Account", CHILD, last)?;
    absent(run, "Audit", ACCOUNT, last)?;
    absent(run, "Account", "no-such-id", last)?;
    let log = run.log_on(1, ACCOUNT)?;
    if log.len() != usize::try_from(last + 1).unwrap_or(usize::MAX) {
        return run.fail(format!("reads took a log of {} moves to {} rows", last + 1, log.len()));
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
