//! Large field values (`> INDEX_INLINE_VALUE_BYTES`) stay out-of-line in their owning record actors while index reads,
//! `$select`, filters, and Cedar withholding hold their promises (S-READ-01, S-READ-02, S-READ-04):
//!
//! - On `heavy::jots()`: writes four settled waits, each carrying a 32 KiB `note` (128 KiB total payload) with a
//!   unique prefix and a unique search needle at byte 20,000 (past the 256 B stored prefix).
//! - Verifies both the per-record (`index-Wait`) and app-wide (`index`) stored log rows stay well below even a single
//!   32 KiB note (TOAST stripped).
//! - Restarts every node so no record actor is held, runs `$select=status,pokes`, and verifies all four rows return
//!   `status` and `pokes` with zero record-actor take-ups (0 actor reads).
//! - Runs an unselected full list and verifies hydrated 32 KiB `note` values match single reads byte-for-byte
//!   (`S-READ-02`), and verifies `startswith`, `contains` (past byte 256), and exact `eq` filters on TOASTed `note`.
//! - Deploys `apps::shelves_worth()` (`OnlyFields(["worth"])`, withholding `title`), puts two books with 32 KiB
//!   `title` strings carrying a unique secret needle, and verifies full `List` returns only `worth` (never `title`)
//!   and `contains(title, ...)` returns 0 rows (`S-READ-01`).
//!
//! check = "large_index_values_toast_and_hydrate_honestly"
//! covers = ["S-READ-01", "S-READ-02", "S-READ-04"]
//! route = "dst"

use std::collections::BTreeMap;

use temper_ir::values::Name;
use temper_kernel::commit::index::{INDEX_ACTOR, index_actor};
use temper_sim::Failure;

use super::heavy::{ASKS, BETWEEN_ASKS, installed_jots, jots, jotted, stored_rows};
use super::new_fields::{made, served};
use super::starting::{listed, past_its_passes, restarted};
use super::{WAIT_SET, Waits, failure_of, got, moved, objects_in, read_one, value_after};
use crate::Ending;
use crate::client::To;
use crate::suite::apps;
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};

/// How many waits carry large TOASTed `note` payloads.
const WAITS: usize = 4;
/// Byte size of each TOASTed text field (8x `INDEX_INLINE_VALUE_BYTES = 4 KiB`).
const TOAST_BYTES: usize = 32_768;
/// Byte offset where a unique search needle is placed inside `note`, far past the 256 B stored prefix.
const NEEDLE_OFFSET: usize = 20_000;
/// Maximum allowed index log row size after 4 waits x 32 KiB (128 KiB total) are TOAST-stripped.
const MAX_TOASTED_INDEX_BYTES: usize = 24_576;
/// How long to let feeds settle after writes.
const FEED_SETTLE_MS: u64 = 5_000;
/// How many rounds to wait for a newly deployed shelves app's index to list its books.
const BOOK_ROUNDS: usize = 12;

pub fn large_index_values_toast_and_hydrate_honestly(seed: u64) -> Ending {
    let started = jots()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|app| Run::start_set_up_before_the_faults(seed, vec![("jots", app)]));
    let mut run = match started {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = run_toast_scenario(&mut run, seed);
    run.ended(judged.err())
}

fn make_toast_text(prefix: &str, needle: &str) -> String {
    let mut out = String::with_capacity(TOAST_BYTES);
    out.push_str(prefix);
    while out.len() < NEEDLE_OFFSET {
        out.push('a');
    }
    out.push_str(needle);
    while out.len() < TOAST_BYTES {
        out.push('z');
    }
    out.truncate(TOAST_BYTES);
    out
}

fn list_rows(run: &mut Run, waits: &Waits, path: &str) -> Result<Vec<(String, String)>, Failure> {
    let mut last_err = String::from("no answer");
    for at in 0..ASKS {
        if at > 0 {
            run.steps(BETWEEN_ASKS)?;
        }
        let Some(answer) = got(run, waits, path)? else {
            continue;
        };
        let text = String::from_utf8_lossy(&answer.body).into_owned();
        if answer.status == 503 {
            last_err = format!("503: {text}");
            continue;
        }
        if !front::done(&answer) {
            return Err(failure_of(
                run,
                format!("GET {path} answered {}: {text}", answer.status),
            ));
        }
        let Some(listed) = value_after(&text, "rows") else {
            return Err(failure_of(run, format!("GET {path} returned no rows: {text}")));
        };
        let mut out = Vec::new();
        for row in objects_in(&listed) {
            let (Some(id_json), Some(fields)) = (value_after(&row, "id"), value_after(&row, "fields")) else {
                return Err(failure_of(run, format!("GET {path} row missing id/fields: {row}")));
            };
            let id = id_json.trim_matches('"').to_owned();
            out.push((id, fields));
        }
        return Ok(out);
    }
    Err(failure_of(run, format!("GET {path} never succeeded: {last_err}")))
}

fn newest_epochs(run: &Run, actors: &[(String, String)]) -> BTreeMap<String, u64> {
    actors
        .iter()
        .filter_map(|(id, actor)| {
            let newest = run
                .sim
                .world()
                .stored_files(actor)
                .iter()
                .map(|file| file.epoch)
                .max()?;
            Some((id.clone(), newest))
        })
        .collect()
}

fn post_book(
    run: &mut Run,
    waits: &Waits,
    app_id: &str,
    (book_id, title, key): (&str, &str, &str),
) -> Result<(), Failure> {
    let route = apps::move_path(app_id, "Book", book_id, "put");
    let body = format!(r#"{{"title":"{title}","score":7}}"#);
    for at in 0..ASKS {
        if at > 0 {
            run.steps(BETWEEN_ASKS)?;
        }
        let (issuer, subject) = (waits.made.issuer.clone(), person_of(0, &waits.made.tenant));
        let (route, key, body) = (route.clone(), key.to_owned(), body.clone());
        let request = Box::new(move |now_ms: u64| {
            let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
            front::post(&route, &key, Some(&credential), &body)
        });
        if let Some(answer) = run.at_a_front(To::Any, None, request)? {
            if front::done(&answer) {
                return Ok(());
            }
            if !front::unavailable(&answer) {
                return Err(failure_of(
                    run,
                    format!(
                        "put book {book_id} answered {}: {}",
                        answer.status,
                        String::from_utf8_lossy(&answer.body)
                    ),
                ));
            }
        }
    }
    Err(failure_of(
        run,
        format!("put book {book_id} never succeeded in {ASKS} asks"),
    ))
}

fn run_toast_scenario(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let waits = installed_jots(run)?;
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;

    let mut payloads: Vec<(String, String, String, String)> = Vec::with_capacity(WAITS);
    for at in 0..WAITS {
        let id = format!("tw-{seed}-{at}");
        let prefix = format!("pref-{seed}-{at}-");
        let needle = format!("NEEDLE_{seed}_{at}");
        let note = make_toast_text(&prefix, &needle);
        moved(run, &waits, (&id, "open"), &format!("{id}-open"))?;
        moved(run, &waits, (&id, "settle"), &format!("{id}-settle"))?;
        jotted(run, &waits, &id, (&note, &format!("{id}-jot")))?;
        payloads.push((id, prefix, needle, note));
    }
    let nodes: Vec<u64> = run.sim.world().nodes().iter().map(temper_sim::NodeView::id).collect();
    run.sim.pass(FEED_SETTLE_MS, &nodes, &mut run.judge)?;
    listed(run, &waits, 1, 0)?;
    past_its_passes(run, 0)?;

    // (a) Verify index log bytes stay bounded (TOAST stripped all 128 KiB of large text values).
    let wait_name = Name::parse(WAIT_SET).map_err(|why| failure_of(run, format!("{why:?}")))?;
    let per_record_index = waits.place.actor(&index_actor(&wait_name));
    let app_index = waits.place.actor(INDEX_ACTOR);
    for (label, actor) in [("per-record index", &per_record_index), ("app index", &app_index)] {
        let log = stored_rows(run, actor)?;
        if log.is_empty() {
            continue;
        }
        let max_row: usize = log.iter().map(|(_, bytes)| *bytes).max().unwrap_or(0);
        if max_row > MAX_TOASTED_INDEX_BYTES {
            return Err(failure_of(
                run,
                format!(
                    "{label} {actor} stored a row of {max_row} bytes (>{MAX_TOASTED_INDEX_BYTES} B) despite TOAST \
                     stripping"
                ),
            ));
        }
    }

    // (b) Restart every node so record actors are cold, then verify `$select=status,pokes` does 0 actor reads.
    let actors: Vec<(String, String)> = payloads
        .iter()
        .map(|(id, ..)| (id.clone(), waits.place.record(WAIT_SET, id)))
        .collect();
    restarted(run)?;
    let epochs_before = newest_epochs(run, &actors);
    let select_path = format!("/apps/{}/tdata/{WAIT_SET}?$select=status,pokes&$orderby=id", waits.app);
    let selected = list_rows(run, &waits, &select_path)?;
    for (id, ..) in &payloads {
        let Some((_, fields)) = selected.iter().find(|(row_id, _)| row_id == id) else {
            return Err(failure_of(run, format!("$select list missed wait {id}")));
        };
        if fields.contains("\"note\"") {
            return Err(failure_of(
                run,
                format!("$select=status,pokes unexpectedly included TOASTed field note for {id}: {fields}"),
            ));
        }
    }
    let epochs_after_select = newest_epochs(run, &actors);
    if epochs_after_select != epochs_before {
        return Err(failure_of(
            run,
            format!(
                "$select excluding TOASTed fields woke record actors (before={epochs_before:?}, \
                 after={epochs_after_select:?})"
            ),
        ));
    }

    // (c) Full list (no `$select`) hydrates exact 32 KiB `note` matching single reads (S-READ-02).
    let full_path = format!("/apps/{}/tdata/{WAIT_SET}?$orderby=id", waits.app);
    let full_rows = list_rows(run, &waits, &full_path)?;
    for (id, _, _, expected_note) in &payloads {
        let Some((_, fields)) = full_rows.iter().find(|(row_id, _)| row_id == id) else {
            return Err(failure_of(run, format!("full list missed wait {id}")));
        };
        let Some(single) = read_one(run, &waits, id)? else {
            return Err(failure_of(run, format!("single read of {id} failed")));
        };
        if fields != &single.fields {
            return Err(failure_of(
                run,
                format!("hydrated full list for {id} did not match single read"),
            ));
        }
        if !fields.contains(expected_note.as_str()) {
            return Err(failure_of(
                run,
                format!("hydrated full list for {id} did not contain its full 32 KiB note"),
            ));
        }
    }

    // Verify `startswith`, `contains` (past 256 B prefix), and exact `eq` filters on TOASTed `note`.
    let (target_id, target_prefix, target_needle, target_note) = &payloads[1];
    let sw_path = format!(
        "/apps/{}/tdata/{WAIT_SET}?$filter=startswith(note,'{target_prefix}')&$select=status",
        waits.app
    );
    let sw_rows = list_rows(run, &waits, &sw_path)?;
    if sw_rows.len() != 1 || sw_rows[0].0 != *target_id {
        return Err(failure_of(
            run,
            format!(
                "startswith filter on TOASTed note returned {:?}, expected [{target_id}]",
                sw_rows
            ),
        ));
    }

    let contains_path = format!(
        "/apps/{}/tdata/{WAIT_SET}?$filter=contains(note,'{target_needle}')&$select=status",
        waits.app
    );
    let contains_rows = list_rows(run, &waits, &contains_path)?;
    if contains_rows.len() != 1 || contains_rows[0].0 != *target_id {
        return Err(failure_of(
            run,
            format!(
                "contains filter past 256 B prefix returned {:?}, expected [{target_id}]",
                contains_rows
            ),
        ));
    }

    let eq_path = format!(
        "/apps/{}/tdata/{WAIT_SET}?$filter=note%20eq%20'{target_note}'&$select=status",
        waits.app
    );
    let eq_rows = list_rows(run, &waits, &eq_path)?;
    if eq_rows.len() != 1 || eq_rows[0].0 != *target_id {
        return Err(failure_of(
            run,
            format!(
                "exact eq filter on 32 KiB TOASTed note returned {:?}, expected [{target_id}]",
                eq_rows
            ),
        ));
    }

    // (d) Cedar field withholding (`shelves_worth`: `OnlyFields(["worth"])`, withholding `title`) never leaks a
    // TOASTed 32 KiB `title` via full `List` or `contains(title, ...)` (S-READ-01).
    let first = apps::shelves().map_err(|why| failure_of(run, why))?;
    let worth = apps::shelves_worth().map_err(|why| failure_of(run, why))?;
    let shelves = made(run, &[&first, &worth])?;
    served(run, &shelves, ("shelves", &first))?;
    served(run, &shelves, ("shelves-worth", &worth))?;
    let secret_needle = format!("SECRET_TITLE_{seed}");
    let secret_title = make_toast_text(&format!("sec-{seed}-"), &secret_needle);
    post_book(run, &waits, &shelves.id, ("b0", &secret_title, "b0-put"))?;
    post_book(run, &waits, &shelves.id, ("b1", &secret_title, "b1-put"))?;
    let books_path = format!("/apps/{}/tdata/Book?$orderby=id", shelves.id);
    let mut books = Vec::new();
    for _ in 0..BOOK_ROUNDS {
        run.sim.pass(FEED_SETTLE_MS, &nodes, &mut run.judge)?;
        books = list_rows(run, &waits, &books_path)?;
        if books.len() == 2 {
            break;
        }
    }
    if books.len() != 2 {
        return Err(failure_of(
            run,
            format!(
                "shelves_worth list returned {} books, expected 2: {:?}",
                books.len(),
                books
            ),
        ));
    }
    for (book_id, fields) in &books {
        if fields.contains("\"title\"") || fields.contains(&secret_needle) {
            return Err(failure_of(
                run,
                format!("S-READ-01 breach: shelves_worth list leaked withheld TOASTed title for {book_id}"),
            ));
        }
    }
    let leak_path = format!(
        "/apps/{}/tdata/Book?$filter=contains(title,'{secret_needle}')",
        shelves.id
    );
    let leaked = list_rows(run, &waits, &leak_path)?;
    if !leaked.is_empty() {
        return Err(failure_of(
            run,
            format!(
                "S-READ-01 breach: contains(title, ...) on withheld TOASTed field matched {:?}",
                leaked
            ),
        ));
    }

    Ok(())
}
