//! covers = ["S-TENANT-09"]
//! route = "dst"
//!
//! A tenant's id is never reused, even by two holders of one log at one position. A holder commits a create and is
//! replaced before its file reaches the bucket, so nobody is told of that id. The next holder fills the same position
//! with another create, and it draws another id: what the first drew may still come back, as a late write can, and the
//! two must never be one.
use super::script::{NODES, the_platform};
use crate::Ending;
use std::collections::BTreeMap;
use temper_kernel::commit::{CommitKey, CommitRecord};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::platform::{
    CLUSTER_LOG, Name, PlatformAction, PlatformMachine, PlatformReply, PlatformRequest, Value, field,
};
use temper_sim::{Event, Failure, IoId, NodeView, Options, Scenario, Sim, Step, World};

/// Past the longest lease a seed can draw.
const LEASE_PASSED_MS: u64 = 25_000;

/// What each caller heard, and every id any commit on the way to any disk drew, with the key that drew it.
#[derive(Debug, Default)]
struct Draws {
    told: BTreeMap<u64, Vec<u8>>,
    drawn: BTreeMap<Value, CommitKey>,
    /// Commits of that create seen, by position, under each of its keys.
    seen: BTreeMap<(u64, CommitKey), u64>,
}

impl Scenario for Draws {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { body, reply, .. } => {
                let asked = PlatformRequest::from_bytes(body).map_err(|why| format!("{why:?}"))?;
                self.told.insert(asked.key, reply.clone());
            }
            Event::Committing {
                actor,
                rows: Some(rows),
                ..
            } if actor == CLUSTER_LOG => {
                for (key, row) in rows {
                    if !key.starts_with(LOG_PREFIX) {
                        continue;
                    }
                    let commit = CommitRecord::from_row(row).map_err(|why| format!("{why:?}"))?;
                    self.seen.insert((commit.position, commit.key.clone()), commit.position);
                    let its_field = Name::parse(field::TENANT).map_err(|why| format!("{why:?}"))?;
                    let id = commit.written.first().and_then(|one| one.fields.get(&its_field));
                    if let Some(id) = id {
                        let first = self.drawn.entry(id.clone()).or_insert_with(|| commit.key.clone());
                        if *first != commit.key {
                            return Err(format!(
                                "the tenant id {id:?} was drawn by two moves: {first:?} and {:?}",
                                commit.key
                            ));
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}

fn create(key: u64) -> Vec<u8> {
    let request = PlatformRequest {
        key,
        action: PlatformAction::CreateTenant,
        input: vec![],
        principal: the_platform().principal,
        verified_under: None,
    };
    request.to_bytes().expect("a platform request has a form")
}

fn failed(sim: &Sim<PlatformMachine>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

fn script(sim: &mut Sim<PlatformMachine>, heard: &mut Draws, seed: u64) -> Result<(), Failure> {
    sim.send(1, CLUSTER_LOG, &create(1), heard)?;
    sim.drive(heard, |_| true, |_| false)?;
    if !heard.told.contains_key(&1) {
        return Err(failed(sim, seed, "the first create was never answered".to_owned()));
    }
    let holder = {
        let world = sim.world();
        let nodes = world.nodes();
        nodes.iter().find(|node| node.ready(CLUSTER_LOG)).map(NodeView::id)
    };
    let Some(holder) = holder else {
        return Err(failed(sim, seed, "no node holds the log".to_owned()));
    };
    let others: Vec<u64> = NODES.into_iter().filter(|node| *node != holder).collect();
    // The holder commits, and no file of it reaches the bucket, so its check waits and its caller hears nothing.
    sim.send(holder, CLUSTER_LOG, &create(2), heard)?;
    let no_upload =
        move |step: &Step| !matches!(step, Step::Apply(IoId::Storage(request)) if request.process.node == holder);
    sim.drive(heard, no_upload, |_| false)?;
    if !heard
        .seen
        .keys()
        .any(|(_, key)| *key == CommitKey::Caller("2".to_owned()))
    {
        return Err(failed(
            sim,
            seed,
            "the holder never committed what it was asked: nothing tested".to_owned(),
        ));
    }
    if heard.told.contains_key(&2) {
        return Err(failed(
            sim,
            seed,
            "a create with no file on the bucket was answered".to_owned(),
        ));
    }
    sim.apply(Step::Pause(holder), heard)?;
    for peer in &others {
        if sim.linked(*peer, holder) {
            sim.apply(Step::NetStall(*peer, holder), heard)?;
        }
    }
    sim.pass_where(LEASE_PASSED_MS, no_upload, &others, heard)?;
    // Another holder fills that position, with another create.
    sim.send(others[0], CLUSTER_LOG, &create(3), heard)?;
    sim.drive(heard, no_upload, |_| false)?;
    if !heard.told.contains_key(&3) {
        sim.pass_where(LEASE_PASSED_MS, no_upload, &others, heard)?;
    }
    let Some(reply) = heard.told.get(&3).cloned() else {
        return Err(failed(
            sim,
            seed,
            "the next holder's create was never answered".to_owned(),
        ));
    };
    let Ok(PlatformReply::Applied { position, .. }) = PlatformReply::from_bytes(&reply) else {
        return Err(failed(sim, seed, "the next holder's create did not commit".to_owned()));
    };
    if !heard.seen.contains_key(&(position, CommitKey::Caller("2".to_owned()))) {
        return Err(failed(
            sim,
            seed,
            format!("the next holder filled {position}, not the position the first one left: nothing tested"),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    let mut heard = Draws::default();
    let mut sim = match Sim::<PlatformMachine>::start(seed, options, &mut heard) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    match script(&mut sim, &mut heard, seed) {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
