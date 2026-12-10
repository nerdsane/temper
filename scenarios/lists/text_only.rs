//! A search of every field reads only text fields (S-READ-02): `contains(*, 'text')` asks whether any of the record's
//! indexed text fields holds the text, and `*` stands for those alone, never an indexed field of another type. A record
//! type that indexes a number beside its text is searched across its text as one with no number is, and never refused
//! for the number.
//!
//! The app is the waits app (apps/waits.qnt) with `FIELDS` indexed text fields on its wait and its int field `pokes`
//! indexed too, and a first move, `write`, that writes the text fields and leaves the wait settled, so no timer moves
//! it; installed by the storm's own setup with the seed's faults held, which then begin
//! (`Run::start_set_up_before_the_faults`, decision 207). The run writes `WORDS.len()` waits, the word in a different
//! field and a different case in some of them and in none of the rest, and `DIGIT`, which is how `pokes` renders on
//! every wait the run writes (each writes it 0), in a text field of a few of them and in no text field of the rest. Then
//! it reads, round after round, beside a single read of every wait:
//! - `contains(*, 'Word') and status eq 'Settled'`;
//! - `contains(*, '0') and status eq 'Settled'`, which every wait's `pokes` would meet were it searched;
//! - `contains(pokes, '0') and status eq 'Settled'`, a search of the one indexed field that is no text, which SPEC
//!   S-READ-04 does not admit (a search is over one indexed text field, a list of them, or `*`).
//!
//! What it holds each list to, as an observer at the front sees it:
//! - each `*` list is answered (200) as a list of rows, and never refused `not_a_text_field`, which says `*` reached a
//!   field that is no text;
//! - the search of `pokes` is refused 400 `not_a_text_field` naming `pokes` whenever a front answers it at all, and
//!   some front answers it before the run is judged caught up;
//! - every row meets its search on its own fields: it is settled and one of its text fields holds the text, ignoring
//!   case, so a wait whose `pokes` alone renders `0` is never listed by the second;
//! - no row is ahead of its record: a single read of it, made after the list, reflects that position or a later one;
//! - once the faults have ended (`Sim::quiet`, the run's liveness tail), each list catches up within `ROUNDS` rounds:
//!   it holds exactly the waits whose single reads find them settled with the text in a text field, each at the
//!   position that read reflects. Each round writes again each wait a read found no record of.
//!
//! check = "a_search_of_every_field_reads_only_text_fields"
//! covers = ["S-READ-02"]
//! route = "dst"

use temper_ir::kinds::principal::CallerKind;
use temper_ir::values::Value;

use super::{Read, Seen, WAIT_SET, Waits, failure_of, got, objects_in, read_of, value_after};
use crate::Ending;
use crate::client::To;
use crate::suite::apps::{self, Loaded};
use crate::suite::front;
use crate::suite::storm::Run;
use temper_sim::Failure;

/// How many text fields the edited wait holds, each indexed.
const FIELDS: usize = 3;
/// The indexed field of the wait that is no text: the waits' own count of pokes.
const NUMBER: &str = "pokes";
/// Where each wait the run writes holds the word, if it does: the field's number and its text, each in a case of its
/// own, a field holding other text in every other place.
const WORDS: &[Option<(usize, &str)>] = &[
    Some((0, "Word")),
    None,
    Some((2, "the WORD is out")),
    Some((1, "a wOrD apart")),
    None,
];
/// The word the first list searches for, in the case a caller types it.
const WORD: &str = "Word";
/// Where each wait the run writes holds `DIGIT` in a text field, if it does, in a field the word is not in.
const DIGITS: &[Option<(usize, &str)>] = &[None, Some((1, "room 0")), None, Some((2, "10 apples")), None];
/// What the second list searches for: how `pokes` renders on every wait the run writes, which no text field holds but
/// those `DIGITS` names.
const DIGIT: &str = "0";
/// What the text fields hold where neither the word nor `DIGIT` is: no digit, and no word the lists search for.
const PLAIN: &[&str] = &["alpha", "beta", "gamma", "delta", "epsilon"];
/// How many rows a page holds at most, so that a list takes several pages.
const PAGE: usize = 2;
/// How many rounds the list is read with the run's faults on, judged on what every list holds.
const ROUNDS_UNDER_FAULTS: usize = 4;
/// How many rounds the list has, once the faults have ended, to catch up with the single reads.
const ROUNDS: usize = 12;
/// How many steps of the run go by between rounds, faults on, so feeds and takeovers happen in between.
const BETWEEN_ROUNDS: usize = 40;
/// How long on the run's clock, after the round's writes, the scenario lets pass before it lists, so their feeds can
/// reach the index.
const FEED_SETTLE_MS: u64 = 5_000;
/// How many pages one list may take before the scenario says it never ended.
const MOST_PAGES: usize = 16;

pub fn a_search_of_every_field_reads_only_text_fields(seed: u64) -> Ending {
    let started = texts()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|texts| Run::start_set_up_before_the_faults(seed, vec![("texts", texts)]));
    let mut run = match started {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = searched(&mut run, seed);
    run.ended(judged.err())
}

/// The name of the text field of this number.
fn field(at: usize) -> String {
    format!("line{at}")
}

/// The waits app with `FIELDS` indexed text fields on its wait, each empty when a wait opens, its `pokes` indexed too,
/// and a first move, `write`, that its person may make, which writes the text fields and leaves the wait settled.
fn texts() -> Result<Loaded, String> {
    const ROW: &str = "type Row = { status: WaitStatus, pokes: int, lapses: int }";
    const ASKS: &str = "type Ask = NoAsks";
    const OPEN: &str = r#"{ name: "open", from: FirstMove },"#;
    const TIMERS: &str = "pure val status_timers";
    const OPENED: &str = "next: { status: Waiting, pokes: 0, lapses: 0 },";
    const POKE: &str = "pure def poke_guard";
    const MOVES: &str = r#"moves: ["open", "poke", "settle", "reopen", "close", "lapse"] }"#;
    apps::waits_edited(|text| {
        if ![ROW, ASKS, OPEN, TIMERS, OPENED, POKE, MOVES]
            .iter()
            .all(|line| text.contains(line))
        {
            return None;
        }
        let names: Vec<String> = (0..FIELDS).map(field).collect();
        let joined = |each: &dyn Fn(&String) -> String| names.iter().map(each).collect::<Vec<_>>().join(", ");
        let typed = joined(&|name| format!("{name}: str"));
        let marks = joined(&|name| format!(r#"Indexed("{name}")"#));
        let empty = joined(&|name| format!(r#"{name}: """#));
        let given = joined(&|name| format!("{name}: i.{name}"));
        let write = format!(
            "pure def write_guard(i: WriteIn, c: Ctx): bool = true\n  pure def write_apply(i: WriteIn, c: Ctx): \
             Move[Row, Do, Msg, Ask] = {{\n    next: {{ status: Settled, pokes: 0, lapses: 0, {given} }},\n    follow: \
             [],\n  }}\n  {POKE}"
        );
        Some(
            text.replacen(
                ROW,
                &format!("type Row = {{ status: WaitStatus, pokes: int, lapses: int, {typed} }}"),
                1,
            )
            .replacen(ASKS, &format!("{ASKS}\n  type WriteIn = {{ {typed} }}"), 1)
            .replacen(OPEN, &format!("{OPEN}\n    {{ name: \"write\", from: FirstMove }},"), 1)
            .replacen(
                TIMERS,
                &format!("pure val marks: List[Mark] = [{marks}, Indexed(\"{NUMBER}\")]\n  {TIMERS}"),
                1,
            )
            .replacen(
                OPENED,
                &format!("next: {{ status: Waiting, pokes: 0, lapses: 0, {empty} }},"),
                1,
            )
            .replacen(POKE, &write, 1)
            .replacen(
                MOVES,
                r#"moves: ["open", "write", "poke", "settle", "reopen", "close", "lapse"] }"#,
                1,
            ),
        )
    })
}

/// The edited app of the first tenant that has one, as the API named it.
fn texts_app(run: &Run) -> Option<Waits> {
    let place = run.more.first().copied().flatten()?;
    let hex = |id: &str| u128::from_str_radix(id, 16).ok();
    let made = run.made.iter().find(|made| hex(&made.tenant) == Some(place.tenant))?;
    let app = made.apps.iter().find(|(_, id)| hex(id) == Some(place.app))?;
    Some(Waits {
        place,
        app: app.1.clone(),
        made: made.clone(),
    })
}

/// The text the wait at this place in `WORDS` and `DIGITS` holds in each field.
fn texts_of(at: usize) -> Vec<(String, Value)> {
    let plain = |number: usize| {
        let of = |place: usize| PLAIN.get(place).copied().unwrap_or("omega");
        format!("plain text {} {}", of(at), of(number))
    };
    (0..FIELDS)
        .map(|number| {
            let text = match (WORDS.get(at).copied().flatten(), DIGITS.get(at).copied().flatten()) {
                (Some((holds, text)), _) | (_, Some((holds, text))) if holds == number => text.to_owned(),
                _ => plain(number),
            };
            (field(number), apps::text(&text))
        })
        .collect()
}

/// A wait's write by the tenant's first person, under its one key, so a write asked again is the same write.
fn written(run: &mut Run, texts: &Waits, id: &str, at: usize) -> Result<(), Failure> {
    let principal = apps::caller(texts.place.tenant, CallerKind::Person);
    let request = apps::a_move(
        texts.place,
        (WAIT_SET, id),
        ("write", texts_of(at)),
        principal,
        &format!("{id}-write"),
    )
    .map_err(|why| failure_of(run, why))?;
    run.ask(To::Any, &request).map(drop)
}

/// The filters the run lists by, each with the text it searches every text field for.
fn every_text_field() -> [(String, &'static str); 2] {
    [WORD, DIGIT].map(|text| (format!("contains(*, '{text}') and status eq 'Settled'"), text))
}

/// The search of the indexed field that is no text, which the authorizer refuses.
fn of_the_number() -> String {
    format!("contains({NUMBER}, '{DIGIT}') and status eq 'Settled'")
}

/// A filter as a query's value holds it: its spaces as `%20`.
fn path_of(texts: &Waits, filter: &str) -> String {
    format!(
        "/apps/{}/tdata/{WAIT_SET}?$filter={}&$orderby=id&$top={PAGE}",
        texts.app,
        filter.replace(' ', "%20")
    )
}

/// One whole list, page after page through each page's next link, or none if a page was not answered now, or why it
/// was not one.
fn the_list(run: &mut Run, texts: &Waits, filter: &str) -> Result<Result<Option<Vec<Seen>>, String>, Failure> {
    let mut path = path_of(texts, filter);
    let mut rows = Vec::new();
    for _ in 0..MOST_PAGES {
        let Some(answer) = got(run, texts, &path)? else {
            return Ok(Ok(None));
        };
        if front::unavailable(&answer) {
            return Ok(Ok(None));
        }
        let text = String::from_utf8_lossy(&answer.body).into_owned();
        // An index that hears `*` itself, from a node that held no description to name the text fields from, refuses
        // it naming `*`; naming any other field, it says `*` was named as a field that is no text.
        if front::said(&answer, "code").as_deref() == Some("not_a_text_field")
            && let Some(named) = front::said(&answer, "names")
            && named != "*"
        {
            return Ok(Err(format!(
                "`*` reached {named}, an indexed field that is no text: the list {filter} answered {}: {text}",
                answer.status
            )));
        }
        if !front::done(&answer) {
            return Ok(Err(format!("the list {filter} answered {}: {text}", answer.status)));
        }
        let Some(listed) = value_after(&text, "rows") else {
            return Ok(Err(format!("the list {filter} holds no rows: {text}")));
        };
        for row in objects_in(&listed) {
            let (Some(id), Some(position), Some(fields)) = (
                value_after(&row, "id"),
                value_after(&row, "position").and_then(|at| at.parse().ok()),
                value_after(&row, "fields"),
            ) else {
                return Ok(Err(format!(
                    "a row of the list {filter} names no id, position or fields: {row}"
                )));
            };
            rows.push(Seen {
                id: id.trim_matches('"').to_owned(),
                position,
                fields,
            });
        }
        match front::said(&answer, "next") {
            Some(next) => path = format!("/apps/{}/tdata/{WAIT_SET}{next}", texts.app),
            None => return Ok(Ok(Some(rows))),
        }
    }
    Ok(Err(format!("the list {filter} took more than {MOST_PAGES} pages")))
}

/// What a record's fields hold under this name, as text, if they hold it as text.
fn text_in(fields: &str, name: &str) -> Option<String> {
    let quoted = value_after(fields, name)?;
    Some(quoted.strip_prefix('"')?.strip_suffix('"')?.to_owned())
}

/// Whether these fields meet a search for this text: settled, and one of the text fields holds it, ignoring case.
fn meets(fields: &str, searched: &str) -> bool {
    let word = searched.to_ascii_lowercase();
    let settled = text_in(fields, "status").as_deref() == Some("Settled");
    settled
        && (0..FIELDS)
            .any(|number| text_in(fields, &field(number)).is_some_and(|text| text.to_ascii_lowercase().contains(&word)))
}

/// Whether `pokes` renders as holding this text on a record with these fields.
fn number_holds(fields: &str, searched: &str) -> bool {
    value_after(fields, NUMBER).is_some_and(|rendered| rendered.trim_matches('"').contains(searched))
}

/// The search of `pokes`, if a front answered it now: whether it was refused `not_a_text_field` naming `pokes`, or why
/// it was something else.
fn number_refused(run: &mut Run, texts: &Waits) -> Result<Result<bool, String>, Failure> {
    let filter = of_the_number();
    let Some(answer) = got(run, texts, &path_of(texts, &filter))? else {
        return Ok(Ok(false));
    };
    if front::unavailable(&answer) {
        return Ok(Ok(false));
    }
    let refused = answer.status == 400
        && front::said(&answer, "code").as_deref() == Some("not_a_text_field")
        && front::said(&answer, "names").as_deref() == Some(NUMBER);
    if refused {
        return Ok(Ok(true));
    }
    Ok(Err(format!(
        "a search of the non-text field {NUMBER} was not refused not_a_text_field naming it: {filter} answered {}: {}",
        answer.status,
        String::from_utf8_lossy(&answer.body)
    )))
}

fn searched(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(texts) = texts_app(run) else {
        return Err(failure_of(
            run,
            "nothing tested: the setup installed no edited waits through the front to search".to_owned(),
        ));
    };
    let ids: Vec<String> = (0..WORDS.len()).map(|at| format!("to-{seed}-{at}")).collect();
    let searches = every_text_field();
    let mut number_was_refused = false;
    let mut reads: Vec<Read> = Vec::new();
    let mut last = String::new();
    for round in 0..ROUNDS_UNDER_FAULTS.saturating_add(ROUNDS) {
        let under_faults = round < ROUNDS_UNDER_FAULTS;
        if round == ROUNDS_UNDER_FAULTS {
            run.sim.quiet(&mut run.judge)?;
            run.drain()?;
        }
        run.steps(BETWEEN_ROUNDS)?;
        // Each wait no read has found yet is written, under its one key.
        for (at, id) in ids.iter().enumerate() {
            if matches!(reads.get(at), None | Some(Read::NoRecord)) {
                written(run, &texts, id, at)?;
            }
        }
        let nodes: Vec<u64> = run.sim.world().nodes().iter().map(temper_sim::NodeView::id).collect();
        run.sim.pass(FEED_SETTLE_MS, &nodes, &mut run.judge)?;
        match number_refused(run, &texts)? {
            Ok(refused) => number_was_refused |= refused,
            Err(why) => return Err(failure_of(run, why)),
        }
        let mut lists = Vec::new();
        for (filter, _) in &searches {
            match the_list(run, &texts, filter)? {
                Ok(listed) => lists.push(listed),
                Err(why) => return Err(failure_of(run, why)),
            }
        }
        // Each wait's single read, made after the lists, so no row may be ahead of it.
        reads.clear();
        for id in &ids {
            reads.push(read_of(run, &texts, id)?);
        }
        let mut behind = Vec::new();
        for ((filter, searched), listed) in searches.iter().zip(&lists) {
            let Some(rows) = listed else {
                behind.push(format!("a page of {filter} was not answered"));
                continue;
            };
            for row in rows {
                if !meets(&row.fields, searched) {
                    let said = if number_holds(&row.fields, searched) {
                        format!(
                            "`*` found a wait by its {NUMBER}, a field that holds no text: the list {filter} holds {} \
                             at {}, whose text fields do not hold '{searched}': {}",
                            row.id, row.position, row.fields
                        )
                    } else {
                        format!(
                            "the list {filter} holds {} at {}, which does not meet it: {}",
                            row.id, row.position, row.fields
                        )
                    };
                    return Err(failure_of(run, said));
                }
                let at = ids.iter().position(|id| *id == row.id);
                if let Some(Read::Record(read)) = at.and_then(|at| reads.get(at))
                    && row.position > read.position
                {
                    let said = format!(
                        "the list {filter} holds {} at {}, past where a later single read finds its log: {}",
                        row.id, row.position, read.position
                    );
                    return Err(failure_of(run, said));
                }
            }
            let mut wanted: Vec<(String, u64)> = Vec::new();
            for read in &reads {
                match read {
                    Read::Record(read) if meets(&read.fields, searched) => {
                        wanted.push((read.id.clone(), read.position));
                    }
                    Read::Record(_) | Read::NoRecord => {}
                    Read::NotNow => behind.push("a single read was not answered".to_owned()),
                }
            }
            let held: Vec<(String, u64)> = rows.iter().map(|row| (row.id.clone(), row.position)).collect();
            if held != wanted {
                behind.push(format!("{filter} held {held:?} where single reads find {wanted:?}"));
            }
        }
        if behind.is_empty() && !under_faults {
            if !number_was_refused {
                last = format!("after round {round}: no front answered {}", of_the_number());
                continue;
            }
            eprintln!("note: seed {seed}: the searches of every text field caught up in round {round}");
            return Ok(());
        }
        last = format!("after round {round}: {}", behind.join("; "));
    }
    Err(failure_of(
        run,
        format!("in {ROUNDS} rounds after the faults ended the searches never caught up with the single reads: {last}"),
    ))
}
