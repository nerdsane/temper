//! Lists, through the front, against single reads (S-READ-02, S-READ-04): a run that installs the waits through the front
//! with the seed's faults held, as a schedule whose subject is not installing does (`Run::start_set_up_before_the_faults`,
//! decision 207), then turns the faults on, opens a few waits of its own, settles some and pokes others, and reads one
//! filtered, ordered list of them page by page, beside a single read of each wait it made. Before each list it settles
//! and reopens each wait it keeps waiting, so the reopen starts its 30 s timer again and the list has waiting rows to
//! hold, and lets `FEED_SETTLE_MS` pass for their feeds: a list is judged caught up only with at least `HELD_WAITING` of them waiting, over at least two pages. It reads
//! the list round after round, first with the run's faults on in between, judging what every list must hold, then once
//! they have ended (`Sim::quiet`, the run's liveness tail), where the list must also catch up.
//!
//! What it holds each list to, as an observer at the front sees it:
//! - the list is answered (200), as a list of rows, each naming its actor and the position of that actor's log it
//!   reflects;
//! - no page holds more rows than it was asked for (`$top`);
//! - the pages come in the order asked (`$orderby=id`), each id after the one before, across pages too;
//! - every row meets the filter (`status eq 'Waiting'`) on its own fields;
//! - a wait whose opening move was lost under the faults, which a single read finds no record of, is never listed (it is
//!   opened again for the rounds to come);
//! - no row is ahead of its record: a single read of it, made after the list, reflects that position or a later one,
//!   and at the same position it holds the same fields;
//! - a wait a single read found lapsed or closed, which nothing moves on, is judged on that read in later rounds, and
//!   read again once the list has caught up;
//! - the total (`$count=true`) is the number of rows the pages held, once the list has caught up;
//! - once the faults have ended, the list catches up: every wait a single read finds waiting is listed at the position
//!   that read reflects, at least `HELD_WAITING` of them, over two pages or more, within a bounded number of rounds,
//!   each round moving the waits it has not caught up with again (S-READ-04).
//!
//! Why the catch-up is asked only after the faults: what SPEC promises will come in the end can be seen to come in
//! bounded time only once faults stop (`Sim::quiet`). Under the storm's faults a node may restart every few seconds
//! (seed 4: nodes 1 and 2 on their 41st and 47th lives 5 minutes in; seed 5: one node's 16 lives in 82 s; DST-FINDINGS
//! 240), and then no page, read or move is answered within a caller's 60 s.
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

mod adopted;
mod after_reads;
mod checkpointed_reads;
mod checkpoints;
mod converges;
mod evolved_module;
mod heavy;
mod idle;
mod in_parts;
mod min_position;
mod new_fields;
mod passes;
mod record_logs;
mod restarts;
mod searches;
mod small_caps;
mod sources;
mod started_with;
mod starting;
mod text_only;
mod toast;
mod totals;
mod trims;
mod waits;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_list_shows_a_new_fields_start_on_an_untouched_record",
        run: new_fields::a_list_shows_a_new_fields_start_on_an_untouched_record,
    },
    Entry {
        name: "a_total_counts_what_single_reads_return",
        run: totals::a_total_counts_what_single_reads_return,
    },
    Entry {
        name: "an_evolved_apps_module_answers_on_a_running_node",
        run: evolved_module::an_evolved_apps_module_answers_on_a_running_node,
    },
    Entry {
        name: "a_new_record_goes_under_the_deploy_its_node_has_not_read",
        run: evolved_module::a_new_record_goes_under_the_deploy_its_node_has_not_read,
    },
    Entry {
        name: "an_index_of_an_app_started_with_is_heard_with_no_pointer",
        run: started_with::an_index_of_an_app_started_with_is_heard_with_no_pointer,
    },
    Entry {
        name: "a_pointer_adopted_after_a_take_up_wakes_the_index_s_pass",
        run: adopted::a_pointer_adopted_after_a_take_up_wakes_the_index_s_pass,
    },
    Entry {
        name: "lists_match_single_reads",
        run: lists_match_single_reads,
    },
    Entry {
        name: "a_wait_answers_the_move_it_waits_for",
        run: waits::a_wait_answers_the_move_it_waits_for,
    },
    Entry {
        name: "a_list_catches_up_with_no_move_left",
        run: converges::a_list_catches_up_with_no_move_left,
    },
    Entry {
        name: "a_list_catches_up_with_an_actor_past_an_ask",
        run: in_parts::a_list_catches_up_with_an_actor_past_an_ask,
    },
    Entry {
        name: "a_record_no_feed_can_carry_is_said",
        run: in_parts::a_record_no_feed_can_carry_is_said,
    },
    Entry {
        name: "a_refused_part_holds_the_actors_place",
        run: in_parts::a_refused_part_holds_the_actors_place,
    },
    Entry {
        name: "every_cap_holds_under_small_caps",
        run: small_caps::every_cap_holds_under_small_caps,
    },
    Entry {
        name: "a_list_after_reads_lists_what_is_stored",
        run: after_reads::a_list_after_reads_lists_what_is_stored,
    },
    Entry {
        name: "an_index_checkpoints_its_places_too",
        run: checkpoints::an_index_checkpoints_its_places_too,
    },
    Entry {
        name: "a_pass_after_a_restart_asks_only_what_moved",
        run: restarts::a_pass_after_a_restart_asks_only_what_moved,
    },
    Entry {
        name: "a_pass_leaves_an_idle_actor_it_caught_up",
        run: idle::a_pass_leaves_an_idle_actor_it_caught_up,
    },
    Entry {
        name: "an_index_keeps_no_log_before_its_checkpoint",
        run: trims::an_index_keeps_no_log_before_its_checkpoint,
    },
    Entry {
        name: "a_node_says_its_index_passes",
        run: passes::a_node_says_its_index_passes,
    },
    Entry {
        name: "a_pinned_ref_names_one_commit",
        run: sources::a_pinned_ref_names_one_commit,
    },
    Entry {
        name: "a_word_is_found_in_any_text_field",
        run: searches::a_word_is_found_in_any_text_field,
    },
    Entry {
        name: "a_search_of_every_field_reads_only_text_fields",
        run: text_only::a_search_of_every_field_reads_only_text_fields,
    },
    Entry {
        name: "an_index_checkpoints_by_bytes_too",
        run: heavy::an_index_checkpoints_by_bytes_too,
    },
    Entry {
        name: "an_actor_s_log_stays_within_its_checkpoints",
        run: record_logs::an_actor_s_log_stays_within_its_checkpoints,
    },
    Entry {
        name: "a_read_past_its_checkpoint_is_judged",
        run: checkpointed_reads::a_read_past_its_checkpoint_is_judged,
    },
    Entry {
        name: "a_list_waits_for_its_min_positions",
        run: min_position::a_list_waits_for_its_min_positions,
    },
    Entry {
        name: "large_index_values_toast_and_hydrate_honestly",
        run: toast::large_index_values_toast_and_hydrate_honestly,
    },
];

/// The record type the waits app keeps, and the field the list filters on.
pub(crate) const WAIT_SET: &str = "Wait";
/// How many waits the scenario opens of its own.
const WAITS: usize = 7;
/// How many rows a page holds at most, so that the list takes several pages.
const PAGE: usize = 2;
/// How many of its waits a caught-up list must hold waiting, as their single reads find them: more than a page holds, so
/// a list judged caught up is never empty and never one page.
const HELD_WAITING: usize = 3;
/// How many pages a caught-up list must take at least.
const LEAST_PAGES: usize = 2;
/// How many rounds the list is read with the run's faults on, judged on what every list holds.
const ROUNDS_UNDER_FAULTS: usize = 12;
/// How many rounds the list has, once the faults have ended, to catch up with the single reads, each round moving the
/// waits it lags on again.
const ROUNDS: usize = 12;
/// How many steps of the run go by between rounds, faults on, so feeds, takeovers and timers happen in between.
const BETWEEN_ROUNDS: usize = 40;
/// How long on the run's clock, after the waits it keeps waiting are settled and reopened, the scenario lets pass before
/// it lists them, so their feeds can reach the index: well under the waits' 30 s timer (apps/waits.qnt).
const FEED_SETTLE_MS: u64 = 5_000;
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

/// What a single read of one wait said: its record, that it has none (a move that would have opened it was lost under the
/// faults), or nothing now.
pub(crate) enum Read {
    Record(Seen),
    NoRecord,
    NotNow,
}

/// A single read of one wait, made after the list.
pub(crate) fn read_of(run: &mut Run, waits: &Waits, id: &str) -> Result<Read, Failure> {
    let path = format!("/apps/{}/tdata/{WAIT_SET}('{id}')", waits.app);
    let Some(answer) = got(run, waits, &path)? else {
        return Ok(Read::NotNow);
    };
    let text = String::from_utf8_lossy(&answer.body).into_owned();
    if answer.status == 404 && text.contains("\"no_such_record\"") {
        return Ok(Read::NoRecord);
    }
    if !front::done(&answer) {
        return Ok(Read::NotNow);
    }
    let (Some(position), Some(fields)) = (front::number(&answer, "position"), value_after(&text, "fields")) else {
        return Ok(Read::NotNow);
    };
    Ok(Read::Record(Seen {
        id: id.to_owned(),
        position,
        fields,
    }))
}

/// One whole list, page after page, as the front answered it: every row, and the last page's total.
struct Listed {
    rows: Vec<Seen>,
    count: Option<u64>,
    pages: usize,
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
    for pages in 1..=MOST_PAGES {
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
        let page = objects_in(&listed);
        if page.len() > PAGE {
            return Ok(Err(format!(
                "the list page {path} holds {} rows, more than the {PAGE} it asked for",
                page.len()
            )));
        }
        for row in page {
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
            None => return Ok(Ok(Some(Listed { rows, count, pages }))),
        }
    }
    Ok(Err(format!("the list took more than {MOST_PAGES} pages")))
}

/// What a wait's fields say its status is.
fn status_of(fields: &str) -> String {
    value_after(fields, "status").map_or_else(String::new, |status| status.trim_matches('"').to_owned())
}

/// Before a round's list, each wait the scenario keeps waiting is settled and reopened, so its timer starts again and it
/// is waiting through the list: each that is not settled by design (every third of those it opened first) and that its
/// last read found waiting or settled, or that no read has found yet; and new ones are opened while too few are left. A move refused under the faults leaves it as it was, for the round's
/// reads to judge.
fn kept_waiting(
    run: &mut Run,
    waits: &Waits,
    (ids, status): (&mut Vec<String>, &[(String, String)]),
    (seed, round): (u64, usize),
) -> Result<(), Failure> {
    let mut alive = 0_usize;
    for (at, id) in ids.iter().enumerate() {
        if at < WAITS && at.checked_rem(3) == Some(2) {
            continue;
        }
        let last = status
            .iter()
            .find(|(read, _)| read == id)
            .map(|(_, status)| status.as_str());
        if matches!(last, Some("Lapsed" | "Closed" | "None")) {
            continue;
        }
        alive = alive.saturating_add(1);
        if last != Some("Settled") {
            moved(run, waits, (id, "settle"), &format!("{id}-hold-settle-{round}"))?;
        }
        moved(run, waits, (id, "reopen"), &format!("{id}-hold-reopen-{round}"))?;
    }
    // A wait that lapsed has no move left, so while fewer than one more than `HELD_WAITING` are left to keep, it opens
    // new ones beside them, which the list must hold as it holds the rest.
    while alive <= HELD_WAITING {
        let id = format!("lw-{seed}-{}", ids.len());
        moved(run, waits, (&id, "open"), &format!("{id}-open"))?;
        ids.push(id);
        alive = alive.saturating_add(1);
    }
    Ok(())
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
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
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
    let mut ids = opened(run, &waits, seed)?;
    let mut last = String::new();
    // What each wait's last single read found it, so the waits kept waiting are the ones a read last found waiting or
    // settled: a lapsed one has no move left.
    let mut status: Vec<(String, String)> = Vec::new();
    // Each wait a single read found lapsed or closed, which no move or timer takes on, with that read's status, position
    // and fields: later lists are judged on that read, and it is read again only once the list has caught up, so a round's
    // reads grow with the waits that can still move, not with every wait the run opened, and a round stays within a
    // wait's timer.
    let mut finals: Vec<(String, String, u64, String)> = Vec::new();
    for round in 0..ROUNDS_UNDER_FAULTS.saturating_add(ROUNDS) {
        let under_faults = round < ROUNDS_UNDER_FAULTS;
        if round == ROUNDS_UNDER_FAULTS {
            run.sim.quiet(&mut run.judge)?;
            run.drain()?;
        }
        run.steps(BETWEEN_ROUNDS)?;
        kept_waiting(run, &waits, (&mut ids, &status), (seed, round))?;
        let nodes: Vec<u64> = run.sim.world().nodes().iter().map(temper_sim::NodeView::id).collect();
        run.sim.pass(FEED_SETTLE_MS, &nodes, &mut run.judge)?;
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
        let mut opens: Vec<String> = Vec::new();
        let mut waiting_listed = 0_usize;
        status.clear();
        for id in &ids {
            let row = listed.rows.iter().find(|row| row.id == *id);
            // A wait read lapsed or closed is judged on that read: a read now would find it the same.
            if let Some((_, was, at, fields)) = finals.iter().find(|(done, ..)| done == id) {
                status.push((id.clone(), was.clone()));
                match row {
                    Some(row) if row.position > *at => {
                        let said = format!(
                            "the list holds {id} at {}, past where a single read found its log: {at}",
                            row.position
                        );
                        return Err(failure_of(run, said));
                    }
                    Some(row) if row.position == *at && row.fields != *fields => {
                        let said = format!(
                            "at {at} the list holds {id} as {} and a single read as {fields}",
                            row.fields
                        );
                        return Err(failure_of(run, said));
                    }
                    Some(row) if row.position < *at => behind.push((id.clone(), "")),
                    _ => {}
                }
                continue;
            }
            let read = match read_of(run, &waits, id)? {
                Read::Record(read) => read,
                // Its opening move was lost under the faults: no row may list it, and it is opened again for the rounds
                // to come.
                Read::NoRecord => {
                    if let Some(row) = row {
                        let said = format!(
                            "the list holds {id} at {}, and a later single read finds no such record",
                            row.position
                        );
                        return Err(failure_of(run, said));
                    }
                    status.push((id.clone(), "None".to_owned()));
                    opens.push(id.clone());
                    continue;
                }
                Read::NotNow => {
                    behind.push((id.clone(), "poke"));
                    continue;
                }
            };
            status.push((id.clone(), status_of(&read.fields)));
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
            if caught_up && waiting {
                waiting_listed = waiting_listed.saturating_add(1);
            }
            let now = status_of(&read.fields);
            if matches!(now.as_str(), "Lapsed" | "Closed") {
                finals.push((id.clone(), now, read.position, read.fields.clone()));
            }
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
        for id in &opens {
            moved(run, &waits, (id, "open"), &format!("{id}-open-{round}"))?;
        }
        let ours = listed.rows.iter().filter(|row| ids.contains(&row.id)).count();
        if behind.is_empty() && (waiting_listed < HELD_WAITING || listed.pages < LEAST_PAGES) {
            last = format!(
                "after round {round} the list held {waiting_listed} of its waits waiting over {} pages, fewer than \
                 {HELD_WAITING} over {LEAST_PAGES}",
                listed.pages
            );
            continue;
        }
        if behind.is_empty() {
            let count = listed.count.unwrap_or(u64::MAX);
            if count != u64::try_from(listed.rows.len()).unwrap_or(u64::MAX) {
                let said = format!(
                    "the list's total says {count} and its pages held {} rows",
                    listed.rows.len()
                );
                return Err(failure_of(run, said));
            }
            if !under_faults {
                for (id, _, at, fields) in &finals {
                    if let Read::Record(read) = read_of(run, &waits, id)?
                        && (read.position != *at || read.fields != *fields)
                    {
                        let said = format!("{id} moved on from {at} with no move left: {}", read.fields);
                        return Err(failure_of(run, said));
                    }
                }
                eprintln!("note: seed {seed}: the list caught up in round {round}, {ours} of its rows ours");
                return Ok(());
            }
        }
        last = format!("{behind:?} behind after round {round}");
        // A later feed repairs a lost one: each wait the list lags on moves again, if it has a move left.
        for (id, again) in behind.iter().filter(|(_, again)| !again.is_empty()) {
            moved(run, &waits, (id, again), &format!("{id}-{again}-{round}"))?;
        }
    }
    Err(failure_of(
        run,
        format!("in {ROUNDS} rounds after the faults ended the list never caught up with the single reads: {last}"),
    ))
}
