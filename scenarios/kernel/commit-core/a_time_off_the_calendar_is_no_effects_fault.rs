//! covers = ["S-COMMIT-02"]
//! route = "dst"
//!
//! A move whose time has no calendar date could not run, and it says that: the time is the move's, so no effect of it
//! is named as what could not apply, and an author is not sent looking for what is wrong with a field. The same move on
//! a clock back on the calendar commits, and reads the year its time is in.
use super::books::{self, Script, action, from, move_of, name, number, script_then_faults, set};
use super::orders::{LogRule, LogView};
use crate::Ending;
use temper_ir::kinds::App;
use temper_ir::kinds::expr::{CalendarPart, Expr};
use temper_ir::values::Type;
use temper_kernel::commit::{MachineFrom, MoveTable, RefusedFor, Serving};
use temper_sim::{Failure, Options, Step};
use temper_step::TransitionTable;

const ACCOUNT: &str = "dated";
/// From any clock a run reaches, past what the calendar can count in milliseconds from its anchor.
const PAST_THE_CALENDAR_MS: i64 = i64::MAX;
/// The year a clock near zero is in.
const FIRST_YEAR: i128 = 1970;

fn app() -> App {
    let mut app = books::app();
    if let Some(account) = app.records.iter_mut().find(|record| record.name == name("Account")) {
        account.fields.push(books::field("year", Type::Int, None));
    }
    let the_year = Expr::Calendar {
        part: CalendarPart::Year,
        of: Box::new(books::now()),
    };
    app.actions.push(action(
        "Date",
        "Account",
        from(&["Active"]),
        vec![set("year", the_year)],
        vec![],
    ));
    // Under a real default deny these moves need their permits. Who may move is not what this scenario asks.
    app.policy = books::everyone_moves(&app.actions);
    app
}

#[derive(Debug)]
struct DatedApp;
impl MoveTable for DatedApp {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: books::BUNDLE.to_owned(),
            control_position: books::CONTROL_POSITION,
        }
    }
}

type Dated = MachineFrom<DatedApp>;

#[derive(Debug, Default)]
struct NoRule;
impl LogRule for NoRule {
    fn view(&mut self, _: &LogView) -> Result<(), String> {
        Ok(())
    }
}

type Run = Script<Dated, NoRule>;

fn script(run: &mut Run) -> Result<(), Failure> {
    run.moved(1, &move_of("Open", ACCOUNT, "open", vec![]))?;
    let dated = run.moved(1, &move_of("Date", ACCOUNT, "dated", vec![]))?;
    let commit = run.commit_at(1, ACCOUNT, dated)?;
    let wrote = commit.written.iter().find(|one| one.record == name("Account"));
    let year = wrote.and_then(|one| number(one.fields.get(&name("year"))));
    if year != Some(FIRST_YEAR) {
        return run.fail(format!("a move on the calendar read the year as {year:?}"));
    }
    run.sim.apply(Step::SkewWall(1, PAST_THE_CALENDAR_MS), &mut run.eyes)?;
    let reason = run.refused(1, &move_of("Date", ACCOUNT, "off", vec![]))?;
    match &reason {
        RefusedFor::CouldNotRun { why } if why.contains("TimeOffTheCalendar") => Ok(()),
        other => run.fail(format!(
            "a move off the calendar was refused for {other:?}, which is no effect's doing"
        )),
    }
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    script_then_faults::<Dated, _>(seed, options, NoRule, script)
}
