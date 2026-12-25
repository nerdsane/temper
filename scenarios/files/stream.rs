//! A blob upload streams past `REQUEST_BODY` up to its field's `BlobSizeLimit` (or `BLOB_SIZE_CEILING` when
//! undeclared), while non-blob requests stay capped at `REQUEST_BODY` and refused uploads write nothing to the store
//! (S-READ-08, task t-v2-blob-upload-streams).
//!
//! Runs under `Caps::Small` (`REQUEST_BODY = 64 KiB`, `BLOB_SIZE_CEILING = 78,125,000 B`) with `apps::large_filer()`:
//! - `Doc.file` declares NO `BlobSizeLimit` (uses default `BLOB_SIZE_CEILING`, as deployed
//!   apps do);
//! - `Note.file` declares explicit `BlobSizeLimit = 256 KiB` (4x `REQUEST_BODY.under(Caps::Small)`).
//!
//! Under the seed's faults, the first tenant's first person uploads `DOCS` 192 KiB docs (`3 * 64 KiB`, past
//! `REQUEST_BODY`) and one 192 KiB note, retrying unanswered/503 tries under the same key. Once quiet (`Sim::quiet`):
//! - any upload the faults left unanswered finishes when retried under its key;
//! - re-sending `docs[0]` with the same key and same 192 KiB bytes returns 200 with zero new store PUTs;
//! - re-sending `docs[0]` with the same key and different 192 KiB bytes returns 409 with zero store PUTs;
//! - re-sending `docs[0]` with a new key (already `Filed`, `WrongStatus`) returns 409 with zero store PUTs;
//! - uploading 256 KiB + 1 byte to `Note` (past its explicit `BlobSizeLimit`) returns 413 `file_past_its_budget` with
//!   zero store PUTs;
//! - sending a non-blob POST past `REQUEST_BODY.under(Caps::Small)` (`64 KiB + 1`) returns 400 `body_past_its_limit`;
//! - an unauthenticated 192 KiB `PUT /$value` returns 401 with zero store PUTs;
//! - a cross-tenant 192 KiB `PUT /$value` returns 404 (`no_such`) with zero store PUTs;
//! - a same-tenant policy-denied (non-owner agent) 192 KiB `PUT /$value` returns 403 with zero store PUTs;
//! - from every node up, every `Doc`'s `$value` reads back byte-for-byte with matching ETag and record SHA-256/size;
//! - the production loader admits a Quint bundle declaring `BlobSizeLimit = 12 MiB` (`> 4 MiB REQUEST_BODY`), and one
//!   declaring 1 GiB, past the 128 MiB ceiling that held a whole file in a node's memory to read it back.
//!
//! check = "a_large_file_streams_past_request_body"
//! covers = ["S-READ-08"]
//! route = "dst"

use super::upload::{AppAt, Signer, app_at, failed, person, read_as, said, told_as, value_path};
use crate::Ending;
use crate::client::To;
use crate::suite::apps;
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};
use temper_check::loader::{BundleFile, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::hash::sha256;
use temper_ir::limits::{Caps, DESTINATION_DEADLINE_CEILING, REQUEST_BODY};
use temper_sim::{Failure, Schedule};

/// The large filer's record types: `Doc` has no `BlobSizeLimit` (defaults to `BLOB_SIZE_CEILING`); `Note` has 256 KiB.
const DOC: &str = "Doc";
const NOTE: &str = "Note";
/// How many 192 KiB docs to upload under faults.
const DOCS: usize = 2;
/// Uploaded file size under `Caps::Small`: 192 KiB = 3x `REQUEST_BODY.under(Caps::Small)` (64 KiB), 3 chunks of 64 KiB.
const LARGE_BYTES: usize = 196_608;
/// `Note`'s declared `BlobSizeLimit` in `apps::large_filer()` (256 KiB).
const NOTE_BUDGET: usize = 262_144;
/// Seeded base block tiled across chunks so generating 192 KiB payloads stays fast and deterministic.
const SEED_BLOCK: usize = 1024;
/// Base filer Quint text for checking that admission accepts a 12 MiB `BlobSizeLimit` (> 4 MiB `REQUEST_BODY`).
const FILER_QNT: &str = include_str!("../suite/apps/filer.qnt");

struct BigUpload {
    id: String,
    path: String,
    key: String,
    bytes: String,
    hash: String,
}

pub fn a_large_file_streams_past_request_body(seed: u64) -> Ending {
    let mut run = match apps::large_filer()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|filer| Run::start_under_small_caps(seed, vec![("large_filer", filer)]))
    {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = stream_past_request_body(&mut run);
    run.ended(judged.err())
}

fn stream_past_request_body(run: &mut Run) -> Result<(), Failure> {
    let filer = run.more.first().copied().flatten().and_then(|place| app_at(run, place));
    let Some(filer) = filer else {
        return Err(failed(
            run,
            "nothing tested: the first tenant has no large_filer installed through the front".to_owned(),
        ));
    };
    let seed = run.swarm.seed;
    let mut rng = Schedule::stream(seed, "streamed upload bytes");
    let mut make_upload = |set: &str, at: usize| {
        let id = format!("s{}-{seed}-{at}", set[..1].to_ascii_lowercase());
        let bytes = seeded_sized(&mut rng, LARGE_BYTES);
        let hash = sha256(bytes.as_bytes()).hex();
        BigUpload {
            path: value_path(&filer.app, set, &id),
            key: format!("{id}-stream"),
            bytes,
            hash,
            id,
        }
    };
    let docs: Vec<BigUpload> = (0..DOCS).map(|at| make_upload(DOC, at)).collect();
    let note = make_upload(NOTE, 0);
    let other_bytes = seeded_sized(&mut rng, LARGE_BYTES);
    let other_hash = sha256(other_bytes.as_bytes()).hex();
    let wrong_status_bytes = seeded_sized(&mut rng, LARGE_BYTES);
    let wrong_status_hash = sha256(wrong_status_bytes.as_bytes()).hex();
    let oversize_bytes = seeded_sized(&mut rng, NOTE_BUDGET + 1);
    let oversize_hash = sha256(oversize_bytes.as_bytes()).hex();
    let unauth_bytes = seeded_sized(&mut rng, LARGE_BYTES);
    let unauth_hash = sha256(unauth_bytes.as_bytes()).hex();
    let denied_bytes = seeded_sized(&mut rng, LARGE_BYTES);
    let denied_hash = sha256(denied_bytes.as_bytes()).hex();

    let caller = person(&filer, 0);
    let mut unanswered = Vec::new();
    let mut done_under_faults = 0_usize;
    for up in docs.iter().chain([&note]) {
        let answer = told_as(run, &caller, ("PUT", &up.path), &up.key, &up.bytes)?;
        if answer.as_ref().is_some_and(front::done) {
            done_under_faults += 1;
        } else if answer.as_ref().is_none_or(front::unavailable) {
            unanswered.push(up);
        } else {
            return Err(failed(
                run,
                format!(
                    "under the faults, the {} B upload of {} (PUT {}) was answered {}",
                    up.bytes.len(),
                    up.id,
                    up.path,
                    said(answer.as_ref())
                ),
            ));
        }
    }
    eprintln!(
        "streamed uploads done under the faults: {done_under_faults} of {}",
        DOCS + 1
    );

    run.sim.quiet(&mut run.judge)?;
    run.drain()?;

    for up in unanswered {
        let answer = told_as(run, &caller, ("PUT", &up.path), &up.key, &up.bytes)?;
        if !answer.as_ref().is_some_and(front::done) {
            return Err(failed(
                run,
                format!(
                    "once quiet, the {} B upload of {} sent again under its key was answered {}",
                    up.bytes.len(),
                    up.id,
                    said(answer.as_ref())
                ),
            ));
        }
    }

    // 1. Identical idempotent retry returns 200 with zero new store PUTs.
    let first = &docs[0];
    let puts_before_repeat = puts_of(run, &first.hash);
    let repeat = told_as(run, &caller, ("PUT", &first.path), &first.key, &first.bytes)?;
    if !repeat.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            format!(
                "the identical retry of {} under key {} was answered {}",
                first.id,
                first.key,
                said(repeat.as_ref())
            ),
        ));
    }
    let puts_after_repeat = puts_of(run, &first.hash);
    if puts_after_repeat != puts_before_repeat {
        return Err(failed(
            run,
            format!(
                "the identical retry of {} sent {} extra PUTs to the store (before {puts_before_repeat}, after {puts_after_repeat})",
                first.id,
                puts_after_repeat.saturating_sub(puts_before_repeat)
            ),
        ));
    }

    // 2. Same key with different bytes returns 409 conflict with zero store PUTs.
    let conflict = told_as(run, &caller, ("PUT", &first.path), &first.key, &other_bytes)?;
    if !conflict.as_ref().is_some_and(|answer| answer.status == 409) {
        return Err(failed(
            run,
            format!(
                "the upload of {} sent again under key {} with other bytes was answered {}",
                first.id,
                first.key,
                said(conflict.as_ref())
            ),
        ));
    }
    if puts_of(run, &other_hash) != 0 {
        return Err(failed(
            run,
            format!("conflicting upload wrote bytes to the store under {other_hash}"),
        ));
    }

    // 3. New key on an already-Filed Doc returns 409 (WrongStatus) before storing bytes.
    let wrong_status = told_as(
        run,
        &caller,
        ("PUT", &first.path),
        &format!("{}-second", first.id),
        &wrong_status_bytes,
    )?;
    if !wrong_status.as_ref().is_some_and(|answer| answer.status == 409) {
        return Err(failed(
            run,
            format!(
                "a second upload with a new key to already-Filed {} was answered {}",
                first.id,
                said(wrong_status.as_ref())
            ),
        ));
    }
    if puts_of(run, &wrong_status_hash) != 0 {
        return Err(failed(
            run,
            format!("wrong-status upload wrote bytes to the store under {wrong_status_hash}"),
        ));
    }

    // 4. Upload past Note's declared BlobSizeLimit (256 KiB + 1) returns 413 file_past_its_budget with zero store PUTs.
    let over_note_path = value_path(&filer.app, NOTE, &format!("sn-{seed}-over"));
    let over_note = told_as(
        run,
        &caller,
        ("PUT", &over_note_path),
        &format!("sn-{seed}-over-key"),
        &oversize_bytes,
    )?;
    if !over_note.as_ref().is_some_and(|answer| {
        answer.status == 413 && front::said(answer, "code").as_deref() == Some("file_past_its_budget")
    }) {
        return Err(failed(
            run,
            format!(
                "uploading {} B past Note's {NOTE_BUDGET} B BlobSizeLimit was answered {}",
                oversize_bytes.len(),
                said(over_note.as_ref())
            ),
        ));
    }
    if puts_of(run, &oversize_hash) != 0 {
        return Err(failed(
            run,
            format!("oversize upload wrote bytes to the store under {oversize_hash}"),
        ));
    }

    // 5. Non-blob POST past REQUEST_BODY.under(Caps::Small) (64 KiB + 1) is STILL refused with body_past_its_limit.
    let small_body_cap = usize::try_from(REQUEST_BODY.under(Caps::Small).value().0).unwrap_or(usize::MAX);
    let over_post_body = format!(r#"{{"pad":"{}"}}"#, "x".repeat(small_body_cap));
    let post_path = format!("/apps/{}/tdata/{DOC}('over-{seed}')/App.attach", filer.app);
    let over_post = told_as(
        run,
        &caller,
        ("POST", &post_path),
        &format!("over-post-{seed}"),
        &over_post_body,
    )?;
    if !over_post.as_ref().is_some_and(|answer| {
        answer.status == 400 && front::said(answer, "code").as_deref() == Some("body_past_its_limit")
    }) {
        return Err(failed(
            run,
            format!(
                "non-blob POST of {} B past REQUEST_BODY ({small_body_cap} B) was answered {}",
                over_post_body.len(),
                said(over_post.as_ref())
            ),
        ));
    }

    // 6. Unauthenticated 192 KiB PUT /$value returns 401 with zero store PUTs.
    let unauth_path = value_path(&filer.app, DOC, &format!("sd-{seed}-unauth"));
    let unauth_key = format!("sd-{seed}-unauth-key");
    let unauth = {
        let (path, key, body) = (unauth_path.clone(), unauth_key, unauth_bytes.clone());
        let request = Box::new(move |_now_ms: u64| front::request("PUT", &path, &key, None, &body));
        run.at_a_front(To::Any, None, request)?
    };
    if !unauth.as_ref().is_some_and(|answer| answer.status == 401) {
        return Err(failed(
            run,
            format!(
                "unauthenticated 192 KiB PUT {unauth_path} was answered {}",
                said(unauth.as_ref())
            ),
        ));
    }
    if puts_of(run, &unauth_hash) != 0 {
        return Err(failed(
            run,
            format!("unauthenticated upload wrote bytes to the store under {unauth_hash}"),
        ));
    }

    // 7a. Cross-tenant 192 KiB PUT /$value returns 404 (no_such) with zero store PUTs.
    if let Some(other_tenant) = run.made.iter().find(|made| made.tenant != filer.made.tenant).cloned() {
        let stranger: Signer = (
            other_tenant.issuer.clone(),
            AUDIENCE.to_owned(),
            person_of(0, &other_tenant.tenant),
        );
        let denied_path = value_path(&filer.app, DOC, &format!("sd-{seed}-denied"));
        let denied_key = format!("sd-{seed}-denied-key");
        let denied = {
            let (path, key, body, (issuer, audience, subject)) =
                (denied_path.clone(), denied_key, denied_bytes.clone(), stranger);
            let request = Box::new(move |now_ms: u64| {
                let credential = issuer.signed(&Claims::of(&audience, &subject, now_ms));
                front::request("PUT", &path, &key, Some(&credential), &body)
            });
            run.at_a_front(To::Any, None, request)?
        };
        if !denied.as_ref().is_some_and(|answer| answer.status == 404) {
            return Err(failed(
                run,
                format!(
                    "cross-tenant 192 KiB PUT {denied_path} was answered {}",
                    said(denied.as_ref())
                ),
            ));
        }
        if puts_of(run, &denied_hash) != 0 {
            return Err(failed(
                run,
                format!("cross-tenant denied upload wrote bytes to the store under {denied_hash}"),
            ));
        }
    }

    // 7b. Same-tenant policy-denied (non-owner agent) 192 KiB PUT /$value returns 403 with zero store PUTs.
    {
        let agent_bytes = seeded_sized(&mut rng, LARGE_BYTES);
        let agent_hash = sha256(agent_bytes.as_bytes()).hex();
        let (issuer, audience, subject) = person(&filer, 1);
        let agent_path = value_path(&filer.app, DOC, &format!("sd-{seed}-agent"));
        let agent_key = format!("sd-{seed}-agent-key");
        let refused = {
            let (path, key, body) = (agent_path.clone(), agent_key, agent_bytes);
            let request = Box::new(move |now_ms: u64| {
                let credential = issuer.signed(&Claims::of(&audience, &subject, now_ms).by_program("stream-agent"));
                front::request("PUT", &path, &key, Some(&credential), &body)
            });
            run.at_a_front(To::Any, None, request)?
        };
        if !refused.as_ref().is_some_and(|answer| answer.status == 403) {
            return Err(failed(
                run,
                format!(
                    "same-tenant policy-denied 192 KiB PUT {agent_path} was answered {}",
                    said(refused.as_ref())
                ),
            ));
        }
        if puts_of(run, &agent_hash) != 0 {
            return Err(failed(
                run,
                format!("policy-denied upload wrote bytes to the store under {agent_hash}"),
            ));
        }
    }

    // 8. Every Doc's 192 KiB file reads back byte-for-byte from every node up, with matching ETag and SHA-256/size.
    run.drain()?;
    let nodes: Vec<u64> = run.swarm.nodes.clone();
    for node in nodes {
        for doc in &docs {
            reads_back(run, &filer, &caller, node, doc)?;
        }
    }

    // 9. Production loader admits a Quint bundle declaring BlobSizeLimit = 12 MiB (> 4 MiB REQUEST_BODY).
    let twelve_mib_qnt = FILER_QNT.replacen(
        "BlobSizeLimit({ record: \"Doc\", field: \"file\", bytes: 65536 }),",
        "BlobSizeLimit({ record: \"Doc\", field: \"file\", bytes: 12582912 }),",
        1,
    );
    let files = vec![BundleFile {
        path: "filer.qnt".to_owned(),
        text: twelve_mib_qnt,
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    if let Err(why) = load(&files, &ceilings) {
        return Err(failed(
            run,
            format!("production loader refused BlobSizeLimit = 12 MiB (> 4 MiB REQUEST_BODY): {why:?}"),
        ));
    }

    // 10. It admits BlobSizeLimit = 1 GiB, past the 128 MiB a node once held whole to read a file back, since reads
    // stream and only the store's one-PUT size bounds a file; past that size is refused (checks/ir-vocabulary).
    let one_gib_qnt = FILER_QNT.replacen(
        "BlobSizeLimit({ record: \"Doc\", field: \"file\", bytes: 65536 }),",
        "BlobSizeLimit({ record: \"Doc\", field: \"file\", bytes: 1073741824 }),",
        1,
    );
    let files = vec![BundleFile {
        path: "filer.qnt".to_owned(),
        text: one_gib_qnt,
    }];
    if let Err(why) = load(&files, &ceilings) {
        return Err(failed(
            run,
            format!("production loader refused BlobSizeLimit = 1 GiB (under one store PUT): {why:?}"),
        ));
    }

    Ok(())
}

fn reads_back(run: &mut Run, at: &AppAt, caller: &Signer, node: u64, doc: &BigUpload) -> Result<(), Failure> {
    let answer = read_as(run, caller, node, &doc.path)?;
    let etag = answer.as_ref().and_then(|answer| {
        answer
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("etag"))
            .map(|(_, tag)| tag.clone())
    });
    if !answer
        .as_ref()
        .is_some_and(|answer| front::done(answer) && answer.body == doc.bytes.as_bytes())
    {
        return Err(failed(
            run,
            format!(
                "node {node} answered GET {} with status {:?} and {} B, where {} B went up",
                doc.path,
                answer.as_ref().map(|a| a.status),
                answer.as_ref().map_or(0, |a| a.body.len()),
                doc.bytes.len()
            ),
        ));
    }
    let record = format!("/apps/{}/tdata/{DOC}('{}')", at.app, doc.id);
    let answer = read_as(run, caller, node, &record)?;
    let names = answer.as_ref().is_some_and(|answer| {
        front::done(answer)
            && front::said(answer, "hash").as_deref() == Some(doc.hash.as_str())
            && front::number(answer, "size") == u64::try_from(doc.bytes.len()).ok()
    });
    if !names {
        return Err(failed(
            run,
            format!(
                "node {node} answered GET {record} {}, where its file's SHA-256 is {} and its size {}",
                said(answer.as_ref()),
                doc.hash,
                doc.bytes.len()
            ),
        ));
    }
    let position = answer.as_ref().and_then(|answer| front::number(answer, "position"));
    if etag.is_none() || etag != position.map(|position| format!("\"{position}\"")) {
        return Err(failed(
            run,
            format!(
                "node {node} answered GET {} under ETag {etag:?}, where its record is at position {position:?}",
                doc.path
            ),
        ));
    }
    Ok(())
}

/// How many PUTs of an object named by this hash the store has read so far.
fn puts_of(run: &Run, hash: &str) -> usize {
    run.sim
        .world()
        .store_heard()
        .iter()
        .filter(|heard| heard.method == "PUT" && heard.target.contains(hash))
        .count()
}

/// Deterministic seeded ASCII payload of exact length `size`, varying every `SEED_BLOCK` bytes.
fn seeded_sized(stream: &mut Schedule, size: usize) -> String {
    let mut block = Vec::with_capacity(SEED_BLOCK);
    for _ in 0..SEED_BLOCK {
        block.push(b'a' + u8::try_from(stream.choose(26)).unwrap_or(0));
    }
    let mut out = Vec::with_capacity(size);
    let mut chunk_idx: u8 = 0;
    while out.len() < size {
        let need = (size - out.len()).min(SEED_BLOCK);
        let start = out.len();
        out.extend_from_slice(&block[..need]);
        if let Some(first) = out.get_mut(start) {
            *first = b'a' + (chunk_idx % 26);
        }
        chunk_idx = chunk_idx.wrapping_add(1);
    }
    String::from_utf8(out).unwrap_or_default()
}
