//! What the scenarios of a platform log's keys share, on the first path's world: real nodes, the production API, and
//! a tenant's platform log (S-LOG-11). A tenant whose issuer signs people in, two of its people, who may each make
//! apps, and a request to make one under a caller key the script names.
use crate::read_first_path::{Claims, Issuer, Marks, Stop, World, code_of, goes, number, said};
use std::collections::BTreeMap;
use temper_api::{ApiAnswer, ApiRequest};
use temper_kernel::commit::{CommitKey, CommitRecord};
use temper_kernel::log::LOG_PREFIX;

const ANN: &str = "subject-ann-1111";
const CARA: &str = "subject-cara-2222";
const IDEMPOTENCY_KEY: &str = "Idempotency-Key";

/// One tenant's log, and two people of that tenant, as their credentials.
pub struct People {
    pub log: String,
    pub ann: String,
    pub cara: String,
}

/// A tenant made by the platform, with an issuer bound to it that signs people in, and two of its people.
pub fn people(world: &mut World, seed: u64) -> Result<People, Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;
    let now = world.now_ms();
    Ok(People {
        log: tenant.log,
        ann: site.signed(&Claims::of("records", ANN, now)),
        cara: site.signed(&Claims::of("records", CARA, now)),
    })
}

/// A request to make an app by this readable name, from this credential, under this caller key alone.
pub fn app_under(world: &mut World, credential: &str, key: &str, readable: &str) -> ApiRequest {
    let mut request = world.post(
        "/apps",
        Some(credential),
        &format!(r#"{{"readable_name":"{readable}"}}"#),
    );
    for (header, value) in &mut request.headers {
        if header.eq_ignore_ascii_case(IDEMPOTENCY_KEY) {
            key.clone_into(value);
        }
    }
    request
}

fn shown(answer: &ApiAnswer) -> String {
    format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body))
}

/// What a made app's answer names: the app, and the position of the tenant's log that made it.
pub fn receipt(answer: &ApiAnswer, what: &str) -> Result<(String, u64), Stop> {
    goes(answer, what)?;
    match (said(answer, "app"), number(answer, "position")) {
        (Some(app), Some(position)) => Ok((app, position)),
        _ => Err(format!("{what} names no app or no position: {}", shown(answer)).into()),
    }
}

/// That a repeat was told its first receipt: the same app, at the same position.
pub fn first_receipt(answer: &ApiAnswer, first: &(String, u64), what: &str) -> Result<(), Stop> {
    let told = receipt(answer, what)?;
    if &told != first {
        return Err(format!(
            "{what} was told the app {} at {}, and its first receipt is the app {} at {}",
            told.0, told.1, first.0, first.1
        )
        .into());
    }
    Ok(())
}

/// That this was refused as a conflict of its key, which is a 409.
pub fn key_conflict(answer: &ApiAnswer, what: &str) -> Result<(), Stop> {
    if answer.status == 409 && code_of(answer).as_deref() == Some("key_conflict") {
        return Ok(());
    }
    Err(format!("{what} should have been 409 key_conflict, and got {}", shown(answer)).into())
}

/// The commits of each node's copy of this log, by node.
fn every_copy(world: &World, log: &str) -> Result<Vec<(u64, Vec<CommitRecord>)>, Stop> {
    let sim = world.sim.world();
    let mut copies = Vec::new();
    for node in sim.nodes() {
        let rows = node.rows(log, LOG_PREFIX).map_err(Stop::Said)?.unwrap_or_default();
        let mut commits = Vec::new();
        for (_, row) in &rows {
            commits.push(CommitRecord::from_row(row)?);
        }
        copies.push((node.id(), commits));
    }
    Ok(copies)
}

/// How many apps the longest copy of this log made.
pub fn apps_made(world: &World, log: &str) -> Result<usize, Stop> {
    let made = |commits: &[CommitRecord]| {
        commits
            .iter()
            .filter(|commit| commit.action.as_str() == "create_app")
            .count()
    };
    let copies = every_copy(world, log)?;
    Ok(copies.iter().map(|(_, commits)| made(commits)).max().unwrap_or(0))
}

/// On every node's copy of this log, no key is in two rows, and no more apps were made than `most`.
pub fn one_row_per_key(world: &World, log: &str, most: usize) -> Result<(), Stop> {
    for (node, commits) in every_copy(world, log)? {
        let mut first_at: BTreeMap<&CommitKey, u64> = BTreeMap::new();
        let mut apps = 0_usize;
        for commit in &commits {
            if let Some(at) = first_at.get(&commit.key) {
                return Err(format!(
                    "node {node}'s copy of {log}: the key {:?} is in the row at {at} and in the row at {}, {}",
                    commit.key,
                    commit.position,
                    commit.action.as_str()
                )
                .into());
            }
            first_at.insert(&commit.key, commit.position);
            if commit.action.as_str() == "create_app" {
                apps = apps.saturating_add(1);
            }
        }
        if apps > most {
            return Err(
                format!("node {node}'s copy of {log} made {apps} apps, and its keys allow at most {most}").into(),
            );
        }
    }
    Ok(())
}
