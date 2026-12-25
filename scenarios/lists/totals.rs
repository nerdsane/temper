//! A list's total counts exactly the records a single read of each returns its caller (S-READ-02, S-READ-04), however
//! the list orders them. Until t-v2-list-decides-per-record, where no read statement of a type had a condition, a list
//! decided through the authorizer only the records it showed, and counted each record past its page by the field names the
//! authorizer had shown of the first one it decided. But what a statement with no condition lets a caller read turns on the
//! fields a record holds, so a record missing a field a later version added was counted by another record's decision:
//! one the authorizer refuses the caller was counted, and one it lets through was not.
//!
//! The run's first tenant installs the suite's apps through the front with the seed's faults held, and the faults then
//! begin (`Run::start_set_up_before_the_faults`, decision 207). Its person makes the shelves (apps/shelves.qnt),
//! deploys their first version, puts two books, `b` and `m`, and lists the books until both are listed. It deploys the
//! shelves with worth (`apps::shelves_worth`), where a book gains `worth`, with no initial value, and a person may read
//! a book's worth alone, and puts two more, `c` and `z`, each worth `WORTH`. A book put before holds no worth, so the
//! authorizer lets the person read none of it.
//!
//! Within `ROUNDS` rounds under the faults and `ROUNDS` more once quiet, each a lease apart, it holds the run to:
//! - a single read of `b` or `m` is refused, and one of `c` or `z` shows its worth;
//! - the list one book a page, ordered by id, holds `c`; ordered by id descending, it holds `z`; and each says a total
//!   of two.
//!
//! Before the fix, the first list decided `b` refused and counted no book past its page, a total of one; the second
//! decided `z` and counted `m`, `c` and `b` by the worth it showed of `z`, a total of four.
//!
//! check = "a_total_counts_what_single_reads_return"
//! covers = ["S-READ-02"]
//! route = "dst"

use temper_sim::Failure;

use super::new_fields::{Book, Signer, books_of, list, listed_under_the_first, made, once, put, served};
use super::{failure_of as failed, value_after};
use crate::Ending;
use crate::suite::apps;
use crate::suite::front;
use crate::suite::storm::Run;

/// How many rounds the books are read while the list catches up: so many under the faults, and so many again once the
/// run is quiet.
const ROUNDS: usize = 16;
/// The score, and so the worth, of each book put under the shelves with worth.
const WORTH: u64 = 5;
/// The books put under the first version and those put under the shelves with worth, by id: in id order, one the authorizer
/// refuses the person comes first, and in its reverse one it lets through does.
const BOOKS: [(&str, &str); 4] = [("b", "first"), ("m", "first"), ("c", "second"), ("z", "second")];

pub fn a_total_counts_what_single_reads_return(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = counted(&mut run).err();
    run.ended(failure)
}

fn counted(run: &mut Run) -> Result<(), Failure> {
    let first = apps::shelves().map_err(|why| failed(run, why))?;
    let worth = apps::shelves_worth().map_err(|why| failed(run, why))?;
    let shelves = made(run, &[&first, &worth])?;
    let (person, id) = (&shelves.person, shelves.id.as_str());
    let books = books_of(&BOOKS);

    served(run, &shelves, ("shelves", &first))?;
    for book in books.iter().filter(|book| book.part == "first") {
        put(run, person, id, book, 3)?;
    }
    listed_under_the_first(run, person, id, &books)?;

    served(run, &shelves, ("shelves-worth", &worth))?;
    for book in books.iter().filter(|book| book.part == "second") {
        put(run, person, id, book, WORTH)?;
    }
    let mut last = String::new();
    for round in 0..2 * ROUNDS {
        if round == ROUNDS {
            run.sim.quiet(&mut run.judge)?;
        }
        match round_of(run, person, id, &books, round)? {
            Ok(()) => return Ok(()),
            Err(why) => last = why,
        }
    }
    Err(failed(
        run,
        format!(
            "read {ROUNDS} rounds under the faults and {ROUNDS} once quiet, a list's total never counted exactly the \
             books single reads return (S-READ-02): {last}"
        ),
    ))
}

/// One round: what failed first, or nothing.
fn round_of(
    run: &mut Run,
    person: &Signer,
    id: &str,
    books: &[Book],
    round: usize,
) -> Result<Result<(), String>, Failure> {
    for (at, book) in books.iter().enumerate() {
        let path = format!("/apps/{id}/tdata/Book('{}')", book.id);
        let Some(answer) = once(run, person, ("GET", &path, ""), "", if at == 0 { round } else { 0 })? else {
            return Ok(Err(format!("the single read of {} was not answered", book.id)));
        };
        let text = String::from_utf8_lossy(&answer.body).into_owned();
        if front::unavailable(&answer) || front::under_way(&answer) {
            return Ok(Err(format!(
                "the single read of {} answered {}: {text}",
                book.id, answer.status
            )));
        }
        let shown =
            front::done(&answer).then(|| value_after(&text, "fields").and_then(|fields| value_after(&fields, "worth")));
        let wanted = (book.part == "second").then(|| Some(WORTH.to_string()));
        if shown != wanted {
            return Ok(Err(format!(
                "the single read of {} shows worth {shown:?}, where the shelves with worth give {wanted:?} (none: \
                 refused): {text}",
                book.id
            )));
        }
    }
    for (way, first) in [("id", "c"), ("id%20desc", "z")] {
        let path = format!("/apps/{id}/tdata/Book?$orderby={way}&$top=1&$count=true");
        let (rows, count) = match list(run, person, &path, 0)? {
            Ok(page) => page,
            Err(why) => return Ok(Err(why)),
        };
        let ids: Vec<&str> = rows.iter().map(|(listed, _)| listed.as_str()).collect();
        if ids != [first] || count != Some(2) {
            return Ok(Err(format!(
                "the list {path} holds {ids:?} with total {count:?}, where single reads return c and z: [{first:?}] \
                 with total 2"
            )));
        }
    }
    Ok(Ok(()))
}
