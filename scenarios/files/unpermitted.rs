//! A file is read only by those its app's policy lets read its field, and a refused read takes nothing off the store
//! (S-READ-08, S-READ-01). SPEC: a `$value` read "goes through the one read authorizer, field by field". Seed's pictures are
//! read only by its app's members, so a person of the same tenant who is no member reads none of a picture's bytes, and
//! hears what it would of a picture that is not there. This is a guard, not a fix: the authorizer filters before any fetch
//! (`temper_api`'s file read), so it holds on main, and it holds a later change to the file route to that.
//!
//! The run installs the storm's apps and the album (apps' album: the filer, its doc's fields read only by a holder of the
//! role `member`) through the front with the seed's faults held, and the faults then begin. Under the faults, the first
//! tenant's first person uploads one doc's seeded bytes to its `$value` under its own key, sent again under that key
//! while it is not answered. Once the faults have ended (`Sim::quiet`) an unanswered upload is sent again and must be
//! done; the platform gives that person the role `member`, and time passes past the grants' window, so every node
//! decides by it. What it holds the run to, from every node up:
//! - the tenant's second person, who holds no role, is refused (403) the doc's `$value`, and its answer holds none of the
//!   doc's bytes;
//! - that person asking the `$value` of a doc never made is told the same, its status and its code, so a refusal tells
//!   nothing of whether the file is there;
//! - neither of those reads asks the store for the doc's bytes: no GET of an object named by the doc's hash reaches it;
//! - the member reads the doc's bytes back (200) as they went up, and those reads do reach the store, so the count of
//!   the store's GETs above measured something.
//!
//! Why the reads run with no faults: a refusal under faults could be a 503 that holds no bytes for another reason, and
//! the member's read back is liveness, which holds once each node can reach the bucket. The upload ran under the faults.
//!
//! check = "a_file_is_read_only_by_whom_its_app_lets"
//! covers = ["S-READ-08", "S-READ-01"]
//! route = "dst"

use super::upload::{AppAt, Signer, app_at, failed, person, read_as, said, seeded, told_as, value_path};
use crate::Ending;
use crate::suite::apps;
use crate::suite::front;
use crate::suite::storm::Run;
use temper_api::ApiAnswer;
use temper_ir::hash::sha256;
use temper_sim::{Failure, Schedule};

/// The album's record type whose file only a member reads.
const DOC: &str = "Doc";
/// The role the album lets read a doc's fields.
const MEMBER: &str = "member";
/// How long time passes once the member's grant is given, before any read: past decision 178's 10 s window, so a node
/// that decided by the grants before the change has decided by them again (as the storm's `CLERK_WAIT_MS`).
const GRANT_WAIT_MS: u64 = 15_000;

pub fn a_file_is_read_only_by_whom_its_app_lets(seed: u64) -> Ending {
    let mut run = match apps::album()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|album| Run::start_set_up_before_the_faults(seed, vec![("album", album)]))
    {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = read_only_by_members(&mut run);
    run.ended(judged.err())
}

fn read_only_by_members(run: &mut Run) -> Result<(), Failure> {
    let album = run.more.first().copied().flatten().and_then(|place| app_at(run, place));
    let Some(album) = album else {
        return Err(failed(
            run,
            "nothing tested: the first tenant has no album installed through the front".to_owned(),
        ));
    };
    let seed = run.swarm.seed;
    let bytes = seeded(&mut Schedule::stream(seed, "unpermitted bytes"));
    let id = format!("p-{seed}");
    let path = value_path(&album.app, DOC, &id);
    let never = value_path(&album.app, DOC, &format!("p-{seed}-never"));
    let (member, other) = (person(&album, 0), person(&album, 1));
    let key = format!("{id}-up");
    let up = told_as(run, &member, ("PUT", &path), &key, &bytes)?;
    if !up
        .as_ref()
        .is_none_or(|answer| front::done(answer) || front::unavailable(answer))
    {
        return Err(failed(
            run,
            format!(
                "under the faults, the upload of {id} (PUT {path}) was answered {}",
                said(up.as_ref())
            ),
        ));
    }
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    if !up.as_ref().is_some_and(front::done) {
        let again = told_as(run, &member, ("PUT", &path), &key, &bytes)?;
        if !again.as_ref().is_some_and(front::done) {
            return Err(failed(
                run,
                format!(
                    "once quiet, the upload of {id} sent again under its key was answered {}",
                    said(again.as_ref())
                ),
            ));
        }
    }
    given_membership(run, &album, &member)?;
    let hash = sha256(bytes.as_bytes()).hex();
    let nodes: Vec<u64> = run.swarm.nodes.clone();
    let mut members_fetched: usize = 0;
    for node in nodes {
        let before = fetches_of(run, &hash);
        let refused = read_as(run, &other, node, &path)?;
        let missing = read_as(run, &other, node, &never)?;
        let fetched = fetches_of(run, &hash).saturating_sub(before);
        let leaked = refused
            .as_ref()
            .is_some_and(|answer| String::from_utf8_lossy(&answer.body).contains(&bytes));
        if !refused.as_ref().is_some_and(|answer| answer.status == 403) || leaked {
            return Err(failed(
                run,
                format!(
                    "node {node} answered a person who holds no role GET {path}, a doc only a member reads, {}",
                    said(refused.as_ref())
                ),
            ));
        }
        if !same_refusal(refused.as_ref(), missing.as_ref()) {
            return Err(failed(
                run,
                format!(
                    "node {node} told a person who holds no role {} of a doc that is there, and {} of one never made \
                     (GET {never}): its refusal tells whether the file is there",
                    said(refused.as_ref()),
                    said(missing.as_ref())
                ),
            ));
        }
        if fetched > 0 {
            return Err(failed(
                run,
                format!(
                    "node {node} asked the store for the doc's bytes {fetched} times while it refused a person who \
                     holds no role GET {path}"
                ),
            ));
        }
        let before = fetches_of(run, &hash);
        let read = read_as(run, &member, node, &path)?;
        members_fetched = members_fetched.saturating_add(fetches_of(run, &hash).saturating_sub(before));
        if !read
            .as_ref()
            .is_some_and(|answer| front::done(answer) && answer.body == bytes.as_bytes())
        {
            return Err(failed(
                run,
                format!(
                    "node {node} answered the member GET {path} with {}, where {} bytes went up",
                    said(read.as_ref()),
                    bytes.len()
                ),
            ));
        }
    }
    if members_fetched == 0 {
        return Err(failed(
            run,
            format!("nothing tested: no read of the doc's bytes reached the store under its hash {hash}"),
        ));
    }
    Ok(())
}

/// The platform gives the tenant's first person the role `member` in the album, and time passes past the grants'
/// window on every node.
fn given_membership(run: &mut Run, album: &AppAt, member: &Signer) -> Result<(), Failure> {
    let body = format!(
        r#"{{"issuer":"{}","subject":"{}","role":"{MEMBER}"}}"#,
        album.made.issuer.name, member.2
    );
    let path = format!("/tenants/{}/apps/{}/grants", album.made.tenant, album.app);
    let platform: Signer = (run.platform.clone(), "platform".to_owned(), "operator".to_owned());
    let key = format!("member-{}", run.swarm.seed);
    let given = told_as(run, &platform, ("POST", &path), &key, &body)?;
    if !given.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            format!(
                "once quiet, the platform giving the role {MEMBER} (POST {path}) was answered {}",
                said(given.as_ref())
            ),
        ));
    }
    let every = run.swarm.nodes.clone();
    run.sim.pass(GRANT_WAIT_MS, &every, &mut run.judge)
}

/// How many GETs of an object named by this hash the store has read so far.
fn fetches_of(run: &Run, hash: &str) -> usize {
    run.sim
        .world()
        .store_heard()
        .iter()
        .filter(|heard| heard.method == "GET" && heard.target.contains(hash))
        .count()
}

/// Whether two answers are the same refusal: one status and one code.
fn same_refusal(one: Option<&ApiAnswer>, other: Option<&ApiAnswer>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => {
            one.status == other.status && front::said(one, "code") == front::said(other, "code")
        }
        _ => false,
    }
}
