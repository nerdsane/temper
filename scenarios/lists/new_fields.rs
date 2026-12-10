//! A list shows a field a later version added, on a record no move has touched since, as a single read of that record
//! shows it: the field's declared start under the bundle the app serves (S-READ-02, with S-EVOLVE-02's start). On
//! staging, 1 December 2026, Arni Ops' Targets list showed `watchers` and `cleared` blank on a Target untouched since
//! the deploy that added them, where a read of the Target by its id showed their starts (t-unikon-list-blank-new-fields):
//! an index's copy holds what the record's actor sent it, and the index's list read it as it stood, so a field the copy
//! never held read as none, and a copy sent again under one version kept that version's start through the next.
//!
//! The run's first tenant installs the suite's apps through the front, by the storm's own setup with the seed's faults
//! held, and the faults then begin (`Run::start_set_up_before_the_faults`, decision 207). Its person then makes an app
//! of their own, the shelves (apps/shelves.qnt), and deploys its first version, where a book has a title and a score. It
//! puts two books, and lists the books until both are listed, so the index holds a copy of each made under the first
//! version. It deploys the second, where a book gains `grade`, indexed, which starts at 7, and puts a third book, graded
//! 8. Then it deploys the third, where `grade` starts at 9, and touches nothing. A book is its own record in its own
//! actor: one sent to the index again when a sibling in its actor moves on, which only a child record has, the suite's
//! judges can't yet take up (inv_grants), so this run leaves that case out.
//!
//! Under each of the later two versions it holds the run to, within `ROUNDS` rounds under the faults and `ROUNDS` more
//! once quiet, each a lease apart:
//! - a single read of each book shows the grade the version gives it: its start on the two books put before the
//!   second version, and 8 on the one put since;
//! - the list of books holds each book with the grade its single read shows;
//! - the list filtered on that start holds exactly the two books put before, and says so in its total;
//! - the list ordered by grade holds the books in their grades' order, a tie in their ids'.
//!
//! Each request is asked under its one key, a lease apart while no try was told an end, `ASKS` times under the faults
//! and `ASKS` more once quiet, as lists/evolved_module.rs asks.
//!
//! check = "a_list_shows_a_new_fields_start_on_an_untouched_record"
//! covers = ["S-READ-02"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_sim::Failure;

use super::{failure_of as failed, objects_in, value_after};
use crate::Ending;
use crate::client::To;
use crate::suite::apps::{self, Loaded, Place};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};

/// How many times a request is asked under its key, a lease apart, while none was told an end: so many under the
/// faults, and so many again once the run is quiet.
const ASKS: usize = 8;
/// How many times the app's status is read, a lease apart, while it waits for a deploy's adoption, and how many rounds
/// the books are read while the list catches up: so many under the faults, and so many again once the run is quiet.
const ROUNDS: usize = 16;
/// The most books one page of the list holds: more than the scenario puts.
const TOP: usize = 16;

pub fn a_list_shows_a_new_fields_start_on_an_untouched_record(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = shelved(&mut run).err();
    run.ended(failure)
}

/// Who signs a request: the issuer, the audience and the subject.
pub(super) type Signer = (Issuer, String, String);

/// One book: its id, and the version it is put under, `first` or `second`.
pub(super) struct Book {
    pub(super) part: &'static str,
    pub(super) id: String,
}

/// The two books put under the first version and the one put under the second, by id.
const BOOKS: [(&str, &str); 3] = [("kept", "first"), ("left", "first"), ("later", "second")];

/// These books, by id and the version each is put under.
pub(super) fn books_of(books: &[(&str, &'static str)]) -> Vec<Book> {
    books
        .iter()
        .map(|&(id, part)| Book {
            part,
            id: id.to_owned(),
        })
        .collect()
}

fn shelved(run: &mut Run) -> Result<(), Failure> {
    let first = apps::shelves().map_err(|why| failed(run, why))?;
    let graded = apps::shelves_graded().map_err(|why| failed(run, why))?;
    let regraded = apps::shelves_regraded().map_err(|why| failed(run, why))?;
    let shelves = made(run, &[&first, &graded, &regraded])?;
    let (person, id) = (&shelves.person, shelves.id.as_str());
    let books = books_of(&BOOKS);

    served(run, &shelves, ("shelves", &first))?;
    for book in books.iter().filter(|book| book.part == "first") {
        put(run, person, id, book, 3)?;
    }
    listed_under_the_first(run, person, id, &books)?;

    served(run, &shelves, ("shelves-graded", &graded))?;
    if let Some(second) = books.iter().find(|book| book.part == "second") {
        put(run, person, id, second, 8)?;
    }
    listed_as_read(run, person, id, (&books, 7), "the second version")?;

    served(run, &shelves, ("shelves-regraded", &regraded))?;
    listed_as_read(run, person, id, (&books, 9), "the third version")
}

/// The person's shelves app, made through the front, with each of these versions admitted in its place.
pub(super) struct Shelves {
    pub(super) person: Signer,
    pub(super) id: String,
    platform: Signer,
    place: Place,
}

/// The run's first tenant's person makes the shelves app; the operator's runs of admission left each version's records
/// in the app's place in the storm's store, and the judge holds every commit and every read to the app its bundle is.
pub(super) fn made(run: &mut Run, versions: &[&Loaded]) -> Result<Shelves, Failure> {
    let Some(made) = run.made.first().cloned() else {
        return Err(failed(run, "nothing tested: the run made no tenant".to_owned()));
    };
    let person: Signer = (made.issuer.clone(), AUDIENCE.to_owned(), person_of(0, &made.tenant));
    let made_app = to_an_end(
        run,
        &person,
        ("POST", "/apps", "shelves-app"),
        r#"{"readable_name":"shelves"}"#,
    )?;
    let Some(id) = made_app
        .as_ref()
        .filter(|answer| front::done(answer))
        .and_then(|answer| front::said(answer, "app"))
    else {
        return Err(failed(
            run,
            format!("the person's app was not made: {}", told(made_app.as_ref())),
        ));
    };
    let (Ok(tenant), Ok(app)) = (u128::from_str_radix(&made.tenant, 16), u128::from_str_radix(&id, 16)) else {
        return Err(failed(
            run,
            format!("a made tenant's or app's id is no hex: {}, {id}", made.tenant),
        ));
    };
    let place = Place { tenant, app };
    for version in versions {
        apps::admit(&run.front.store, &place.actor(""), version);
        run.judge.apps.push((version.hash.clone(), version.app.clone()));
    }
    let platform: Signer = (run.platform.clone(), "platform".to_owned(), "operator".to_owned());
    Ok(Shelves {
        person,
        id,
        platform,
        place,
    })
}

/// This version deployed under this key and adopted through its deploy's position, and the judge holds the app's
/// control to it.
pub(super) fn served(run: &mut Run, shelves: &Shelves, (key, version): (&str, &Loaded)) -> Result<(), Failure> {
    let bundles = format!("/apps/{}/bundles", shelves.id);
    let at = deployed(run, &shelves.person, (&bundles, key), (&version.written, &version.hash))?;
    adopted(run, &shelves.platform, (&shelves.id, key), at)?;
    let control = shelves.place.control();
    run.judge.served.retain(|(served, _)| *served != control);
    run.judge.served.push((control, version.hash.clone()));
    Ok(())
}

/// A move asked to an end, which must be done.
fn moved(run: &mut Run, person: &Signer, (path, key): (&str, &str), body: &str) -> Result<(), Failure> {
    let answer = to_an_end(run, person, ("POST", path, key), body)?;
    if answer.as_ref().is_some_and(front::done) {
        return Ok(());
    }
    Err(failed(
        run,
        format!("the move {path} under {key} was not done: {}", told(answer.as_ref())),
    ))
}

/// This book put, with this score.
pub(super) fn put(run: &mut Run, person: &Signer, id: &str, book: &Book, score: u64) -> Result<(), Failure> {
    let path = apps::move_path(id, "Book", &book.id, "put");
    let body = format!(r#"{{"title":"{}","score":{score}}}"#, book.id);
    moved(run, person, (&path, &format!("{}-put", book.id)), &body)
}

/// The list of books holds the two put under the first version, so the index holds a copy of each made under it.
pub(super) fn listed_under_the_first(run: &mut Run, person: &Signer, id: &str, books: &[Book]) -> Result<(), Failure> {
    let wanted: Vec<&str> = books
        .iter()
        .filter(|book| book.part == "first")
        .map(|book| book.id.as_str())
        .collect();
    let path = format!("/apps/{id}/tdata/Book?$orderby=id&$top={TOP}");
    let mut last = String::new();
    for round in 0..2 * ROUNDS {
        if round == ROUNDS {
            run.sim.quiet(&mut run.judge)?;
        }
        let rows = list(run, person, &path, round)?;
        if let Ok((rows, _)) = &rows
            && wanted.iter().all(|book| rows.iter().any(|(listed, _)| listed == book))
        {
            return Ok(());
        }
        last = format!("{rows:?}");
    }
    Err(failed(
        run,
        format!(
            "nothing tested: the books put under the first version, {wanted:?}, were never listed under it, read \
             {ROUNDS} rounds under the faults and {ROUNDS} once quiet: {last}"
        ),
    ))
}

/// Under the version that starts `grade` at `start`: each book's single read shows that start, or 8 on the book put
/// under the second version; the list holds each book with the grade its single read shows; the list filtered on the
/// start holds exactly the two books put before the second version, as its total says; and the list ordered by grade
/// holds the books in their grades' order. Read round after round, `ROUNDS` under the faults and `ROUNDS` more once
/// quiet, until all of that holds, and the last round's first miss is the failure.
fn listed_as_read(
    run: &mut Run,
    person: &Signer,
    id: &str,
    (books, start): (&[Book], u64),
    version: &str,
) -> Result<(), Failure> {
    let mut last = String::new();
    for round in 0..2 * ROUNDS {
        if round == ROUNDS {
            run.sim.quiet(&mut run.judge)?;
        }
        match round_of(run, person, id, (books, start), round)? {
            Ok(()) => return Ok(()),
            Err(why) => last = why,
        }
    }
    Err(failed(
        run,
        format!(
            "under {version} (grade starts at {start}), read {ROUNDS} rounds under the faults and {ROUNDS} once \
             quiet, a list never matched the books' single reads (S-READ-02): {last}"
        ),
    ))
}

/// One round of `listed_as_read`: what failed first, or nothing.
fn round_of(
    run: &mut Run,
    person: &Signer,
    id: &str,
    (books, start): (&[Book], u64),
    round: usize,
) -> Result<Result<(), String>, Failure> {
    let mut read = Vec::new();
    for book in books {
        let path = format!("/apps/{id}/tdata/Book('{}')", book.id);
        let answer = once(
            run,
            person,
            ("GET", &path, ""),
            "",
            if read.is_empty() { round } else { 0 },
        )?;
        let Some(answer) = answer.filter(front::done) else {
            return Ok(Err(format!("the single read of {} was not answered: {path}", book.id)));
        };
        let text = String::from_utf8_lossy(&answer.body).into_owned();
        let grade = value_after(&text, "fields").and_then(|fields| value_after(&fields, "grade"));
        let wanted = if book.part == "second" { 8 } else { start };
        if grade.as_deref() != Some(wanted.to_string().as_str()) {
            return Ok(Err(format!(
                "the single read of {} shows grade {grade:?}, where this version gives it {wanted}: {text}",
                book.id
            )));
        }
        read.push((book.id.clone(), grade));
    }
    let all = format!("/apps/{id}/tdata/Book?$orderby=id&$top={TOP}&$count=true");
    let rows = match list(run, person, &all, 0)? {
        Ok((rows, _)) => rows,
        Err(why) => return Ok(Err(why)),
    };
    for (book, grade) in &read {
        let Some((_, listed)) = rows.iter().find(|(listed, _)| listed == book) else {
            return Ok(Err(format!("the list of books does not hold {book}: {rows:?}")));
        };
        if listed != grade {
            return Ok(Err(format!(
                "the list shows {book} with grade {listed:?}, and its single read shows {grade:?}: {rows:?}"
            )));
        }
    }
    let filtered = format!("/apps/{id}/tdata/Book?$filter=grade%20eq%20{start}&$orderby=id&$top={TOP}&$count=true");
    let wanted: Vec<&str> = books
        .iter()
        .filter(|book| book.part == "first")
        .map(|book| book.id.as_str())
        .collect();
    match list(run, person, &filtered, 0)? {
        Ok((rows, count)) => {
            let ids: Vec<&str> = rows.iter().map(|(listed, _)| listed.as_str()).collect();
            if ids != wanted || count != u64::try_from(wanted.len()).ok() {
                return Ok(Err(format!(
                    "the list filtered on grade {start} holds {ids:?} with total {count:?}, where the single reads \
                     give {wanted:?}"
                )));
            }
        }
        Err(why) => return Ok(Err(why)),
    }
    let ordered = format!("/apps/{id}/tdata/Book?$orderby=grade&$top={TOP}");
    let mut by_grade: Vec<(u64, &str)> = books
        .iter()
        .map(|book| (if book.part == "second" { 8 } else { start }, book.id.as_str()))
        .collect();
    by_grade.sort_unstable();
    let wanted: Vec<&str> = by_grade.into_iter().map(|(_, book)| book).collect();
    match list(run, person, &ordered, 0)? {
        Ok((rows, _)) => {
            let ids: Vec<&str> = rows.iter().map(|(listed, _)| listed.as_str()).collect();
            if ids != wanted {
                return Ok(Err(format!(
                    "the list ordered by grade holds {ids:?}, where the single reads give {wanted:?}"
                )));
            }
        }
        Err(why) => return Ok(Err(why)),
    }
    Ok(Ok(()))
}

/// One page of a list of books, asked once: each row's id and the grade it shows, and the page's total if it says one;
/// or why it is no such page now.
pub(super) type Page = (Vec<(String, Option<String>)>, Option<u64>);

pub(super) fn list(run: &mut Run, person: &Signer, path: &str, at: usize) -> Result<Result<Page, String>, Failure> {
    let Some(answer) = once(run, person, ("GET", path, ""), "", at)? else {
        return Ok(Err(format!("the list {path} was not answered")));
    };
    let text = String::from_utf8_lossy(&answer.body).into_owned();
    if !front::done(&answer) {
        return Ok(Err(format!("the list {path} answered {}: {text}", answer.status)));
    }
    let Some(listed) = value_after(&text, "rows") else {
        return Ok(Err(format!("the list {path} holds no rows: {text}")));
    };
    let mut rows = Vec::new();
    for row in objects_in(&listed) {
        let Some(book) = value_after(&row, "id") else {
            return Ok(Err(format!("a row of the list {path} names no id: {row}")));
        };
        let grade = value_after(&row, "fields").and_then(|fields| value_after(&fields, "grade"));
        rows.push((book.trim_matches('"').to_owned(), grade));
    }
    Ok(Ok((rows, front::number(&answer, "count"))))
}

/// This version deployed, under this key, and answered with its bundle's hash: the position of its control log it went
/// through at.
fn deployed(
    run: &mut Run,
    person: &Signer,
    (bundles, key): (&str, &str),
    (written, hash): (&str, &str),
) -> Result<u64, Failure> {
    let answer = to_an_end(run, person, ("POST", bundles, key), written)?;
    let its = |answer: &&ApiAnswer| front::done(answer) && front::said(answer, "bundle").as_deref() == Some(hash);
    match answer
        .as_ref()
        .filter(its)
        .map(|answer| front::number(answer, "position"))
    {
        Some(Some(position)) => Ok(position),
        Some(None) => Err(failed(run, format!("the version {key}'s deploy names no position"))),
        None => Err(failed(
            run,
            format!("the version {key} was not deployed: {}", told(answer.as_ref())),
        )),
    }
}

/// The app's status, read by the platform a lease apart, says it is adopted through this deploy's position
/// (`adopted_through`, S-CLUSTER-07), as the storm's install path waits for a deploy to be served before its people use
/// it: the first read is of the status as it is, and each after it waits on the status's change from the version last
/// read (`?after=`, S-WORK-04). Read `ROUNDS` times under the faults and `ROUNDS` more once quiet.
fn adopted(run: &mut Run, platform: &Signer, (id, key): (&str, &str), position: u64) -> Result<(), Failure> {
    let (mut last, mut version): (Option<ApiAnswer>, Option<String>) = (None, None);
    for round in 0..2 * ROUNDS {
        if round == ROUNDS {
            run.sim.quiet(&mut run.judge)?;
        }
        let status = match &version {
            Some(version) => format!("/status/{id}?after={version}"),
            None => format!("/status/{id}"),
        };
        let answer = once(run, platform, ("GET", &status, ""), "", round)?;
        if answer
            .as_ref()
            .filter(|answer| front::done(answer))
            .and_then(|answer| front::number(answer, "adopted_through"))
            .is_some_and(|through| through >= position)
        {
            return Ok(());
        }
        if let Some(read) = answer.as_ref().filter(|answer| front::done(answer)) {
            version = front::said(read, "version").or(version);
        }
        last = answer.or(last);
    }
    Err(failed(
        run,
        format!(
            "the app's status never said the version {key} adopted through its deploy's position {position}, read \
             {ROUNDS} times under the faults and {ROUNDS} once quiet: {}",
            told(last.as_ref())
        ),
    ))
}

fn told(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || format!("told no end at any front, asked {ASKS} times under the faults and {ASKS} once quiet"),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

/// The first answer that is no 503 and is not under way, asked `ASKS` times under the faults and `ASKS` more once
/// quiet.
fn to_an_end(
    run: &mut Run,
    signer: &Signer,
    ask: (&str, &str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    for at in 0..2 * ASKS {
        if at == ASKS {
            run.sim.quiet(&mut run.judge)?;
        }
        let answer = once(run, signer, ask, body, at)?;
        if let Some(answer) = answer.filter(|answer| !front::unavailable(answer) && !front::under_way(answer)) {
            return Ok(Some(answer));
        }
    }
    Ok(None)
}

/// One ask of this request at any front, signed as `signer` at each try, after a lease of the run if it is not the
/// first.
pub(super) fn once(
    run: &mut Run,
    (issuer, audience, subject): &Signer,
    (method, path, key): (&str, &str, &str),
    body: &str,
    at: usize,
) -> Result<Option<ApiAnswer>, Failure> {
    if at > 0 {
        let (every, lease_ms) = (run.swarm.nodes.clone(), run.sim.lease_ms());
        run.sim.pass(lease_ms, &every, &mut run.judge)?;
    }
    let (issuer, audience, subject) = (issuer.clone(), audience.clone(), subject.clone());
    let (method, path, key, body) = (method.to_owned(), path.to_owned(), key.to_owned(), body.to_owned());
    let signed = move |now_ms: u64| {
        let credential = issuer.signed(&Claims::of(&audience, &subject, now_ms));
        if method == "GET" {
            front::get(&path, Some(&credential))
        } else {
            front::post(&path, &key, Some(&credential), &body)
        }
    };
    run.at_a_front(To::Any, None, Box::new(signed))
}
