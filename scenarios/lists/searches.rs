//! A search across a record's text fields, through the front, against single reads (S-READ-02): `contains(*, 'text')`
//! asks whether any of the record's indexed text fields holds the text, and `contains((a, b, c), 'text')` whether any
//! of the fields it names does, each ignoring case as `contains` on one field does, and each one comparison of the
//! filter's bound (`FILTER_TERMS`), however many fields it reads. A connector that searches every text field of a
//! record type with more text fields than that bound has no other filter that says so.
//!
//! The app is the waits app (apps/waits.qnt) with `FIELDS` indexed text fields on its wait and a first move, `write`,
//! that writes them all and leaves the wait settled, so no timer moves it; installed by the storm's own setup with the
//! seed's faults held, which then begin (`Run::start_set_up_before_the_faults`, decision 207). The run writes
//! `WORDS.len()` waits, the word in a different field and a different case in some of them and in none of the rest, and
//! closes some of those that hold it, so a list of the settled leaves them out. Then it reads, round after round, four
//! filters, each beside a single read of every wait:
//! - `contains(*, 'Word') and status eq 'Settled'`;
//! - `contains((line0, line3, line6), 'Word') and status eq 'Settled'`, three fields named;
//! - the first with 14 comparisons more, 16 in all, which the bound admits;
//! - the first with 15 more, 17 in all, which is refused `filter_past_its_bounds`.
//!
//! What it holds each list to, as an observer at the front sees it:
//! - a list is answered (200) as a list of rows, and the 17-comparison filter is refused `filter_past_its_bounds`
//!   whenever a front answers it at all;
//! - every row meets its filter on its own fields: it is settled and one of the fields the filter searches holds the
//!   word, ignoring case;
//! - no row is ahead of its record: a single read of it, made after the list, reflects that position or a later one;
//! - once the faults have ended (`Sim::quiet`, the run's liveness tail), each list catches up within `ROUNDS` rounds:
//!   it holds exactly the waits whose single reads find them settled with the word in a field it searches, each at the
//!   position that read reflects. Each round writes again each wait a read found no record of, and closes again each
//!   that should be closed and was read settled.
//!
//! check = "a_word_is_found_in_any_text_field"
//! covers = ["S-READ-02"]
//! route = "dst"

use temper_ir::kinds::principal::CallerKind;
use temper_ir::values::Value;

use super::{Read, Seen, WAIT_SET, Waits, failure_of, got, moved, objects_in, read_of, value_after};
use crate::Ending;
use crate::client::To;
use crate::suite::apps::{self, Loaded};
use crate::suite::front;
use crate::suite::storm::Run;
use temper_sim::Failure;

/// How many text fields the edited wait holds, each indexed: more than a filter's comparisons may be.
const FIELDS: usize = 20;
/// Where each wait the run writes holds the word, if it does: the field's number and its text, each in a case of its
/// own, a field holding other text in every other place.
const WORDS: &[Option<(usize, &str)>] = &[
    Some((0, "Word")),
    None,
    Some((3, "the WORD is out")),
    None,
    Some((11, "a wOrD apart")),
    None,
    Some((19, "words")),
    Some((6, "word")),
    Some((3, "Wordless")),
];
/// Which of the waits are closed once written, so a list of the settled leaves them out.
const CLOSED: &[usize] = &[2, 5];
/// The word the lists search for, in the case a caller types it.
const WORD: &str = "Word";
/// The fields the named search reads.
const NAMED: &[usize] = &[0, 3, 6];
/// How many comparisons the longest filter the bound admits holds, and one past it.
const MOST_TERMS: usize = 16;
/// How many rows a page holds at most, so that a list takes several pages.
const PAGE: usize = 4;
/// How many rounds the lists are read with the run's faults on, judged on what every list holds.
const ROUNDS_UNDER_FAULTS: usize = 6;
/// How many rounds the lists have, once the faults have ended, to catch up with the single reads.
const ROUNDS: usize = 12;
/// How many steps of the run go by between rounds, faults on, so feeds and takeovers happen in between.
const BETWEEN_ROUNDS: usize = 40;
/// How long on the run's clock, after the round's writes, the scenario lets pass before it lists, so their feeds can
/// reach the index.
const FEED_SETTLE_MS: u64 = 5_000;
/// How many pages one list may take before the scenario says it never ended.
const MOST_PAGES: usize = 16;

pub fn a_word_is_found_in_any_text_field(seed: u64) -> Ending {
    let started = notes()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|notes| Run::start_set_up_before_the_faults(seed, vec![("notes", notes)]));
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

/// The waits app with `FIELDS` indexed text fields on its wait, each empty when a wait opens, and a first move, `write`,
/// that its person may make, which writes them all and leaves the wait settled.
pub(crate) fn notes() -> Result<Loaded, String> {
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
                &format!("pure val marks: List[Mark] = [{marks}]\n  {TIMERS}"),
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
fn notes_of(run: &Run) -> Option<Waits> {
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

/// The text the wait at this place in `WORDS` holds in each field.
fn texts_of(at: usize) -> Vec<(String, Value)> {
    (0..FIELDS)
        .map(|number| {
            let text = match WORDS.get(at).copied().flatten() {
                Some((holds, text)) if holds == number => text.to_owned(),
                _ => format!("plain text {at} {number}"),
            };
            (field(number), apps::text(&text))
        })
        .collect()
}

/// A wait's write by the tenant's first person, under its one key, so a write asked again is the same write.
fn written(run: &mut Run, notes: &Waits, id: &str, at: usize) -> Result<(), Failure> {
    let principal = apps::caller(notes.place.tenant, CallerKind::Person);
    let request = apps::a_move(
        notes.place,
        (WAIT_SET, id),
        ("write", texts_of(at)),
        principal,
        &format!("{id}-write"),
    )
    .map_err(|why| failure_of(run, why))?;
    run.ask(To::Any, &request).map(drop)
}

/// One of the lists the run reads: its filter as a caller writes it, and which fields it searches (all, when none are
/// named).
struct Search {
    filter: String,
    fields: Option<&'static [usize]>,
}

/// The filter of `contains(*, 'Word') and status eq 'Settled'` with `more` comparisons after it that leave out no wait
/// of the run's.
fn every_field_and(more: usize) -> String {
    format!("contains(*, '{WORD}') and status eq 'Settled'{}", more_terms(more))
}

/// So many more comparisons, each one no row fails: `and id ne 'none-<n>'`.
fn more_terms(more: usize) -> String {
    (0..more).map(|at| format!(" and id ne 'none-{at}'")).collect()
}

fn searches() -> Vec<Search> {
    let named = NAMED.iter().map(|at| field(*at)).collect::<Vec<_>>().join(", ");
    vec![
        Search {
            filter: every_field_and(0),
            fields: None,
        },
        Search {
            filter: format!("contains(({named}), '{WORD}') and status eq 'Settled'"),
            fields: Some(NAMED),
        },
        Search {
            filter: every_field_and(MOST_TERMS.saturating_sub(2)),
            fields: None,
        },
        // The list of three fields counts once too: with 14 more it holds 16 comparisons if a search counts once, and
        // 18 if each field it names counted.
        Search {
            filter: format!(
                "contains(({named}), '{WORD}') and status eq 'Settled'{}",
                more_terms(MOST_TERMS.saturating_sub(2))
            ),
            fields: Some(NAMED),
        },
    ]
}

/// A filter as a query's value holds it: its spaces as `%20`.
fn path_of(notes: &Waits, filter: &str) -> String {
    format!(
        "/apps/{}/tdata/{WAIT_SET}?$filter={}&$orderby=id&$top={PAGE}",
        notes.app,
        filter.replace(' ', "%20")
    )
}

/// One whole list, page after page through each page's next link, or none if a page was not answered now, or why it
/// was not one.
fn the_list(run: &mut Run, notes: &Waits, filter: &str) -> Result<Result<Option<Vec<Seen>>, String>, Failure> {
    let mut path = path_of(notes, filter);
    let mut rows = Vec::new();
    for _ in 0..MOST_PAGES {
        let Some(answer) = got(run, notes, &path)? else {
            return Ok(Ok(None));
        };
        if front::unavailable(&answer) {
            return Ok(Ok(None));
        }
        let text = String::from_utf8_lossy(&answer.body).into_owned();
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
            Some(next) => path = format!("/apps/{}/tdata/{WAIT_SET}{next}", notes.app),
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

/// Whether these fields meet a search: settled, and one of the fields it searches holds the word, ignoring case.
fn meets(fields: &str, search: &Search) -> bool {
    let word = WORD.to_ascii_lowercase();
    let settled = text_in(fields, "status").as_deref() == Some("Settled");
    let numbers: Vec<usize> = search.fields.map_or_else(|| (0..FIELDS).collect(), <[usize]>::to_vec);
    settled
        && numbers.iter().any(|number| {
            text_in(fields, &field(*number)).is_some_and(|text| text.to_ascii_lowercase().contains(&word))
        })
}

fn searched(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(notes) = notes_of(run) else {
        return Err(failure_of(
            run,
            "nothing tested: the setup installed no edited waits through the front to search".to_owned(),
        ));
    };
    let ids: Vec<String> = (0..WORDS.len()).map(|at| format!("sw-{seed}-{at}")).collect();
    let searches = searches();
    let past_the_bound = every_field_and(MOST_TERMS.saturating_sub(1));
    let mut refused_past = false;
    let mut reads: Vec<Read> = Vec::new();
    let mut last = String::new();
    for round in 0..ROUNDS_UNDER_FAULTS.saturating_add(ROUNDS) {
        let under_faults = round < ROUNDS_UNDER_FAULTS;
        if round == ROUNDS_UNDER_FAULTS {
            run.sim.quiet(&mut run.judge)?;
            run.drain()?;
        }
        run.steps(BETWEEN_ROUNDS)?;
        // Each wait no read has found yet is written, under its one key, and each to close that a read found settled is
        // closed.
        for (at, id) in ids.iter().enumerate() {
            match reads.get(at) {
                None | Some(Read::NoRecord) => written(run, &notes, id, at)?,
                Some(Read::Record(read))
                    if CLOSED.contains(&at) && text_in(&read.fields, "status").as_deref() == Some("Settled") =>
                {
                    moved(run, &notes, (id, "close"), &format!("{id}-close"))?;
                }
                Some(Read::Record(_) | Read::NotNow) => {}
            }
        }
        let nodes: Vec<u64> = run.sim.world().nodes().iter().map(temper_sim::NodeView::id).collect();
        run.sim.pass(FEED_SETTLE_MS, &nodes, &mut run.judge)?;
        let path = path_of(&notes, &past_the_bound);
        if let Some(answer) = got(run, &notes, &path)?
            && !front::unavailable(&answer)
        {
            if front::said(&answer, "code").as_deref() != Some("filter_past_its_bounds") {
                let said = format!(
                    "a filter of {} comparisons was answered {}, not refused filter_past_its_bounds: {}",
                    MOST_TERMS.saturating_add(1),
                    answer.status,
                    String::from_utf8_lossy(&answer.body)
                );
                return Err(failure_of(run, said));
            }
            refused_past = true;
        }
        let mut lists = Vec::new();
        for search in &searches {
            match the_list(run, &notes, &search.filter)? {
                Ok(listed) => lists.push(listed),
                Err(why) => return Err(failure_of(run, why)),
            }
        }
        // Each wait's single read, made after the lists, so no row may be ahead of it.
        reads.clear();
        for id in &ids {
            reads.push(read_of(run, &notes, id)?);
        }
        let mut behind = Vec::new();
        for (search, listed) in searches.iter().zip(&lists) {
            let Some(rows) = listed else {
                behind.push(format!("a page of {} was not answered", search.filter));
                continue;
            };
            for row in rows {
                if !meets(&row.fields, search) {
                    let said = format!(
                        "the list {} holds {} at {}, which does not meet it: {}",
                        search.filter, row.id, row.position, row.fields
                    );
                    return Err(failure_of(run, said));
                }
                let at = ids.iter().position(|id| *id == row.id);
                if let Some(Read::Record(read)) = at.and_then(|at| reads.get(at))
                    && row.position > read.position
                {
                    let said = format!(
                        "the list {} holds {} at {}, past where a later single read finds its log: {}",
                        search.filter, row.id, row.position, read.position
                    );
                    return Err(failure_of(run, said));
                }
            }
            let mut wanted: Vec<(String, u64)> = Vec::new();
            for read in &reads {
                match read {
                    Read::Record(read) if meets(&read.fields, search) => wanted.push((read.id.clone(), read.position)),
                    Read::Record(_) | Read::NoRecord => {}
                    Read::NotNow => behind.push("a single read was not answered".to_owned()),
                }
            }
            let held: Vec<(String, u64)> = rows.iter().map(|row| (row.id.clone(), row.position)).collect();
            if held != wanted {
                behind.push(format!(
                    "{} held {held:?} where single reads find {wanted:?}",
                    search.filter
                ));
            }
        }
        if behind.is_empty() && !under_faults {
            if !refused_past {
                last = format!(
                    "no front answered the filter of {} comparisons",
                    MOST_TERMS.saturating_add(1)
                );
                continue;
            }
            eprintln!("note: seed {seed}: the searches caught up in round {round}");
            return Ok(());
        }
        last = format!("after round {round}: {}", behind.join("; "));
    }
    Err(failure_of(
        run,
        format!("in {ROUNDS} rounds after the faults ended the searches never caught up with the single reads: {last}"),
    ))
}
