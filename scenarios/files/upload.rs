//! A file's bytes go in through one upload route and read back as they went in (S-READ-08). SPEC: "a file's bytes
//! enter only through the generated upload route of a blob field, in the shape `PUT /tdata/<Set>('<id>')/$value`, with
//! an idempotency key ... computes their hash and size itself, and runs that action as one move with them as
//! server-derived input (S-IR-06), so a caller's claimed hash or content type is never used, bytes count for nothing
//! until a committed move names them". Until this unit both `$value` routes answered `not_served_yet` (docs/NOT-WIRED.md),
//! and admission refused every app with a stored-bytes move, the filer among them: its explorer handed no stored bytes, so
//! no such move was ever enabled.
//!
//! The run installs the storm's apps and the filer (scenarios/suite/apps/filer.qnt) through the front with the seed's
//! faults held, and the faults then begin. Under the faults, the first tenant's first person files `DOCS` docs, each by
//! uploading seeded bytes to its record's `$value` under its own key, sent again under that key while it is not
//! answered; and files one note the same way, whose file no statement lets anyone read. What it holds the run to, as
//! callers at the fronts see it:
//! - an upload is answered done (200), or unavailable (503) or not at all under the faults, and nothing else;
//! - once the faults have ended (`Sim::quiet`), an upload no try of which was answered is done when sent again under its
//!   key, as the suite's liveness-after-quiet judge has it (Sesh and Rita, 22 Nov 16:55Z, Forum a Forum post);
//! - then the first doc's key sent again with other bytes is a typed conflict (409), since a key names one request: its
//!   digest covers the action and the bytes' hash and size. It is sent only once the first doc's upload is done, since
//!   under its key whichever of the two commits first is the request the key names;
//! - from every node up, each doc's `$value` reads back (200) byte for byte what went up, and its record names the
//!   SHA-256 and the length of those bytes, which the kernel computed itself;
//! - from every node up, the note's `$value` is refused (403) and holds none of its bytes: a read of a file goes
//!   through the one read authorizer, field by field.
//!
//! Why the reads run with no faults: "reads back from every node" is a liveness claim, which holds once each node can
//! reach the bucket; with faults on, a read can legitimately answer 503. The uploads, the moves whose safety is judged
//! here, ran under the faults.
//!
//! check = "a_file_reads_back_as_it_went_in"
//! covers = ["S-READ-08"]
//! route = "dst"

use crate::Ending;
use crate::client::To;
use crate::suite::apps::{self, Place};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Made, Run, person_of};
use temper_api::ApiAnswer;
use temper_ir::hash::sha256;
use temper_sim::{Failure, Schedule};

/// The filer's record types: a doc's file reads back to every person, a note's to none.
const DOC: &str = "Doc";
const NOTE: &str = "Note";
/// How many docs the person files.
const DOCS: usize = 4;
/// How many times a caller sends its request again under the same key while no try of it is answered.
const ATTEMPTS: usize = 6;
/// The most bytes a seeded file holds: under the filer's budget of 64 KiB for each field, so a refusal for size judges
/// nothing here.
const MOST_BYTES: usize = 4096;

/// One app of the first tenant, as the API named it, and who signs its people in.
pub(super) struct AppAt {
    pub(super) app: String,
    pub(super) made: Made,
}

/// Who signs a request: an issuer, the audience and the subject it names.
pub(super) type Signer = (Issuer, String, String);

/// An upload: its record's id, its path, its key and its bytes.
struct Upload {
    id: String,
    path: String,
    key: String,
    bytes: String,
}

pub fn a_file_reads_back_as_it_went_in(seed: u64) -> Ending {
    let mut run = match apps::filer()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|filer| Run::start_set_up_before_the_faults(seed, vec![("filer", filer)]))
    {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = read_back(&mut run);
    run.ended(judged.err())
}

fn read_back(run: &mut Run) -> Result<(), Failure> {
    let filer = run.more.first().copied().flatten().and_then(|place| app_at(run, place));
    let Some(filer) = filer else {
        return Err(failed(
            run,
            "nothing tested: the first tenant has no filer installed through the front".to_owned(),
        ));
    };
    let seed = run.swarm.seed;
    let mut bytes = Schedule::stream(seed, "upload bytes");
    let mut upload = |set: &str, at: usize| {
        let id = format!("u{}-{seed}-{at}", set[..1].to_ascii_lowercase());
        Upload {
            path: value_path(&filer.app, set, &id),
            key: format!("{id}-up"),
            bytes: seeded(&mut bytes),
            id,
        }
    };
    let docs: Vec<Upload> = (0..DOCS).map(|at| upload(DOC, at)).collect();
    let note = upload(NOTE, 0);
    let other = seeded(&mut bytes);
    let mut unanswered = vec![];
    let mut done = 0;
    for up in docs.iter().chain([&note]) {
        let answer = told(run, &filer, ("PUT", &up.path), &up.key, &up.bytes)?;
        if answer.as_ref().is_some_and(front::done) {
            done += 1;
        } else if answer.as_ref().is_none_or(front::unavailable) {
            unanswered.push(up);
        } else {
            return Err(failed(
                run,
                format!(
                    "under the faults, the upload of {} (PUT {}) was answered {}",
                    up.id,
                    up.path,
                    said(answer.as_ref())
                ),
            ));
        }
    }
    eprintln!("uploads done under the faults: {done} of {}", DOCS + 1);
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    for up in unanswered {
        let answer = told(run, &filer, ("PUT", &up.path), &up.key, &up.bytes)?;
        if !answer.as_ref().is_some_and(front::done) {
            return Err(failed(
                run,
                format!(
                    "once quiet, the upload of {} the faults left unanswered, sent again under its key, was answered {}",
                    up.id,
                    said(answer.as_ref())
                ),
            ));
        }
    }
    // The first doc's key again, with other bytes: a key names one request.
    let first = &docs[0];
    let again = told(run, &filer, ("PUT", &first.path), &first.key, &other)?;
    if !again.as_ref().is_some_and(|answer| answer.status == 409) {
        return Err(failed(
            run,
            format!(
                "the upload of {} sent again under its key {} with other bytes was answered {}",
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
            reads_back(run, &filer, node, doc)?;
        }
        let answer = read_at(run, &filer, node, &note.path)?;
        let leaked = answer
            .as_ref()
            .is_some_and(|answer| String::from_utf8_lossy(&answer.body).contains(&note.bytes));
        if !answer.as_ref().is_some_and(|answer| answer.status == 403) || leaked {
            return Err(failed(
                run,
                format!(
                    "node {node} answered GET {} of a note no statement lets anyone read {}",
                    note.path,
                    said(answer.as_ref())
                ),
            ));
        }
    }
    Ok(())
}

/// A doc's bytes read back from this node as they went up, under the record's position as their ETag, which an
/// upload's If-Match names, and its record names their hash and length.
fn reads_back(run: &mut Run, at: &AppAt, node: u64, doc: &Upload) -> Result<(), Failure> {
    let answer = read_at(run, at, node, &doc.path)?;
    let etag = answer.as_ref().and_then(|answer| {
        let mut tags = answer
            .headers
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case("etag"));
        tags.next().map(|(_, tag)| tag.clone())
    });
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
    let record = format!("/apps/{}/tdata/{DOC}('{}')", at.app, doc.id);
    let answer = read_at(run, at, node, &record)?;
    let hash = sha256(doc.bytes.as_bytes()).hex();
    let names = answer.as_ref().is_some_and(|answer| {
        front::done(answer)
            && front::said(answer, "hash").as_deref() == Some(hash.as_str())
            && front::number(answer, "size") == u64::try_from(doc.bytes.len()).ok()
    });
    if !names {
        return Err(failed(
            run,
            format!(
                "node {node} answered GET {record} {}, where its file's SHA-256 is {hash} and its size {}",
                said(answer.as_ref()),
                doc.bytes.len()
            ),
        ));
    }
    let position = answer.as_ref().and_then(|answer| front::number(answer, "position"));
    if etag.is_none() || etag != position.map(|position| format!("\"{position}\"")) {
        return Err(failed(
            run,
            format!(
                "node {node} answered GET {} under the ETag {etag:?}, where its record is at position {position:?}",
                doc.path
            ),
        ));
    }
    Ok(())
}

/// A record's file as its upload route names it.
pub(super) fn value_path(app: &str, set: &str, id: &str) -> String {
    format!("/apps/{app}/tdata/{set}('{id}')/$value")
}

/// Seeded bytes: printable letters, of a seeded length up to `MOST_BYTES`, so a body carries them as sent.
pub(super) fn seeded(stream: &mut Schedule) -> String {
    let length = 1 + stream.choose(MOST_BYTES);
    (0..length)
        .map(|_| char::from(b'a' + u8::try_from(stream.choose(26)).unwrap_or(0)))
        .collect()
}

pub(super) fn app_at(run: &Run, place: Place) -> Option<AppAt> {
    let hex = |id: &str| u128::from_str_radix(id, 16).ok();
    let made = run.made.iter().find(|made| hex(&made.tenant) == Some(place.tenant))?;
    let app = made.apps.iter().find(|(_, id)| hex(id) == Some(place.app))?;
    Some(AppAt {
        app: app.1.clone(),
        made: made.clone(),
    })
}

/// A request by the tenant's first person at whichever front its tries reach, under this key, sent again under it while
/// no try is answered: its last answer.
fn told(
    run: &mut Run,
    at: &AppAt,
    (method, path): (&str, &str),
    key: &str,
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    told_as(run, &person(at, 0), (method, path), key, body)
}

/// The tenant's person at this place, as its issuer signs them in.
pub(super) fn person(at: &AppAt, person: usize) -> Signer {
    (
        at.made.issuer.clone(),
        AUDIENCE.to_owned(),
        person_of(person, &at.made.tenant),
    )
}

/// A request signed by this signer at whichever front its tries reach, under this key, sent again under it while no try
/// is answered: its last answer.
pub(super) fn told_as(
    run: &mut Run,
    signer: &Signer,
    (method, path): (&str, &str),
    key: &str,
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    let mut last = None;
    for _ in 0..ATTEMPTS {
        let (method, path, key, body, (issuer, audience, subject)) = (
            method.to_owned(),
            path.to_owned(),
            key.to_owned(),
            body.to_owned(),
            signer.clone(),
        );
        let request = Box::new(move |now_ms: u64| {
            let credential = issuer.signed(&Claims::of(&audience, &subject, now_ms));
            front::request(&method, &path, &key, Some(&credential), &body)
        });
        last = run.at_a_front(To::Any, None, request)?;
        if last.as_ref().is_some_and(|answer| !front::unavailable(answer)) {
            break;
        }
    }
    Ok(last)
}

/// A read by the tenant's first person, its first try at this node.
fn read_at(run: &mut Run, at: &AppAt, node: u64, path: &str) -> Result<Option<ApiAnswer>, Failure> {
    read_as(run, &person(at, 0), node, path)
}

/// A read signed by this signer, its first try at this node.
pub(super) fn read_as(run: &mut Run, signer: &Signer, node: u64, path: &str) -> Result<Option<ApiAnswer>, Failure> {
    let ((issuer, audience, subject), path) = (signer.clone(), path.to_owned());
    let request = Box::new(move |now_ms: u64| {
        let credential = issuer.signed(&Claims::of(&audience, &subject, now_ms));
        front::get(&path, Some(&credential))
    });
    run.at_a_front(To::Prefer(node), None, request)
}

pub(super) fn said(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "nothing".to_owned(),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

pub(super) fn failed(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.swarm.seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}
