//! A list and its `$count` honor `x-temper-min-position` per actor (S-LOG-03, S-READ-03, S-WORK-04):
//! a caller naming `<actor>@<position>` pairs (bare actor ids, full write-receipt actor names, or
//! `index@<position>` for the index actor's own log) is answered only once the app's index reflects
//! every named actor at or past its requested position, holding without polling until then and
//! answering `503 position_not_reached` naming the unmet actor if the wait runs out.
//!
//! A bare integer without an actor name or a full runtime actor name belonging to another app is
//! refused `400 malformed_min_position` (S-READ-03, S-TENANT-01): a list spans several actors, so a
//! bare position across actors is S-LOG-03's planted defect.
//!
//! Under the seed's faults (`Run::start_set_up_before_the_faults`, decision 207):
//! - a bare integer (`0`) and a cross-app actor name are refused `400 malformed_min_position`;
//! - a list waiting on a settled wait's next position while nothing moves it for `HELD_MS` never
//!   answers `200` and is told `position_not_reached` at most once per `TOLD_AT_MOST_EVERY_MS`.
//!
//! Once faults stop (`Sim::quiet`, liveness tail):
//! - five waits are opened and settled, and an immediate filtered `$count=true` carrying all five
//!   receipts answers `200` on its first try with every wait counted and listed at or past its
//!   receipt position;
//! - advancing one wait past another and then closing the second (at a lower actor position than
//!   the first and lower than `index_position`), an immediate filtered `$count=true` naming the
//!   second's bare actor and position answers `200` with `count == 1` and that wait at or past its
//!   receipt (S-LOG-03 per-actor check);
//! - an unreachable future position times out cleanly to `503 position_not_reached` naming the full
//!   actor;
//! - `index@<index_position + 1>` holds until a concurrent move feeds the index, then answers `200`
//!   with `index_position >= requested`.
//!
//! check = "a_list_waits_for_its_min_positions"
//! covers = ["S-LOG-03"]
//! route = "dst"

use temper_sim::Failure;

use super::{WAIT_SET, Waits, failure_of, objects_in, value_after, waits_of};
use crate::Ending;
use crate::client::To;
use crate::suite::apps;
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};

/// The header naming minimum positions a list waits for its app's index to reach (S-LOG-03).
const MIN_POSITION_HEADER: &str = "x-temper-min-position";
/// How long the run's clock goes on, with nothing moving the wait, while a list waits under faults.
const HELD_MS: u64 = 20_000;
/// How often at most, while nothing moves, a held list may be told its position is not reached.
const TOLD_AT_MOST_EVERY_MS: u64 = 10_000;
/// How many turns of the fronts a concurrent move and held `index@` list may take.
const ANSWER_TURNS: usize = 8_000;
/// How many waits are opened and settled in the multi-actor immediate-count batch.
const BATCH_WAITS: usize = 5;
/// How many positions ahead of a settled wait the unreachable timeout check asks for.
const UNREACHABLE_AHEAD: u64 = 10;

pub fn a_list_waits_for_its_min_positions(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = waited(&mut run, seed);
    run.ended(judged.err())
}

fn waited(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(waits) = waits_of(run) else {
        return Err(failure_of(
            run,
            "nothing tested: the setup installed no waits through the front to list".to_owned(),
        ));
    };

    // Under the seed's faults: malformed headers are refused closed, never answered 200.
    let mut bare_checked = check_malformed(run, &waits, "0", "a bare integer")?;
    let other_app = other_app_actor(&waits);
    let mut cross_checked = check_malformed(run, &waits, &format!("{other_app}@0"), "another app's actor")?;

    // Under the seed's faults: a settled wait held past its position while nothing moves must never
    // answer 200 and must not poll.
    let under_id = format!("mp-{seed}-0");
    if let Some((actor, pos)) = open_and_settle_best_effort(run, &waits, &under_id)? {
        let header = format!("{actor}@{}", pos.saturating_add(1));
        held_while_nothing_moves(run, &waits, &under_id, &header)?;
    } else {
        eprintln!("note: seed {seed}: {under_id} was not settled under the faults, so no held list ran there");
    }

    // Liveness tail: once faults stop, every requirement must succeed in bounded time.
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    // Each node's first life began its outside work as it booted, before the storm said where a found app's modules are
    // read (`Sim::reading_modules_in`), so a node that never crashed under the faults finds no app installed after boot
    // and never feeds its index (same pattern as `one_trace::chained` and `originates::paused_until_served`). Reboot
    // each node once quiet so every node's life has its stores configured from boot, as `temper-serve` does.
    let nodes: Vec<u64> = run.sim.world().nodes().iter().map(temper_sim::NodeView::id).collect();
    for node in nodes {
        run.apply(temper_sim::Step::Crash(node))?;
        run.apply(temper_sim::Step::Boot(node))?;
    }
    run.drain()?;

    if !bare_checked {
        bare_checked = check_malformed(run, &waits, "0", "a bare integer")?;
    }
    if !cross_checked {
        cross_checked = check_malformed(run, &waits, &format!("{other_app}@0"), "another app's actor")?;
    }
    if !bare_checked || !cross_checked {
        return Err(failure_of(
            run,
            "malformed x-temper-min-position checks were never answered once faults ended".to_owned(),
        ));
    }

    // 1. Multi-actor write + immediate filtered $count=true (Family Calendar shape):
    // open and settle BATCH_WAITS fresh waits, then immediately list with all five receipts.
    let mut batch: Vec<(String, String, u64)> = Vec::new();
    for idx in 0..BATCH_WAITS {
        let id = format!("mp-{seed}-b{idx}");
        let _ = must_move(run, &waits, &id, "open", &format!("{id}-open"))?;
        let (actor, pos) = must_move(run, &waits, &id, "settle", &format!("{id}-settle"))?;
        batch.push((id, actor, pos));
    }
    let node = up_node(run)?;
    let batch_header = batch
        .iter()
        .map(|(_, actor, pos)| format!("{actor}@{pos}"))
        .collect::<Vec<_>>()
        .join(",");
    let expected_settled = u64::try_from(BATCH_WAITS).unwrap_or(u64::MAX);
    let count_path = format!(
        "/apps/{}/tdata/{WAIT_SET}?$filter=status%20eq%20'Settled'&$count=true&$top=1",
        waits.app
    );
    let counted = list_once(run, &waits, node, &count_path, Some(&batch_header))?;
    let count_text = String::from_utf8_lossy(&counted.body).into_owned();
    let count_seen = front::number(&counted, "count");
    if !front::done(&counted) || count_seen.is_none_or(|n| n < expected_settled) {
        return Err(failure_of(
            run,
            format!(
                "immediate filtered $count=true with 5 receipts in {MIN_POSITION_HEADER} answered {} with count \
                 {count_seen:?}, expected >= {expected_settled}: {count_text}",
                counted.status
            ),
        ));
    }

    // Verify all 5 batch records are present in the list at or past their receipt positions.
    let rows_path = format!(
        "/apps/{}/tdata/{WAIT_SET}?$filter=status%20eq%20'Settled'&$top=50",
        waits.app
    );
    let listed = list_once(run, &waits, node, &rows_path, Some(&batch_header))?;
    let listed_text = String::from_utf8_lossy(&listed.body).into_owned();
    if !front::done(&listed) {
        return Err(failure_of(
            run,
            format!(
                "filtered list with 5 receipts answered {}: {listed_text}",
                listed.status
            ),
        ));
    }
    let rows = rows_from(&listed_text);
    for (id, _, pos) in &batch {
        let found = rows.iter().find(|(row_id, _)| row_id == id);
        if !matches!(found, Some((_, row_pos)) if *row_pos >= *pos) {
            return Err(failure_of(
                run,
                format!("batch wait {id} (receipt pos {pos}) missing or behind in list ({found:?}): {listed_text}"),
            ));
        }
    }

    // 2. Per-actor check (S-LOG-03 planted defect): advance b0 past b1 so b0 and index_position are
    // both higher than b1's close position, then immediately list Closed naming b1's bare actor.
    let (id_b0, actor_b0, _) = &batch[0];
    let _ = must_move(run, &waits, id_b0, "reopen", &format!("{id_b0}-reopen"))?;
    let (_, pos_b0) = must_move(run, &waits, id_b0, "settle", &format!("{id_b0}-settle-2"))?;
    let sync_b0 = list_once(run, &waits, node, &count_path, Some(&format!("{actor_b0}@{pos_b0}")))?;
    if !front::done(&sync_b0) {
        return Err(failure_of(
            run,
            format!(
                "sync list on {actor_b0}@{pos_b0} answered {}: {}",
                sync_b0.status,
                String::from_utf8_lossy(&sync_b0.body)
            ),
        ));
    }
    let (id_b1, actor_b1, _) = &batch[1];
    let (closed_actor_b1, pos_b1) = must_move(run, &waits, id_b1, "close", &format!("{id_b1}-close"))?;
    if closed_actor_b1 != *actor_b1 || pos_b1 >= pos_b0 {
        return Err(failure_of(
            run,
            format!("nothing tested: expected b1 position {pos_b1} < b0 position {pos_b0}"),
        ));
    }
    let bare_b1 = format!("{WAIT_SET}-{id_b1}");
    let closed_path = format!(
        "/apps/{}/tdata/{WAIT_SET}?$filter=status%20eq%20'Closed'&$count=true&$top=10",
        waits.app
    );
    let closed_list = list_once(run, &waits, node, &closed_path, Some(&format!("{bare_b1}@{pos_b1}")))?;
    let closed_text = String::from_utf8_lossy(&closed_list.body).into_owned();
    let closed_count = front::number(&closed_list, "count");
    let closed_rows = rows_from(&closed_text);
    let b1_row = closed_rows.iter().find(|(row_id, _)| row_id == id_b1);
    if !front::done(&closed_list) || closed_count != Some(1) || !matches!(b1_row, Some((_, p)) if *p >= pos_b1) {
        return Err(failure_of(
            run,
            format!(
                "per-actor list with bare {bare_b1}@{pos_b1} answered {} (count {closed_count:?}, row {b1_row:?}): \
                 {closed_text}",
                closed_list.status
            ),
        ));
    }

    // 3. Unreachable future position -> typed retryable 503 position_not_reached naming full actor.
    let unreachable_header = format!("{actor_b1}@{}", pos_b1.saturating_add(UNREACHABLE_AHEAD));
    let timed_out = list_once(run, &waits, node, &count_path, Some(&unreachable_header))?;
    let timed_out_text = String::from_utf8_lossy(&timed_out.body).into_owned();
    let code = front::said(&timed_out, "code");
    let names = front::said(&timed_out, "names");
    if timed_out.status != 503
        || code.as_deref() != Some("position_not_reached")
        || names.as_deref() != Some(actor_b1.as_str())
    {
        return Err(failure_of(
            run,
            format!(
                "unreachable list wait ({unreachable_header}) answered {} code={code:?} names={names:?}, expected 503 \
                 position_not_reached naming {actor_b1}: {timed_out_text}",
                timed_out.status
            ),
        ));
    }

    // 4. `index@<index_position + 1>` holds until a concurrent move feeds the index, then answers 200.
    let plain = list_once(run, &waits, node, &closed_path, None)?;
    let Some(index_at) = front::done(&plain)
        .then(|| front::number(&plain, "index_position"))
        .flatten()
    else {
        return Err(failure_of(
            run,
            format!(
                "plain list gave no index_position: {} {}",
                plain.status,
                String::from_utf8_lossy(&plain.body)
            ),
        ));
    };
    let next_index = index_at.saturating_add(1);
    let now_ms = run.sim.world().elapsed_ms();
    let mut index_req = signed_get(&waits, &closed_path, now_ms);
    index_req
        .headers
        .push((MIN_POSITION_HEADER.to_owned(), format!("index@{next_index}")));
    let waiter = run.front.once_at(node, None, index_req);

    let (id_b2, _, _) = &batch[2];
    let close_route = apps::move_path(&waits.app, WAIT_SET, id_b2, "close");
    let close_key = format!("{id_b2}-close");
    let body = apps::json_of(&[]).unwrap_or_default();
    let (issuer, subject) = (waits.made.issuer.clone(), person_of(0, &waits.made.tenant));
    let closer_req = Box::new(move |t: u64| {
        let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, t));
        front::post(&close_route, &close_key, Some(&credential), &body)
    });
    let actor_b2 = waits.place.record(WAIT_SET, id_b2);
    let closer = run
        .front
        .begin_tries(To::Any, Some(&actor_b2), closer_req, (now_ms, None));

    let mut waited_answer = None;
    let mut closed_done = false;
    for _ in 0..ANSWER_TURNS {
        if waited_answer.is_some() && closed_done {
            break;
        }
        let driven = a_turn(run)?;
        for one in driven.over {
            if one.caller == waiter {
                waited_answer = Some(one.answer);
            } else if one.caller == closer {
                closed_done = true;
            } else {
                return Err(failure_of(
                    run,
                    format!(
                        "unexpected caller {} over while waiting on index@{next_index}",
                        one.caller
                    ),
                ));
            }
        }
    }
    let Some(Some(answered)) = waited_answer else {
        return Err(failure_of(
            run,
            format!("held list waiting on index@{next_index} was never answered within {ANSWER_TURNS} turns"),
        ));
    };
    let index_after = front::number(&answered, "index_position");
    if !front::done(&answered) || index_after.is_none_or(|at| at < next_index) {
        return Err(failure_of(
            run,
            format!(
                "held list waiting on index@{next_index} answered {} with index_position {index_after:?}: {}",
                answered.status,
                String::from_utf8_lossy(&answered.body)
            ),
        ));
    }

    Ok(())
}

/// One turn of the fronts: under the seed's faults while they are on, and once quiet for the
/// concurrent `index@` wait.
fn a_turn(run: &mut Run) -> Result<front::Driven, Failure> {
    run.front.drive((&mut run.sim, &mut run.judge))
}

/// A valid runtime actor name belonging to a different app of the same tenant, to verify fail-closed
/// cross-app rejection in `x-temper-min-position`.
fn other_app_actor(waits: &Waits) -> String {
    let mut app_hex = waits.app.clone();
    let flipped = match app_hex.pop() {
        Some('0') => '1',
        Some(_) | None => '0',
    };
    app_hex.push(flipped);
    format!("t{}-a{app_hex}-{WAIT_SET}-other", waits.made.tenant)
}

/// Checks that a malformed `x-temper-min-position` value is refused `400 malformed_min_position`.
/// Returns whether a definitive (non-503) answer was received and checked.
fn check_malformed(run: &mut Run, waits: &Waits, header_value: &str, label: &str) -> Result<bool, Failure> {
    let path = format!("/apps/{}/tdata/{WAIT_SET}?$count=true&$top=1", waits.app);
    let (issuer, subject) = (waits.made.issuer.clone(), person_of(0, &waits.made.tenant));
    let header_value = header_value.to_owned();
    let request = Box::new(move |now_ms: u64| {
        let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
        let mut asked = front::get(&path, Some(&credential));
        asked
            .headers
            .push((MIN_POSITION_HEADER.to_owned(), header_value.clone()));
        asked
    });
    let Some(answer) = run.at_a_front(To::Any, None, request)? else {
        return Ok(false);
    };
    if front::unavailable(&answer) {
        return Ok(false);
    }
    let code = front::said(&answer, "code");
    let names = front::said(&answer, "names");
    if answer.status != 400
        || code.as_deref() != Some("malformed_min_position")
        || names.as_deref() != Some(MIN_POSITION_HEADER)
    {
        return Err(failure_of(
            run,
            format!(
                "list with {label} in {MIN_POSITION_HEADER} answered {} code={code:?} names={names:?}, expected 400 \
                 malformed_min_position: {}",
                answer.status,
                String::from_utf8_lossy(&answer.body)
            ),
        ));
    }
    Ok(true)
}

/// Holds a list past a settled wait's position for `HELD_MS` under faults while nothing moves it:
/// must never answer 200 and must not poll `position_not_reached`.
fn held_while_nothing_moves(run: &mut Run, waits: &Waits, id: &str, header_value: &str) -> Result<(), Failure> {
    let path = format!(
        "/apps/{}/tdata/{WAIT_SET}?$filter=status%20eq%20'Settled'&$count=true&$top=1",
        waits.app
    );
    let (issuer, subject) = (waits.made.issuer.clone(), person_of(0, &waits.made.tenant));
    let header_value = header_value.to_owned();
    let request = Box::new(move |now_ms: u64| {
        let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
        let mut asked = front::get(&path, Some(&credential));
        asked
            .headers
            .push((MIN_POSITION_HEADER.to_owned(), header_value.clone()));
        asked
    });
    let began_ms = run.sim.world().elapsed_ms();
    let caller = run.front.begin_tries(To::Any, None, request, (began_ms, None));
    let stretch_ends_ms = began_ms.saturating_add(HELD_MS);
    let mut answer = None;
    while answer.is_none() && run.sim.world().elapsed_ms() < stretch_ends_ms {
        let driven = a_turn(run)?;
        for one in driven.over {
            if one.caller != caller {
                return Err(failure_of(
                    run,
                    format!("unexpected caller {} over during held list stretch", one.caller),
                ));
            }
            answer = Some(one.answer);
        }
    }
    if let Some(Some(early)) = &answer
        && front::done(early)
    {
        return Err(failure_of(
            run,
            format!(
                "held list on settled {id} past its position answered 200 with nothing moving it: {}",
                String::from_utf8_lossy(&early.body)
            ),
        ));
    }
    let held_for = run.sim.world().elapsed_ms().saturating_sub(began_ms);
    let told_not_reached = run
        .judge
        .tried
        .iter()
        .filter(|tried| tried.caller == caller)
        .filter(|tried| {
            tried
                .answer
                .as_ref()
                .is_some_and(|ans| front::said(ans, "code").as_deref() == Some("position_not_reached"))
        })
        .count();
    let most = held_for
        .checked_div(TOLD_AT_MOST_EVERY_MS)
        .unwrap_or(0)
        .saturating_add(1);
    if u64::try_from(told_not_reached).unwrap_or(u64::MAX) > most {
        return Err(failure_of(
            run,
            format!(
                "while nothing moved {id}, its held list was told {told_not_reached} times in {held_for} ms that its \
                 position is not reached, more than {most}: a list wait that polls"
            ),
        ));
    }
    if answer.is_none() {
        while run.front.in_flight() > 0 {
            let driven = a_turn(run)?;
            for one in driven.over {
                if one.caller != caller {
                    return Err(failure_of(
                        run,
                        format!("unexpected caller {} over while draining held list", one.caller),
                    ));
                }
                if let Some(done_ans) = &one.answer
                    && front::done(done_ans)
                {
                    return Err(failure_of(
                        run,
                        format!(
                            "held list on settled {id} past its position answered 200 while draining: {}",
                            String::from_utf8_lossy(&done_ans.body)
                        ),
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Best-effort open + settle under faults; returns `Some((actor, position))` if settled.
fn open_and_settle_best_effort(run: &mut Run, waits: &Waits, id: &str) -> Result<Option<(String, u64)>, Failure> {
    if try_move(run, waits, id, "open", &format!("{id}-open"))?.is_none() {
        return Ok(None);
    }
    try_move(run, waits, id, "settle", &format!("{id}-settle"))
}

fn try_move(run: &mut Run, waits: &Waits, id: &str, action: &str, key: &str) -> Result<Option<(String, u64)>, Failure> {
    let route = apps::move_path(&waits.app, WAIT_SET, id, action);
    let key = key.to_owned();
    let body = apps::json_of(&[]).unwrap_or_default();
    let (issuer, subject) = (waits.made.issuer.clone(), person_of(0, &waits.made.tenant));
    let request = Box::new(move |now_ms: u64| {
        let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
        front::post(&route, &key, Some(&credential), &body)
    });
    let actor = waits.place.record(WAIT_SET, id);
    let Some(answer) = run.at_a_front(To::Any, Some(&actor), request)? else {
        return Ok(None);
    };
    if !front::done(&answer) {
        return Ok(None);
    }
    let Some(receipt_actor) = front::said(&answer, "actor") else {
        return Ok(None);
    };
    let Some(position) = front::number(&answer, "position") else {
        return Ok(None);
    };
    Ok(Some((receipt_actor, position)))
}

fn must_move(run: &mut Run, waits: &Waits, id: &str, action: &str, key: &str) -> Result<(String, u64), Failure> {
    try_move(run, waits, id, action, key)?
        .ok_or_else(|| failure_of(run, format!("move {action} on {id} did not commit once quiet")))
}

fn signed_get(waits: &Waits, path: &str, now_ms: u64) -> temper_api::ApiRequest {
    let subject = person_of(0, &waits.made.tenant);
    let credential = waits.made.issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
    front::get(path, Some(&credential))
}

fn list_once(
    run: &mut Run,
    waits: &Waits,
    node: u64,
    path: &str,
    min_position: Option<&str>,
) -> Result<temper_api::ApiAnswer, Failure> {
    let now_ms = run.sim.world().elapsed_ms();
    let mut request = signed_get(waits, path, now_ms);
    if let Some(value) = min_position {
        request.headers.push((MIN_POSITION_HEADER.to_owned(), value.to_owned()));
    }
    run.once_at_a_front(node, request)?
        .ok_or_else(|| failure_of(run, format!("list {path} at node {node} received no answer once quiet")))
}

fn up_node(run: &Run) -> Result<u64, Failure> {
    run.sim
        .world()
        .nodes()
        .iter()
        .find(|node| node.admitting() && !node.stalled())
        .map(temper_sim::NodeView::id)
        .ok_or_else(|| failure_of(run, "no node up once quiet".to_owned()))
}

fn rows_from(body: &str) -> Vec<(String, u64)> {
    let Some(rows) = value_after(body, "rows") else {
        return Vec::new();
    };
    objects_in(&rows)
        .into_iter()
        .filter_map(|item| {
            let id = value_after(&item, "id")?.trim_matches('"').to_owned();
            let pos = value_after(&item, "position")?.parse::<u64>().ok()?;
            Some((id, pos))
        })
        .collect()
}
