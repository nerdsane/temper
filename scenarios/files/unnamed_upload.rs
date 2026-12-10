//! An unnamed upload picks the one non-import stored-bytes move of its record type, skipping `Sources::Imported`
//! (S-READ-08, task t-v2-unnamed-upload-skips-imported, v2-kernel's ruling in a Forum post). A migrated
//! app's file type holds both its normal upload (`attach`, `FirstMove`) and its migration import (`bring_in`,
//! `Sources::Imported`), both taking stored bytes. Before this fix, `upload_of` saw two stored-bytes actions and
//! refused every unnamed `PUT /tdata/<Set>('<id>')/$value` with `400 upload_action_unnamed`, breaking normal uploads
//! on every migrated app with files. With the fix, an unnamed upload chooses among stored-bytes moves whose source is
//! not `Sources::Imported` (one runs, none is `404 no_upload_route`, several is `400 upload_action_unnamed`), while a
//! named upload (`X-Temper-Action`) still reaches any stored-bytes move, an import included.
//!
//! The app is `apps::filer_bringing_in()`, whose `Doc` carries both `attach` (`FirstMove`) and `bring_in` (`Imported`),
//! each taking `file: Blob` as stored bytes. The run installs the storm's apps and this filer through the front with
//! the seed's faults held, and the faults then begin. Under the faults, the tenant's first person uploads `DOCS` docs
//! with unnamed PUTs to `Doc('<id>')/$value` (no `X-Temper-Action`, no `X-Temper-Input`), and brings in one doc with a
//! named PUT (`X-Temper-Action: bring_in` and `X-Temper-Input` carrying its times), each under its own idempotency key
//! retried while unanswered or 503. What it holds the run to, as callers at the fronts see it:
//! - under the faults, each unnamed upload and the named bring-in is answered done (200), unavailable (503), or not at
//!   all, never `400 upload_action_unnamed` or `404 no_upload_route`;
//! - once the faults end (`Sim::quiet`), any request the faults left unanswered is done when sent again under its key;
//! - from every node up, each unnamed-uploaded doc's record names the SHA-256 and length of its bytes with status
//!   `Filed` and a normal commit timestamp (`created == updated`, past the import times), and its `$value` reads back
//!   byte for byte;
//! - from every node up, the named `bring_in` doc keeps its import times (`created == FIRST_AT`, `updated == LAST_AT`),
//!   names its bytes' hash and size, and reads back byte for byte.
//!
//! check = "an_unnamed_upload_skips_import"
//! covers = ["S-READ-08"]
//! route = "dst"

use super::upload::{AppAt, app_at, failed, person, read_as, said, seeded, told_as, value_path};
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

/// The filer's record type whose file reads back to every person, carrying both `attach` and `bring_in`.
const DOC: &str = "Doc";
/// The import action on `Doc`, still reachable by `X-Temper-Action`.
const BRING_IN: &str = "bring_in";
/// How many docs the person uploads without naming an action.
const DOCS: usize = 4;
/// How many times a caller sends a request again under the same key while no try of it is answered.
const ATTEMPTS: usize = 6;
/// The named import's times in ms, all before the run's first commit.
const FIRST_AT: u64 = 1_000;
const ENTERED_AT: u64 = 3_000;
const LAST_AT: u64 = 5_000;
/// The headers a named import upload carries.
const ACTION_HEADER: &str = "X-Temper-Action";
const INPUT_HEADER: &str = "X-Temper-Input";

/// One doc uploaded without naming an action.
struct UnnamedDoc {
    id: String,
    path: String,
    key: String,
    bytes: String,
}

pub fn an_unnamed_upload_skips_import(seed: u64) -> Ending {
    let mut run = match apps::filer_bringing_in()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|filer| Run::start_set_up_before_the_faults(seed, vec![("filer", filer)]))
    {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = uploaded_without_name(&mut run);
    run.ended(judged.err())
}

fn uploaded_without_name(run: &mut Run) -> Result<(), Failure> {
    let filer = run.more.first().copied().flatten().and_then(|place| app_at(run, place));
    let Some(filer) = filer else {
        return Err(failed(
            run,
            "nothing tested: the first tenant has no filer installed through the front".to_owned(),
        ));
    };
    let seed = run.swarm.seed;
    let mut stream = Schedule::stream(seed, "unnamed upload bytes");
    let docs: Vec<UnnamedDoc> = (0..DOCS)
        .map(|at| {
            let id = format!("u-{seed}-{at}");
            UnnamedDoc {
                path: value_path(&filer.app, DOC, &id),
                key: format!("{id}-attach"),
                bytes: seeded(&mut stream),
                id,
            }
        })
        .collect();
    let brought = UnnamedDoc {
        id: format!("bi-{seed}"),
        path: value_path(&filer.app, DOC, &format!("bi-{seed}")),
        key: format!("bi-{seed}-in"),
        bytes: seeded(&mut stream),
    };
    let caller = person(&filer, 0);
    let mut unanswered = vec![];
    let mut done = 0usize;
    for doc in &docs {
        let answer = told_as(run, &caller, ("PUT", &doc.path), &doc.key, &doc.bytes)?;
        if answer.as_ref().is_some_and(front::done) {
            done = done.saturating_add(1);
        } else if answer.as_ref().is_none_or(front::unavailable) {
            unanswered.push(doc);
        } else {
            return Err(failed(
                run,
                format!(
                    "under the faults, the unnamed upload of {} (PUT {}) was answered {}",
                    doc.id,
                    doc.path,
                    said(answer.as_ref())
                ),
            ));
        }
    }
    let brought_answer = send_named_bring_in(run, &filer, &brought)?;
    let brought_unanswered = if brought_answer.as_ref().is_some_and(front::done) {
        false
    } else if brought_answer.as_ref().is_none_or(front::unavailable) {
        true
    } else {
        return Err(failed(
            run,
            format!(
                "under the faults, the named bring-in of {} (PUT {} naming {BRING_IN}) was answered {}",
                brought.id,
                brought.path,
                said(brought_answer.as_ref())
            ),
        ));
    };
    eprintln!("unnamed uploads done under the faults: {done} of {DOCS}");
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    for doc in unanswered {
        let answer = told_as(run, &caller, ("PUT", &doc.path), &doc.key, &doc.bytes)?;
        if !answer.as_ref().is_some_and(front::done) {
            return Err(failed(
                run,
                format!(
                    "once quiet, the unnamed upload of {} the faults left unanswered, sent again under its key, was \
                     answered {}",
                    doc.id,
                    said(answer.as_ref())
                ),
            ));
        }
    }
    if brought_unanswered {
        let answer = send_named_bring_in(run, &filer, &brought)?;
        if !answer.as_ref().is_some_and(front::done) {
            return Err(failed(
                run,
                format!(
                    "once quiet, the named bring-in of {} the faults left unanswered, sent again under its key, was \
                     answered {}",
                    brought.id,
                    said(answer.as_ref())
                ),
            ));
        }
    }
    run.drain()?;
    let nodes: Vec<u64> = run.swarm.nodes.clone();
    for node in nodes {
        for doc in &docs {
            holds_attached(run, &filer, node, doc)?;
        }
        holds_brought_in(run, &filer, node, &brought)?;
    }
    Ok(())
}

/// A doc uploaded without naming an action ran `attach`: its record is `Filed`, holds the hash and length of its bytes
/// with a normal commit timestamp (`created == updated`, past the import's times), and its bytes read back verbatim.
fn holds_attached(run: &mut Run, at: &AppAt, node: u64, doc: &UnnamedDoc) -> Result<(), Failure> {
    let record = format!("/apps/{}/tdata/{DOC}('{}')", at.app, doc.id);
    let answer = read_as(run, &person(at, 0), node, &record)?;
    let hash = sha256(doc.bytes.as_bytes()).hex();
    let held = answer.as_ref().is_some_and(|answer| {
        let created = front::number(answer, "created");
        let updated = front::number(answer, "updated");
        front::done(answer)
            && front::said(answer, "status").as_deref() == Some("Filed")
            && front::said(answer, "hash").as_deref() == Some(hash.as_str())
            && front::number(answer, "size") == u64::try_from(doc.bytes.len()).ok()
            && created.is_some_and(|at| at > LAST_AT)
            && created == updated
    });
    if !held {
        return Err(failed(
            run,
            format!(
                "node {node} answered GET {record} {}, where unnamed upload should run attach with status Filed, \
                 SHA-256 {hash}, size {}, and created == updated > {LAST_AT}",
                said(answer.as_ref()),
                doc.bytes.len()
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

/// A doc uploaded naming `bring_in` still runs the import, keeping its synthetic times and bytes.
fn holds_brought_in(run: &mut Run, at: &AppAt, node: u64, doc: &UnnamedDoc) -> Result<(), Failure> {
    let record = format!("/apps/{}/tdata/{DOC}('{}')", at.app, doc.id);
    let answer = read_as(run, &person(at, 0), node, &record)?;
    let hash = sha256(doc.bytes.as_bytes()).hex();
    let held = answer.as_ref().is_some_and(|answer| {
        front::done(answer)
            && front::said(answer, "hash").as_deref() == Some(hash.as_str())
            && front::number(answer, "size") == u64::try_from(doc.bytes.len()).ok()
            && front::number(answer, "created") == Some(FIRST_AT)
            && front::number(answer, "updated") == Some(LAST_AT)
    });
    if !held {
        return Err(failed(
            run,
            format!(
                "node {node} answered GET {record} {}, where named bring_in should keep SHA-256 {hash}, size {}, \
                 created {FIRST_AT}, updated {LAST_AT}",
                said(answer.as_ref()),
                doc.bytes.len()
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

/// A named `bring_in` PUT with synthetic times, retried under its key while unanswered or 503.
fn send_named_bring_in(run: &mut Run, at: &AppAt, doc: &UnnamedDoc) -> Result<Option<ApiAnswer>, Failure> {
    let (issuer, audience, subject) = person(at, 0);
    let json = format!(r#"{{"first_at":{FIRST_AT},"last_at":{LAST_AT},"entered_at":{ENTERED_AT}}}"#);
    let input = base64_in(json.as_bytes(), BASE64_URL);
    let mut last = None;
    for _ in 0..ATTEMPTS {
        let (path, key, body, input) = (doc.path.clone(), doc.key.clone(), doc.bytes.clone(), input.clone());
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
