//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "list takes a prefix, a start key and a most-rows limit, so a page costs what it returns"
//!
//! An actor holds rows under one prefix and rows under another that comes after it in key order. Going
//! through the first a page at a time, each from where the last one ended, gives every row under it once
//! and in order, with no page over its limit and nothing from the other prefix.
use super::scripted::{ACTOR, held_by_node_1};
use crate::Ending;
use crate::sample::{Sample, ids_in_reply};
use crate::workload::ending;
use temper_sim::{Event, Failure, Scenario, Sim, World};

const ROWS: u64 = 7;
/// The first write here, after the one `held_by_node_1` makes.
const FIRST: u64 = 2;
const PAGE: u64 = 3;

#[derive(Default)]
struct Watch {
    page: Option<Vec<u64>>,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if let Event::Answered { body, reply, .. } = event
            && body.starts_with(b"page")
        {
            self.page = Some(ids_in_reply(reply));
        }
        Ok(())
    }
}

/// Every page from the first row on, as the actor gave them.
fn pages(seed: u64, checks: &mut Watch) -> Result<(Sim<Sample>, Vec<Vec<u64>>), Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    sim.send(1, ACTOR, format!("bulk {FIRST} {ROWS}").as_bytes(), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    let mut pages = vec![];
    let mut start = FIRST;
    loop {
        checks.page = None;
        sim.send(1, ACTOR, format!("page {start} {PAGE}").as_bytes(), checks)?;
        sim.drive(checks, |_| true, |_| false)?;
        let page = checks.page.take().unwrap_or_default();
        let Some(last) = page.last().copied() else {
            return Ok((sim, pages));
        };
        pages.push(page);
        start = last + 1;
    }
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let (sim, pages) = match pages(seed, &mut checks) {
        Ok(done) => done,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let every: Vec<u64> = (FIRST..FIRST + ROWS).collect();
    let got: Vec<u64> = pages.iter().flatten().copied().collect();
    let last = if got.is_empty() {
        Err("no page held anything: nothing tested".to_owned())
    } else if got != every {
        Err(format!(
            "the pages gave {got:?}, and the rows from the start are {every:?}"
        ))
    } else if pages.iter().any(|page| page.len() > PAGE as usize) {
        Err(format!("a page went over its limit of {PAGE}: {pages:?}"))
    } else if pages.len() < 2 {
        Err(format!("{ROWS} rows in pages of {PAGE} came in one: {pages:?}"))
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
