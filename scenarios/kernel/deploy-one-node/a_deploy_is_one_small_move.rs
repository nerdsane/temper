//! covers = ["S-EVOLVE-03"]
//! route = "dst"
//!
//! A deploy is one row of the control actor's log, copies no app data and writes no record, so it costs no more
//! however many records the app holds (L2-183, and the plant that converts every record inside the deploy). With few
//! records and with many: it adds one row to the control log, that row holds no order, no order's log gains a row,
//! no handler runs on any order, none is reloaded, and its row is the same size with many as with few.
use super::deploying::{APP, FIRST, NoMore, Run, SECOND, Tally, control_of, ended, name, on_one_node, order};
use crate::Ending;
use crate::workload::folded;
use temper_sim::Failure;

const FEW: usize = 2;
const MANY: usize = 40;
/// What a time and a position can add to a row's bytes between two runs: their width, and no record.
const WIDTHS_BYTES: usize = 16;

fn deploy_row_size(run: &mut Run<NoMore>, records: usize) -> Result<usize, Failure> {
    let orders: Vec<String> = (0..records).map(|n| order(&format!("o{n}"))).collect();
    for one in &orders {
        run.commits("Open", one)?;
    }
    let before: Vec<usize> = orders
        .iter()
        .map(|one| run.log(one).map(|log| log.len()))
        .collect::<Result<_, _>>()?;
    let proposal = run.admitted(APP, SECOND, FIRST)?;
    let control_rows = run.log(&control_of(APP))?.len();
    run.checks.tally = Tally::default();

    let position = run.deploy(APP, proposal)?;
    run.answered(APP, position)?;

    let log = run.log(&control_of(APP))?;
    if log.len() != control_rows + 1 {
        return run.fail(format!(
            "a deploy took {} rows of the control actor's log",
            log.len().saturating_sub(control_rows)
        ));
    }
    let Some(row) = log.iter().find(|commit| commit.position == position) else {
        return run.fail(format!("a deploy answered position {position}, and no such row"));
    };
    if row.written.iter().any(|one| one.record == name("Order")) {
        return run.fail(format!(
            "a deploy's own row wrote {} records of the app's",
            row.written.len()
        ));
    }
    let size = match row.to_row() {
        Ok(bytes) => bytes.len(),
        Err(why) => return run.fail(format!("a deploy's row has no form: {why:?}")),
    };
    let tally = &run.checks.tally;
    let ran_on_orders = orders.iter().filter(|one| tally.started.contains_key(*one)).count();
    if ran_on_orders != 0 || !tally.restores.is_empty() {
        return run.fail(format!(
            "a deploy ran handlers on {ran_on_orders} of {records} orders and restored {:?}",
            tally.restores
        ));
    }
    for (one, rows) in orders.iter().zip(&before) {
        let now = run.log(one)?.len();
        if now != *rows {
            return run.fail(format!("a deploy took {one}'s log from {rows} rows to {now}"));
        }
    }
    Ok(size)
}

fn measured(seed: u64, records: usize) -> Result<(usize, String), Ending> {
    let mut run =
        Run::start(seed, on_one_node(0), NoMore).map_err(|failure| Ending::failed(failure.trace, failure.message))?;
    match deploy_row_size(&mut run, records) {
        Ok(size) => Ok((size, run.sim.trace_hash())),
        Err(failure) => Err(ended(&run, Some(failure))),
    }
}

pub fn run(seed: u64) -> Ending {
    let (few, few_trace) = match measured(seed, FEW) {
        Ok(got) => got,
        Err(ending) => return ending,
    };
    let (many, many_trace) = match measured(seed, MANY) {
        Ok(got) => got,
        Err(ending) => return ending,
    };
    let trace = folded(&[few_trace, many_trace]);
    if many > few + WIDTHS_BYTES {
        return Ending::failed(
            trace,
            format!("a deploy's row is {few} bytes with {FEW} records and {many} with {MANY}"),
        );
    }
    Ending::passed(trace)
}
