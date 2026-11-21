//! Lists, through the front, against single reads (S-READ-02, S-READ-04): a run started as the storm starts one, faults on
//! from its first step, installs the waits through the front and opens a few waits of its own, settles some and pokes
//! others, and then reads one filtered, ordered list of them page by page, beside a single read of each wait it made.
//!
//! What it holds each list to, as an observer at the front sees it:
//! - the list is answered (200), as a list of rows, each naming its actor and the position of that actor's log it
//!   reflects;
//! - the pages come in the order asked (`$orderby=id`), each id after the one before, across pages too;
//! - every row meets the filter (`status eq 'Waiting'`) on its own fields;
//! - no row is ahead of its record: a single read of it, made after the list, reflects that position or a later one,
//!   and at the same position it holds the same fields;
//! - the total (`$count=true`) is the number of rows the pages held, once the list has caught up;
//! - the list catches up: every wait a single read finds waiting is listed at the position that read reflects, within a
//!   bounded number of rounds, each round moving the waits it has not caught up with again, since a later feed repairs
//!   a lost one (S-READ-04).
//!
//! check = "lists_match_single_reads"
//! covers = ["S-READ-02"]
//! route = "dst"
//!
//! The wait (S-WORK-04) and the stream (S-READ-06) have scenarios of their own beside this one, in waits.rs.

use temper_ir::kinds::principal::CallerKind;
use temper_ir::values::Value;

use crate::client::To;
use crate::suite::apps::{self, Place};
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Made, Run, person_of};
use crate::{Ending, Entry};
use temper_sim::Failure;

mod sources;
mod waits;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "lists_match_single_reads",
        run: lists_match_single_reads,
    },
    Entry {
        name: "a_wait_answers_the_move_it_waits_for",
        run: waits::a_wait_answers_the_move_it_waits_for,
    },
    Entry {
        name: "an_install_names_the_commit_it_came_from",
        run: sources::an_install_names_the_commit_it_came_from,
    },
];

/// The record type the waits app keeps, and the field the list filters on.
const WAIT_SET: &str = "Wait";
/// How many waits the scenario opens of its own.
const WAITS: usize = 7;
/// How many rows a page holds at most, so that the list takes several pages.
const PAGE: usize = 2;
/// How many rounds the list has to catch up with the single reads, each round moving the waits it lags on again.
const ROUNDS: usize = 12;
/// How many steps of the run go by between rounds, faults on, so feeds, takeovers and timers happen in between.
const BETWEEN_ROUNDS: usize = 40;
/// How many pages one list may take before the scenario says it never ended.
const MOST_PAGES: usize = 64;

/// Where the waits app this run installed through the front is asked, and who signs its people in.
pub(crate) struct Waits {
    pub(crate) place: Place,
    pub(crate) app: String,
    pub(crate) made: Made,
}

/// The waits app of the first tenant that has one, as the API named it.
pub(crate) fn waits_of(run: &Run) -> Option<Waits> {
    let place = run.places.iter().find_map(|tenant| tenant.waits)?;
    let hex = |id: &str| u128::from_str_radix(id, 16).ok();
    let made = run.made.iter().find(|made| hex(&made.tenant) == Some(place.tenant))?;
    let app = made.apps.iter().find(|(_, id)| hex(id) == Some(place.app))?;
    Some(Waits {
        place,
        app: app.1.clone(),
        made: made.clone(),
    })
}

/// A GET of this path at the fronts by the tenant's first person, signed at each try, until it is over: its last
/// answer, or none if no try was answered.
pub(crate) fn got(run: &mut Run, waits: &Waits, path: &str) -> Result<Option<temper_api::ApiAnswer>, Failure> {
    let (path, issuer) = (path.to_owned(), waits.made.issuer.clone());
    let subject = person_of(0, &waits.made.tenant);
    let request = Box::new(move |now_ms: u64| {
        let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
        front::get(&path, Some(&credential))
    });
    run.at_a_front(To::Any, None, request)
}

/// A move of one of the scenario's waits by the tenant's first person, under this key: its end does not matter here,
/// since every judgement is of what the reads say after it.
pub(crate) fn moved(run: &mut Run, waits: &Waits, (id, action): (&str, &str), key: &str) -> Result<(), Failure> {
    let principal = apps::caller(waits.place.tenant, CallerKind::Person);
    let input: Vec<(String, Value)> = Vec::new();
    let request = apps::a_move(waits.place, (WAIT_SET, id), (action, input), principal, key)
        .map_err(|why| failure_of(run, why))?;
    run.ask(To::Any, &request).map(drop)
}

pub(crate) fn failure_of(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.swarm.seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}

/// What a single read said of one record: the position it reflects and its fields, as the answer's text holds them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Seen {
    pub(crate) id: String,
    pub(crate) position: u64,
    pub(crate) fields: String,
}

/// The text that follows this key in a JSON text, as one whole value: an object or a list to its closing bracket, a
/// string to its closing quote, or a word or number to the next comma or bracket.
pub(crate) fn value_after(text: &str, key: &str) -> Option<String> {
    let at = text.find(&format!("\"{key}\":"))?;
    let rest = &text[at.saturating_add(key.len()).saturating_add(3)..];
    let first = rest.chars().next()?;
    if first == '{' || first == '[' {
        let (open, close) = if first == '{' { ('{', '}') } else { ('[', ']') };
        let mut depth = 0_i64;
        let mut in_text = false;
        let mut escaped = false;
        for (index, letter) in rest.char_indices() {
            if in_text {
                match letter {
                    _ if escaped => escaped = false,
                    '\\' => escaped = true,
                    '"' => in_text = false,
                    _ => {}
                }
                continue;
            }
            match letter {
                '"' => in_text = true,
                _ if letter == open => depth = depth.saturating_add(1),
                _ if letter == close => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some(rest[..=index].to_owned());
                    }
                }
                _ => {}
            }
        }
        return None;
    }
    if first == '"' {
        let end = rest[1..].find('"')?;
        return Some(rest[..end.saturating_add(2)].to_owned());
    }
    let end = rest.find([',', '}', ']']).unwrap_or(rest.len());
    Some(rest[..end].to_owned())
}

/// The items of a JSON list's text, each an object's whole text.
pub(crate) fn objects_in(list: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = list.strip_prefix('[').unwrap_or(list);
    while let Some(start) = rest.find('{') {
        let Some(object) = value_after(&format!("\"o\":{}", &rest[start..]), "o") else {
            break;
        };
        rest = &rest[start.saturating_add(object.len())..];
        found.push(object);
    }
    found
}

/// A single read of one record by the tenant's first person: what it said, or none if it found nothing or was not
/// answered.
pub(crate) fn read_one(run: &mut Run, waits: &Waits, id: &str) -> Result<Option<Seen>, Failure> {
    let path = format!("/apps/{}/tdata/{WAIT_SET}('{id}')", waits.app);
    let Some(answer) = got(run, waits, &path)? else {
        return Ok(None);
    };
    if !front::done(&answer) {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&answer.body).into_owned();
    let (Some(position), Some(fields)) = (front::number(&answer, "position"), value_after(&text, "fields")) else {
        return Ok(None);
    };
    Ok(Some(Seen {
        id: id.to_owned(),
        position,
        fields,
    }))
}

/// One whole list, page after page, as the front answered it: every row, and the last page's total.
struct Listed {
    rows: Vec<Seen>,
    count: Option<u64>,
}

/// The filtered, ordered list of waits, read page by page through each page's next link, or none if a page was not
/// answered now, or why it was not one.
fn the_list(run: &mut Run, waits: &Waits) -> Result<Result<Option<Listed>, String>, Failure> {
    let first = format!(
        "/apps/{}/tdata/{WAIT_SET}?$filter=status%20eq%20'Waiting'&$orderby=id&$top={PAGE}&$count=true",
        waits.app
    );
    let mut path = first;
    let mut rows = Vec::new();
    let mut count = None;
    for _ in 0..MOST_PAGES {
        let Some(answer) = got(run, waits, &path)? else {
            return Ok(Ok(None));
        };
        let text = String::from_utf8_lossy(&answer.body).into_owned();
        // A list a node could not answer now (503) is asked again next round, as a single read is.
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
            None => return Ok(Ok(Some(Listed { rows, count }))),
        }
    }
    Ok(Err(format!("the list took more than {MOST_PAGES} pages")))
}

/// Opens the scenario's waits, settles every third and pokes every second, so the list has rows to leave out and rows
/// that moved.
fn opened(run: &mut Run, waits: &Waits, seed: u64) -> Result<Vec<String>, Failure> {
    let ids: Vec<String> = (0..WAITS).map(|at| format!("lw-{seed}-{at}")).collect();
    for (at, id) in ids.iter().enumerate() {
        moved(run, waits, (id, "open"), &format!("{id}-open"))?;
        if at.checked_rem(3) == Some(2) {
            moved(run, waits, (id, "settle"), &format!("{id}-settle"))?;
        } else if at.checked_rem(2) == Some(1) {
            moved(run, waits, (id, "poke"), &format!("{id}-poke"))?;
        }
    }
    Ok(ids)
}

pub fn lists_match_single_reads(seed: u64) -> Ending {
    let mut run = match Run::start(seed) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    // Its apps come in through the front, as the storm's do, under the same faults, until it has waits to list.
    if let Err(failure) = run.set_up_the_waits() {
        return run.ended(Some(failure));
    }
    let judged = judged_lists(&mut run, seed);
    run.ended(judged.err())
}

fn judged_lists(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(waits) = waits_of(run) else {
        return Err(failure_of(
            run,
            "nothing tested: the setup installed no waits through the front to list".to_owned(),
        ));
    };
    let ids = opened(run, &waits, seed)?;
    let mut last = String::new();
    for round in 0..ROUNDS {
        run.steps(BETWEEN_ROUNDS)?;
        let listed = match the_list(run, &waits)? {
            Ok(Some(listed)) => listed,
            Ok(None) => {
                last = format!("a page of the list was not answered in round {round}");
                continue;
            }
            Err(why) => return Err(failure_of(run, why)),
        };
        // Each id after the one before it, across pages too.
        for pair in listed.rows.windows(2) {
            if pair[0].id >= pair[1].id {
                let said = format!("the list, ordered by id, put {} before {}", pair[0].id, pair[1].id);
                return Err(failure_of(run, said));
            }
        }
        for row in &listed.rows {
            if !row.fields.contains("\"status\":\"Waiting\"") {
                let said = format!(
                    "the list filtered on Waiting holds {} at {}: {}",
                    row.id, row.position, row.fields
                );
                return Err(failure_of(run, said));
            }
        }
        // Each wait's single read, made after the list, so no row may be ahead of it.
        let mut behind = Vec::new();
        for id in &ids {
            let Some(read) = read_one(run, &waits, id)? else {
                behind.push((id.clone(), "poke"));
                continue;
            };
            let row = listed.rows.iter().find(|row| row.id == *id);
            if let Some(row) = row {
                if row.position > read.position {
                    let said = format!(
                        "the list holds {id} at {}, past where a later single read finds its log: {}",
                        row.position, read.position
                    );
                    return Err(failure_of(run, said));
                }
                if row.position == read.position && row.fields != read.fields {
                    let said = format!(
                        "at {} the list holds {id} as {} and a single read as {}",
                        row.position, row.fields, read.fields
                    );
                    return Err(failure_of(run, said));
                }
            }
            let waiting = read.fields.contains("\"status\":\"Waiting\"");
            let caught_up = match row {
                Some(row) => row.position == read.position,
                None => !waiting,
            };
            if !caught_up {
                // The move that takes it on from where the read finds it: a poke while it waits, a reopen once settled,
                // and none once closed or lapsed, whose list row only a feed already on its way can bring up to date.
                let again = if waiting {
                    "poke"
                } else if read.fields.contains("\"status\":\"Settled\"") {
                    "reopen"
                } else {
                    ""
                };
                behind.push((id.clone(), again));
            }
        }
        let ours = listed.rows.iter().filter(|row| ids.contains(&row.id)).count();
        if behind.is_empty() {
            let count = listed.count.unwrap_or(u64::MAX);
            if count != u64::try_from(listed.rows.len()).unwrap_or(u64::MAX) {
                let said = format!(
                    "the list's total says {count} and its pages held {} rows",
                    listed.rows.len()
                );
                return Err(failure_of(run, said));
            }
            eprintln!("note: seed {seed}: the list caught up in round {round}, {ours} of its rows ours");
            return Ok(());
        }
        last = format!("{behind:?} behind after round {round}");
        // A later feed repairs a lost one: each wait the list lags on moves again, if it has a move left.
        for (id, again) in behind.iter().filter(|(_, again)| !again.is_empty()) {
            moved(run, &waits, (id, again), &format!("{id}-{again}-{round}"))?;
        }
    }
    Err(failure_of(
        run,
        format!("in {ROUNDS} rounds the list never caught up with the single reads: {last}"),
    ))
}
