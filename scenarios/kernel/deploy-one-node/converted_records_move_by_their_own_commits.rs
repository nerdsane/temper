//! covers = ["S-EVOLVE-03"]
//! route = "dst"
//!
//! A record a converter changes is converted after the deploy, by its own journaled move, and never in the deploy
//! move. Before then every read sees it as the converter maps it and writes nothing. The next move on it first
//! commits its conversion, one row, and then runs. A record no one moves is converted by a background pass, one row,
//! with no request asking. Once converted it is not converted again.
use super::deploying::{
    APP, CONVERTED, CONVERTING, FIRST, NoMore, PLAIN, Run, control_of, label_of, name, order, scripted, served_by,
};
use crate::Ending;
use temper_ir::values::Value;
use temper_sim::Failure;

/// How long a background pass has to reach a record no one asks for, in steps of half a minute.
const MOST_WAITS: usize = 40;
const HALF_A_MINUTE_MS: u64 = 30_000;

fn reads_label(run: &mut Run<NoMore>, actor: &str, label: &str) -> Result<(), Failure> {
    let fields = run.read(actor)?;
    if fields.get(&name("label")) != Some(&Value::Text(label.to_owned())) {
        return run.fail(format!(
            "a read of {actor} must see its label as {label}, and it reads {fields:?}"
        ));
    }
    Ok(())
}

fn script(run: &mut Run<NoMore>) -> Result<(), Failure> {
    let (moved, quiet) = (order("moved"), order("quiet"));
    for one in [&moved, &quiet] {
        let opened = run.commits("Open", one)?;
        if label_of(&opened) != Some(PLAIN) {
            return run.fail(format!("an order opened under {FIRST} holds {:?}", label_of(&opened)));
        }
    }
    let rows_moved = run.log(&moved)?.len();
    let rows_quiet = run.log(&quiet)?.len();

    let position = run.deployed(APP, CONVERTING, FIRST)?;
    let control_log = run.log(&control_of(APP))?;
    let deploy = control_log.iter().find(|commit| commit.position == position);
    if deploy.is_none_or(|commit| commit.written.iter().any(|one| one.record == name("Order"))) {
        return run.fail("a deploy's own row converted a record, or there is no such row");
    }
    if run.log(&moved)?.len() != rows_moved {
        return run.fail("a deploy wrote into a record's log");
    }

    // A read sees it converted, and writes nothing.
    reads_label(run, &moved, CONVERTED)?;
    reads_label(run, &moved, CONVERTED)?;
    if run.log(&moved)?.len() != rows_moved {
        return run.fail("a read of a record not yet converted wrote a row");
    }

    // The next move converts it first, by a row of its own.
    let touched = run.runs_under(&moved, CONVERTING)?;
    let log = run.log(&moved)?;
    if log.len() != rows_moved + 2 {
        return run.fail(format!(
            "the first move after a deploy took {moved}'s log from {rows_moved} rows to {}, and it must add its \
             conversion and itself",
            log.len()
        ));
    }
    let conversion = &log[rows_moved];
    if conversion.action == touched.action || label_of(conversion) != Some(CONVERTED) {
        return run.fail(format!(
            "the row before the first move after a deploy is {} with the label {:?}, and it must be the conversion",
            conversion.action.as_str(),
            label_of(conversion)
        ));
    }
    if conversion.bundle != CONVERTING || conversion.position >= touched.position {
        return run.fail(format!(
            "a conversion ran under {} at {}",
            conversion.bundle, conversion.position
        ));
    }
    if label_of(&touched) != Some(CONVERTED) || served_by(&touched) != Some(CONVERTING) {
        return run.fail(format!("the move after a conversion left {:?}", label_of(&touched)));
    }

    // It is not converted again.
    run.runs_under(&moved, CONVERTING)?;
    if run.log(&moved)?.len() != rows_moved + 3 {
        return run.fail("a record already converted was converted again");
    }

    // A record no one moves gets there by the background pass.
    for _ in 0..MOST_WAITS {
        if run.sim.world().nodes().iter().any(|node| node.ready(&quiet)) && run.log(&quiet)?.len() > rows_quiet {
            break;
        }
        run.pass(HALF_A_MINUTE_MS)?;
    }
    reads_label(run, &quiet, CONVERTED)?;
    let log = run.log(&quiet)?;
    if log.len() != rows_quiet + 1 {
        return run.fail(format!(
            "with no one asking, {quiet}'s log went from {rows_quiet} rows to {}, and a background pass must add one",
            log.len()
        ));
    }
    if label_of(&log[rows_quiet]) != Some(CONVERTED) {
        return run.fail(format!(
            "a background pass left the label {:?}",
            label_of(&log[rows_quiet])
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, NoMore, script)
}
