//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a list that reads one page of a large prefix, counting rows read"
//!
//! An actor holds thousands of rows under one prefix. A page costs what it returns, however large the
//! prefix is: the rows read are about as many as the rows given. Walking the pages from each last key
//! gives every row once, in order.
use super::kit::{Asks, Condition, KitActor, ask_until_answered, is_up, soak, start, verdict};
use crate::Ending;
use crate::sample::row_key;
use crate::workload::Writes;
use temper_sim::{Failure, Sim};

const ACTOR: &str = "large";
const ROWS: u64 = 5_000;
const PAGE: usize = 100;
/// What a read may go through beyond the rows it gives, to find where the page ends.
const SLACK: u64 = 2;

fn script(sim: &mut Sim<KitActor>, condition: Condition, checks: &mut Asks) -> Result<Result<(), String>, Failure> {
    checks.load = Some(Writes::new());
    soak(sim, condition, checks)?;
    checks.load = None;
    let fill = format!("fill_both 0 {ROWS}");
    let filled = ask_until_answered(sim, checks, ACTOR, fill.as_bytes())?;
    let holder = checks.holders.get(ACTOR).copied();
    let Some(holder) = holder.filter(|holder| filled.is_some() && is_up(&sim.world(), *holder)) else {
        return Ok(Err("the rows were never written: nothing tested".to_owned()));
    };
    let mut start_key = row_key(0);
    let mut seen = 0;
    while seen < ROWS {
        let page = match sim.list_page(holder, ACTOR, b"row/", &start_key, PAGE) {
            Ok(Some(page)) => page,
            Ok(None) => return Ok(Err(format!("node {holder} could not read a page of {ACTOR}"))),
            Err(why) => return Ok(Err(format!("a page of {ACTOR} failed: {why}"))),
        };
        if page.rows.is_empty() {
            return Ok(Err(format!("the pages ended after {seen} of {ROWS} rows")));
        }
        if page.rows.len() > PAGE {
            return Ok(Err(format!("a page of at most {PAGE} gave {} rows", page.rows.len())));
        }
        if page.rows_read > page.rows.len() as u64 + SLACK {
            return Ok(Err(format!(
                "a page of {} rows read {} rows",
                page.rows.len(),
                page.rows_read
            )));
        }
        for (key, _) in &page.rows {
            if *key != row_key(seen) {
                return Ok(Err(format!("row {seen} came as {}", String::from_utf8_lossy(key))));
            }
            seen += 1;
        }
        start_key = row_key(seen);
    }
    Ok(Ok(()))
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = Asks::default();
    let mut sim = start::<KitActor>(seed, condition, condition.options(6_000));
    let (failure, fact) = match script(&mut sim, condition, &mut checks) {
        Ok(fact) => (None, fact),
        Err(failure) => (Some(failure), Ok(())),
    };
    verdict(&sim, condition, failure, fact)
}
