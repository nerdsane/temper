//! A file brought in from another system keeps that system's times and its bytes, and both come in by one move
//! (S-READ-08, S-EVOLVE-05). SPEC S-READ-08: a file's bytes enter "only through the generated upload route of a blob
//! field, in the shape `PUT /tdata/<Set>('<id>')/$value` ... and runs that action as one move with them as
//! server-derived input". S-EVOLVE-05: an import "is the one action that may carry the record's first and last move
//! times ... Its record is created at its first move and written at its last". A record keeps its last move time as its
//! `updated` stamp, and every later move writes the commit time there, so a file imported by one move and given its
//! bytes by a second loses the time it last moved in the system it came from (task t-v2-blobs, focus's ruling Q1 in
//! a Forum post: "an Imported first move takes the stored bytes plus its JSON input").
//!
//! The app is the filer (scenarios/suite/apps/filer.qnt) with one more move on its doc, as apps' filer_bringing_in
//! makes it: `bring_in`, an import that
//! takes the doc's file as stored bytes beside the times its input carries. A doc then has two moves that take stored
//! bytes, so its upload route is asked which one it runs (`X-Temper-Action`), and the import's times come with the
//! bytes as the move's input (`X-Temper-Input`, the input's JSON in base64url, as the head carries it before any byte of
//! the body).
//!
//! The run installs the storm's apps and this filer through the front with the seed's faults held, and the faults then
//! begin. Under the faults, the tenant's first person brings in `DOCS` docs, each by one PUT of seeded bytes to its
//! record's `$value` naming `bring_in` and carrying the doc's times, under its own key, sent again under that key while
//! it is not answered. What it holds the run to, as callers at the fronts see it:
//! - a bring-in is answered done (200), or unavailable (503) or not at all under the faults, and nothing else;
//! - once the faults have ended (`Sim::quiet`), a bring-in no try of which was answered is done when sent again under
//!   its key;
//! - then the first doc's key sent again with the same bytes and other times is a typed conflict (409): a key names one
//!   request, and the request is the action, its input and the bytes;
//! - from every node up, each doc's record names the SHA-256 and the length of the bytes that went up, its `created`
//!   is the input's `first_at` and its `updated` the input's `last_at`, and its `$value` reads back byte for byte what
//!   went up.
//!
//! check = "a_file_brought_in_keeps_its_times_and_bytes_by_one_move"
//! covers = ["S-READ-08"]
//! route = "dst"

use super::upload::{AppAt, app_at, failed, person, read_as, said, seeded, value_path};
use crate::Ending;
use crate::client::To;
use crate::suite::apps;
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::Run;
use temper_api::ApiAnswer;
use temper_ir::hash::sha256;
use temper_ir::json::{BASE64_URL, base64_in};
use temper_sim::{Failure, Schedule};

/// The filer's record type whose file reads back to every person.
const DOC: &str = "Doc";
/// The import this scenario adds to the doc, and the doc's own upload, both taking its file as stored bytes.
const BRING_IN: &str = "bring_in";
/// How many docs the person brings in.
const DOCS: usize = 4;
/// How many times a caller sends its request again under the same key while no try of it is answered.
const ATTEMPTS: usize = 6;
/// A doc's times in the system it came from, in ms: its first move, when it entered its status, and its last move, each
/// `APART` after the doc before it, all before the run's first commit.
const FIRST_AT: u64 = 1_000;
const ENTERED_AFTER_FIRST: u64 = 2_000;
const LAST_AFTER_FIRST: u64 = 4_000;
const APART: u64 = 10_000;
/// The headers an upload names its action and carries its move's input in.
const ACTION_HEADER: &str = "X-Temper-Action";
const INPUT_HEADER: &str = "X-Temper-Input";

/// A doc brought in: its record's id, its path, its key, its bytes and its times.
struct BringIn {
    id: String,
    path: String,
    key: String,
    bytes: String,
    first: u64,
    last: u64,
    entered: u64,
}

impl BringIn {
    /// The import's input, its times, as the input header carries it.
    fn input(&self, first: u64) -> String {
        let json = format!(
            r#"{{"first_at":{first},"last_at":{},"entered_at":{}}}"#,
            self.last, self.entered
        );
        base64_in(json.as_bytes(), BASE64_URL)
    }
}

pub fn a_file_brought_in_keeps_its_times_and_bytes_by_one_move(seed: u64) -> Ending {
    let mut run = match apps::filer_bringing_in()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|filer| Run::start_set_up_before_the_faults(seed, vec![("filer", filer)]))
    {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = brought_in(&mut run);
    run.ended(judged.err())
}

fn brought_in(run: &mut Run) -> Result<(), Failure> {
    let filer = run.more.first().copied().flatten().and_then(|place| app_at(run, place));
    let Some(filer) = filer else {
        return Err(failed(
            run,
            "nothing tested: the first tenant has no filer installed through the front".to_owned(),
        ));
    };
    let seed = run.swarm.seed;
    let mut bytes = Schedule::stream(seed, "brought-in bytes");
    let docs: Vec<BringIn> = (0..DOCS)
        .map(|at| {
            let id = format!("i-{seed}-{at}");
            let first = FIRST_AT + APART * u64::try_from(at).unwrap_or(0);
            BringIn {
                path: value_path(&filer.app, DOC, &id),
                key: format!("{id}-in"),
                bytes: seeded(&mut bytes),
                first,
                last: first + LAST_AFTER_FIRST,
                entered: first + ENTERED_AFTER_FIRST,
                id,
            }
        })
        .collect();
    let mut unanswered = vec![];
    let mut done = 0;
    for doc in &docs {
        let answer = sent(run, &filer, doc, doc.first)?;
        if answer.as_ref().is_some_and(front::done) {
            done += 1;
        } else if answer.as_ref().is_none_or(front::unavailable) {
            unanswered.push(doc);
        } else {
            return Err(failed(
                run,
                format!(
                    "under the faults, the bring-in of {} (PUT {} naming {BRING_IN}, with its times) was answered {}",
                    doc.id,
                    doc.path,
                    said(answer.as_ref())
                ),
            ));
        }
    }
    eprintln!("bring-ins done under the faults: {done} of {DOCS}");
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    for doc in unanswered {
        let answer = sent(run, &filer, doc, doc.first)?;
        if !answer.as_ref().is_some_and(front::done) {
            return Err(failed(
                run,
                format!(
                    "once quiet, the bring-in of {} the faults left unanswered, sent again under its key, was answered {}",
                    doc.id,
                    said(answer.as_ref())
                ),
            ));
        }
    }
    // The first doc's key again, with its bytes and other times: a key names one request, its input included.
    let first = &docs[0];
    let again = sent(run, &filer, first, first.first + 1)?;
    if !again.as_ref().is_some_and(|answer| answer.status == 409) {
        return Err(failed(
            run,
            format!(
                "the bring-in of {} sent again under its key {} with the same bytes and another first_at was answered {}",
                first.id,
                first.key,
                said(again.as_ref())
            ),
        ));
    }
    run.drain()?;
    let nodes: Vec<u64> = run.swarm.nodes.clone();
    for node in nodes {
        for doc in &docs {
            holds(run, &filer, node, doc)?;
        }
    }
    Ok(())
}

/// A doc's record, read from this node, names the hash and length of the bytes that went up and holds the times its
/// import carried, and its file reads back as it went up.
fn holds(run: &mut Run, at: &AppAt, node: u64, doc: &BringIn) -> Result<(), Failure> {
    let record = format!("/apps/{}/tdata/{DOC}('{}')", at.app, doc.id);
    let answer = read_as(run, &person(at, 0), node, &record)?;
    let hash = sha256(doc.bytes.as_bytes()).hex();
    let held = answer.as_ref().is_some_and(|answer| {
        front::done(answer)
            && front::said(answer, "hash").as_deref() == Some(hash.as_str())
            && front::number(answer, "size") == u64::try_from(doc.bytes.len()).ok()
            && front::number(answer, "created") == Some(doc.first)
            && front::number(answer, "updated") == Some(doc.last)
    });
    if !held {
        return Err(failed(
            run,
            format!(
                "node {node} answered GET {record} {}, where its file's SHA-256 is {hash}, its size {}, and it came in \
                 with first move {} and last move {}",
                said(answer.as_ref()),
                doc.bytes.len(),
                doc.first,
                doc.last
            ),
        ));
    }
    let answer = read_as(run, &person(at, 0), node, &doc.path)?;
    if !answer
        .as_ref()
        .is_some_and(|answer| front::done(answer) && answer.body == doc.bytes.as_bytes())
    {
        return Err(failed(
            run,
            format!(
                "node {node} answered GET {} with {}, where {} bytes went up",
                doc.path,
                said(answer.as_ref()),
                doc.bytes.len()
            ),
        ));
    }
    Ok(())
}

/// A bring-in by the tenant's first person at whichever front its tries reach, under the doc's key, with `first` as its
/// first_at, sent again under the key while no try is answered: its last answer.
fn sent(run: &mut Run, at: &AppAt, doc: &BringIn, first: u64) -> Result<Option<ApiAnswer>, Failure> {
    let (issuer, audience, subject) = person(at, 0);
    let mut last = None;
    for _ in 0..ATTEMPTS {
        let (path, key, body, input) = (doc.path.clone(), doc.key.clone(), doc.bytes.clone(), doc.input(first));
        let (issuer, audience, subject) = (issuer.clone(), audience.clone(), subject.clone());
        let request = Box::new(move |now_ms: u64| {
            let credential = issuer.signed(&Claims::of(&audience, &subject, now_ms));
            let mut request = front::request("PUT", &path, &key, Some(&credential), &body);
            request.headers.push((ACTION_HEADER.to_owned(), BRING_IN.to_owned()));
            request.headers.push((INPUT_HEADER.to_owned(), input.clone()));
            request
        });
        last = run.at_a_front(To::Any, None, request)?;
        if last.as_ref().is_some_and(|answer| !front::unavailable(answer)) {
            break;
        }
    }
    Ok(last)
}
