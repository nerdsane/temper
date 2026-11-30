//! A list converges on its records' logs with nothing moving them (S-READ-04, S-READ-02): a run that installs the waits
//! through the front with the seed's faults held (`Run::start_set_up_before_the_faults`, decision 207), then turns them
//! on, opens a few waits of its own and settles some, and then moves none of them again. The waits left waiting lapse by their timers, a move no caller asks
//! for and no later move follows. From then on it reads the whole list of waits, ordered by id and page by page, beside a
//! single read of each wait it made, round after round: first with the run's faults on in between, then once they have
//! ended (`Sim::quiet`, the run's liveness tail), for as long as the index may take to catch up.
//!
//! What it holds the list to, as an observer at the front sees it:
//! - in every round, faults on or not, no row is ahead of its record: a single read of it, made after the list,
//!   reflects that position or a later one, and at the same position it holds the same fields;
//! - once the faults have ended, the list catches up with no move to help it: within [`CATCH_UP_MS`] every wait is
//!   listed at the position its single read reflects, lapsed if it was left waiting, so a feed lost with its node under
//!   the faults, or a record the index never heard of, is caught up from the logs themselves and not by a later move of
//!   that record; and a wait whose opening move was lost under the faults, which a single read finds no record of, is
//!   never listed;
//! - once caught up, the total (`$count=true`) is the number of rows the pages held.
//!
//! Why the catch-up is asked only after the faults: what SPEC promises will come in the end can be seen to come in
//! bounded time only once faults stop (`Sim::quiet`); under faults that go on, a node may end before any work it began
//! is done, and a single read may be refused as often as a list.
//!
//! check = "a_list_catches_up_with_no_move_left"
//! covers = ["S-READ-04"]
//! route = "dst"

use super::{Read, Seen, failure_of, got, moved, objects_in, read_of, value_after, waits_of};
use crate::Ending;
use crate::suite::front;
use crate::suite::storm::Run;
use temper_sim::Failure;

/// The record type the waits app keeps.
const WAIT_SET: &str = "Wait";
/// How many waits the scenario opens of its own.
const WAITS: usize = 7;
/// How many rows a page holds at most, so that the list takes several pages.
const PAGE: usize = 3;
/// How many rounds the list is read with the run's faults on, so feeds, crashes, takeovers and lapses happen in between.
const ROUNDS_UNDER_FAULTS: usize = 12;
/// How many steps of the run go by between rounds.
const BETWEEN_ROUNDS: usize = 60;
/// How long on the run's clock, once the faults have ended, the list may take to catch up with the single reads: three
/// of the index's catch-up passes, which a node makes over each app it serves soon after it starts and every five
/// minutes after (`temper_ir::limits::INDEX_PASS_EVERY`).
const CATCH_UP_MS: u64 = 15 * 60 * 1_000;
/// How many pages one list may take before the scenario says it never ended.
const MOST_PAGES: usize = 64;

pub fn a_list_catches_up_with_no_move_left(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = caught_up_from_the_logs(&mut run, seed);
    run.ended(judged.err())
}

/// What a whole list was: every row and the last page's total, or none if a page was not answered now, or why it was not
/// one.
pub(super) type Listed = Result<Option<(Vec<Seen>, Option<u64>)>, String>;

/// The whole list of waits, unfiltered and ordered by id, read page by page through each page's next link.
pub(super) fn the_whole_list(run: &mut Run, waits: &super::Waits) -> Result<Listed, Failure> {
    let mut path = format!(
        "/apps/{}/tdata/{WAIT_SET}?$orderby=id&$top={PAGE}&$count=true",
        waits.app
    );
    let mut rows = Vec::new();
    let mut count = None;
    for _ in 0..MOST_PAGES {
        let Some(answer) = got(run, waits, &path)? else {
            return Ok(Ok(None));
        };
        let text = String::from_utf8_lossy(&answer.body).into_owned();
        if answer.status == 503 {
            return Ok(Ok(None));
        }
        if !front::done(&answer) {
            return Ok(Err(format!("the list page {path} answered {}: {text}", answer.status)));
        }
        let Some(listed) = value_after(&text, "rows") else {
            return Ok(Err(format!("the list page {path} holds no rows: {text}")));
        };
        for row in objects_in(&listed) {
            let (Some(id), Some(position), Some(fields)) = (
                value_after(&row, "id"),
                value_after(&row, "position").and_then(|at| at.parse().ok()),
                value_after(&row, "fields"),
            ) else {
                return Ok(Err(format!(
                    "a row of the list page {path} names no id, position or fields: {row}"
                )));
            };
            rows.push(Seen {
                id: id.trim_matches('"').to_owned(),
                position,
                fields,
            });
        }
        count = front::number(&answer, "count").or(count);
        match front::said(&answer, "next") {
            Some(next) => path = format!("/apps/{}/tdata/{WAIT_SET}{next}", waits.app),
            None => return Ok(Ok(Some((rows, count)))),
        }
    }
    Ok(Err(format!("the list took more than {MOST_PAGES} pages")))
}

fn caught_up_from_the_logs(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(waits) = waits_of(run) else {
        return Err(failure_of(
            run,
            "nothing tested: the setup installed no waits through the front to list".to_owned(),
        ));
    };
    // Every third is settled, so it stays as it is; the rest wait, and their timers lapse them with no one asking.
    let ids: Vec<String> = (0..WAITS).map(|at| format!("cw-{seed}-{at}")).collect();
    for (at, id) in ids.iter().enumerate() {
        moved(run, &waits, (id, "open"), &format!("{id}-open"))?;
        if at.checked_rem(3) == Some(2) {
            moved(run, &waits, (id, "settle"), &format!("{id}-settle"))?;
        }
    }
    for round in 0..ROUNDS_UNDER_FAULTS {
        run.steps(BETWEEN_ROUNDS)?;
        judged_round(run, &waits, &ids, round)?;
    }
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    let quiet_at = run.sim.world().elapsed_ms();
    let mut last = String::from("no round after the faults");
    let mut round = ROUNDS_UNDER_FAULTS;
    while run.sim.world().elapsed_ms() <= quiet_at.saturating_add(CATCH_UP_MS) {
        let before = run.sim.world().elapsed_ms();
        run.steps(BETWEEN_ROUNDS)?;
        if run.sim.world().elapsed_ms() == before {
            return Err(failure_of(run, format!("the run's clock stood still in round {round}")));
        }
        match judged_round(run, &waits, &ids, round)? {
            Round::CaughtUp => {
                let after = run.sim.world().elapsed_ms().saturating_sub(quiet_at);
                eprintln!("note: seed {seed}: the list caught up in round {round}, {after} ms after the faults ended");
                return Ok(());
            }
            Round::Behind(why) => last = why,
        }
        round = round.saturating_add(1);
    }
    Err(failure_of(
        run,
        format!(
            "in {CATCH_UP_MS} ms after the faults ended, with no move left, the list never caught up with the single reads: {last}"
        ),
    ))
}

/// How a round of the list stood against the single reads.
enum Round {
    CaughtUp,
    Behind(String),
}

/// One round: the whole list, and a single read of each wait after it. A row ahead of its record fails the run; a list
/// behind is why it has not caught up yet.
fn judged_round(run: &mut Run, waits: &super::Waits, ids: &[String], round: usize) -> Result<Round, Failure> {
    let (rows, count) = match the_whole_list(run, waits)? {
        Ok(Some(listed)) => listed,
        Ok(None) => {
            return Ok(Round::Behind(format!(
                "a page of the list was not answered in round {round}"
            )));
        }
        Err(why) => return Err(failure_of(run, why)),
    };
    let mut behind = Vec::new();
    for id in ids {
        let row = rows.iter().find(|row| row.id == *id);
        let read = match (read_of(run, waits, id)?, row) {
            (Read::Record(read), _) => read,
            (Read::NoRecord, None) => continue,
            (Read::NoRecord, Some(row)) => {
                let said = format!(
                    "the list holds {id} at {}, and a later single read finds no such record",
                    row.position
                );
                return Err(failure_of(run, said));
            }
            (Read::NotNow, _) => {
                behind.push(format!("{id}: no single read"));
                continue;
            }
        };
        match row {
            Some(row) if row.position > read.position => {
                let said = format!(
                    "the list holds {id} at {}, past where a later single read finds its log: {}",
                    row.position, read.position
                );
                return Err(failure_of(run, said));
            }
            Some(row) if row.position == read.position && row.fields != read.fields => {
                let said = format!(
                    "at {} the list holds {id} as {} and a single read as {}",
                    row.position, row.fields, read.fields
                );
                return Err(failure_of(run, said));
            }
            Some(row) if row.position == read.position => {}
            Some(row) => behind.push(format!("{id}: listed at {}, read at {}", row.position, read.position)),
            None => behind.push(format!("{id}: not listed, read at {}", read.position)),
        }
    }
    // Each lapse is a move of its own, so a wait still waiting has one to come and is not caught up yet.
    let lapsed_all = ids.iter().enumerate().all(|(at, id)| {
        at.checked_rem(3) == Some(2)
            || rows.iter().all(|row| row.id != *id)
            || rows
                .iter()
                .any(|row| row.id == *id && row.fields.contains("\"status\":\"Lapsed\""))
    });
    if !behind.is_empty() {
        return Ok(Round::Behind(format!("round {round}: {behind:?}")));
    }
    if !lapsed_all {
        return Ok(Round::Behind(format!(
            "round {round}: every wait listed as read, some not lapsed yet"
        )));
    }
    let held = u64::try_from(rows.len()).unwrap_or(u64::MAX);
    if count != Some(held) {
        let said = format!("the list's total says {count:?} and its pages held {held} rows");
        return Err(failure_of(run, said));
    }
    Ok(Round::CaughtUp)
}
