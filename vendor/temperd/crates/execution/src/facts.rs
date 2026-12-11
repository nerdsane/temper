//! What a node's program reads of the node it runs on, for what it decides off any handler: what is open on an actor,
//! which actors it holds or the store has under a name, and how an actor stands in the store. Each is a rule over the
//! node's reads alone ([`NodeReads`]), so a node and a simulator of one run the same rule over their own reads.
//!
//! v2's own patch (decision 188): these were `temperd_runtime::node::Node`'s methods, moved here as they were written,
//! with the node's reads behind a trait, and [`WithFiles`], which `Node::has_files` kept in its own body.
use std::collections::{BTreeMap, BTreeSet};

use temperd_ownership::store::{Operation, Response};
use temperd_ownership::{
    Lease, Owner, Process, actor_prefix, is_shortened, lease_key, named_in, owner_key,
};
use temperd_storage::names::{Name, parse_stored};

use crate::MessageId;
use crate::core::{View, WakeTimes};

/// How many actors a node remembers seeing a file of, so a warm request pays for no listing. Past this it forgets them
/// all, and each costs one listing more.
const KEPT_WITH_FILES: usize = 65_536;

/// The actors a node's request handler has seen a file of, in this life of the node. A file stays, so these need no listing: the
/// request handler asks [`WithFiles::seen`] before it lists, and tells [`WithFiles::listed`] what a listing found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WithFiles(BTreeSet<String>);

impl WithFiles {
    /// A listing found a file of this actor before, so it has files and needs no listing now.
    #[must_use]
    pub fn seen(&self, actor: &str) -> bool {
        self.0.contains(actor)
    }

    /// This node confirmed a commit of this actor, so a file of it is stored: the request handler needs no listing of it either.
    pub fn confirmed(&mut self, actor: &str) {
        self.listed(actor, true);
    }

    /// A listing of this actor ended, and found a file of it or none.
    pub fn listed(&mut self, actor: &str, any: bool) {
        if any {
            if self.0.len() >= KEPT_WITH_FILES {
                self.0.clear();
            }
            self.0.insert(actor.to_owned());
        }
    }
}

/// How the latest wake of each actor a node holds went, in this life of the node, for a request handler to tell of an ask that
/// waited on it: a wake an unload ended is forgotten, and past [`KEPT_WITH_FILES`] actors all are, as with files. For
/// telemetry; nothing decides by it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Woken(BTreeMap<String, WakeTimes>);

impl Woken {
    /// This actor's activation is ready to run, and its wake went so.
    pub fn woke(&mut self, actor: &str, times: WakeTimes) {
        if self.0.len() >= KEPT_WITH_FILES && !self.0.contains_key(actor) {
            self.0.clear();
        }
        self.0.insert(actor.to_owned(), times);
    }

    /// This node holds this actor no more.
    pub fn unloaded(&mut self, actor: &str) {
        self.0.remove(actor);
    }

    /// How this actor's latest wake here went, once, for the ask it began in: the first ask to end whose time, from when
    /// its request handler took it to its end (`from_ms`, `to_ms`), holds the wake's claim. The wake is forgotten as it is handed
    /// out. The message that began a wake heads its actor's mailbox and runs first, so where asks end in the order their
    /// runs do, as on one node with its replies told one at a time, its ask ends first of all that waited on that wake.
    /// Known gaps (S-OBSERVE-04): in serve, replies released in one batch race across connection threads, so another ask
    /// that waited may take the wake first; an ask handed on from another node reads its request handler node's wakes, so the
    /// holder's own ask that waited may take it; and a wake begun by a timer, or by a message with no ask, has no ask
    /// that began it, so one that waited takes it, or it waits here until the actor unloads.
    pub fn told_within(&mut self, actor: &str, (from_ms, to_ms): (u64, u64)) -> Option<WakeTimes> {
        let within = self
            .0
            .get(actor)
            .is_some_and(|woke| (from_ms..=to_ms).contains(&woke.claim_ms));
        within.then(|| self.0.remove(actor)).flatten()
    }
}

/// What a node's facts read of the node they are about: its clock, what its execution holds, and its store.
pub trait NodeReads {
    /// This node's wall clock, in milliseconds.
    fn now_ms(&self) -> u64;
    /// What this node's execution holds of this actor now, if it holds it.
    fn view_of(&self, actor: &str) -> Option<View>;
    /// Every actor this node's execution holds now, with what it holds of each.
    fn views(&self) -> BTreeMap<String, View>;
    /// One operation on this node's store, and its answer: nothing if the store did not answer.
    fn of_store(&self, operation: Operation) -> Option<Response>;
    /// This life of this node, as its owner records name it: nothing if no process of it is running.
    fn life(&self) -> Option<Process>;
}

/// What is open on an actor: the messages running or held behind their check, and whether a run with no caller is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenWork {
    /// The messages running or held behind their check.
    pub messages: Vec<MessageId>,
    /// A run with no caller is running or held.
    pub no_caller: bool,
}

/// How an actor stands in the store, as far as an older life of its holder goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// No owner record names a holder, so it was handed off clean.
    Clean,
    /// Its owner record names this life or a live sibling, and a snapshot is stored under the epoch it names, whether or not this life
    /// holds it in memory now.
    Stored,
    /// This life holds it under the epoch its owner record names, and its first snapshot there is on its way.
    Claimed,
    /// A holder other than this life is named, this life's claim has no snapshot stored and is not held, or the store
    /// did not say.
    Older,
}

/// What is open on this actor now.
#[must_use]
pub fn open_work<R: NodeReads + ?Sized>(reads: &R, actor: &str) -> OpenWork {
    reads.view_of(actor).map_or_else(OpenWork::default, |view| {
        let held_with_a_caller = view.tickets.len();
        OpenWork {
            messages: view.running.into_iter().chain(view.tickets).collect(),
            no_caller: view.running_timer || view.held > held_with_a_caller,
        }
    })
}

/// The actors this node holds whose names start with this.
#[must_use]
pub fn held_under<R: NodeReads + ?Sized>(reads: &R, start: &str) -> Vec<String> {
    let views = reads.views();
    views
        .into_keys()
        .filter(|actor| actor.starts_with(start))
        .collect()
}

/// The actors the store has an owner record for, whose names start with this. A listing that failed names none, and
/// so settles nothing for whoever asked it to wait for them: see [`standing`].
#[must_use]
pub fn stored_under<R: NodeReads + ?Sized>(reads: &R, start: &str) -> Vec<String> {
    let keys = listed(reads, &actor_prefix(start));
    let records = keys.iter().filter_map(|key| {
        let segment = key.strip_prefix("actors/")?.strip_suffix("/owner.json")?;
        Some((key, segment))
    });
    // A shortened segment names its actor by a digest, so its record is read for the name it holds. A read that
    // said nothing names none, as a listing that failed does.
    records
        .filter_map(|(key, segment)| {
            if !is_shortened(segment) {
                return Some(segment.to_owned());
            }
            match reads.of_store(Operation::get(key.clone()))? {
                Response::Found { bytes, .. } => named_in(segment, &bytes),
                _ => None,
            }
        })
        .collect()
}

/// Each actor the store holds files of whose name starts with this, with the name of its newest file
/// (`temperd_storage::names::parse_stored`), from one listing taken whole: `None` if the store did not answer a page of
/// it, or the owner record of a shortened segment it lists, so no caller takes part of a listing for all of it, as
/// [`listed`] would give it. An actor is named as [`stored_under`] names it: its segment, or for a shortened one what
/// its owner record holds, and a shortened segment with no owner record names none. v2's own patch (decision 188), for
/// the pass of an app's index, which asks the actors whose newest file it has not caught up from.
#[must_use]
pub fn newest_under<R: NodeReads + ?Sized>(reads: &R, start: &str) -> Option<Vec<(String, Name)>> {
    let keys = listed_whole(reads, &actor_prefix(start))?;
    let mut newest: BTreeMap<&str, Name> = BTreeMap::new();
    for (segment, name) in keys.iter().filter_map(|key| parse_stored(key)) {
        let held = newest.entry(segment).or_insert(name);
        *held = (*held).max(name);
    }
    let mut found = Vec::with_capacity(newest.len());
    for (segment, name) in newest {
        if !is_shortened(segment) {
            found.push((segment.to_owned(), name));
            continue;
        }
        let owner = format!("{}{segment}/owner.json", actor_prefix(""));
        match reads.of_store(Operation::get(owner))? {
            Response::Found { bytes, .. } => {
                found.extend(named_in(segment, &bytes).map(|actor| (actor, name)))
            }
            // No owner record: its files are no actor's a name can be read for.
            Response::Missing => {}
            // Any other answer is not the record read, so the listing is not whole.
            Response::Stored { .. }
            | Response::Conflict
            | Response::Contended
            | Response::Listed { .. }
            | Response::Deleted
            | Response::Failed(_) => return None,
        }
    }
    Some(found)
}

/// How this actor stands in the store. A read that said nothing reads as a holder still to be claimed.
#[must_use]
pub fn standing<R: NodeReads + ?Sized>(reads: &R, actor: &str) -> Standing {
    barrier_standing(reads, actor).unwrap_or(Standing::Older)
}

/// An older incarnation of a live sibling cannot be claimed by loading
/// locally. Return that sibling so the barrier can route a read to it.
/// A reply alone never settles the barrier: check the owner and snapshot again.
pub fn barrier_standing<R: NodeReads + ?Sized>(
    reads: &R,
    actor: &str,
) -> Result<Standing, Process> {
    let owner = match reads
        .of_store(Operation::get(owner_key(actor)))
        .map(Response::object::<Owner>)
    {
        Some(Ok(Some((owner, _)))) => owner,
        Some(Ok(None)) => return Ok(Standing::Clean),
        _ => return Ok(Standing::Older),
    };
    let Some(holder) = owner.holder else {
        return Ok(Standing::Clean);
    };
    let Some(here) = reads.life() else {
        return Ok(Standing::Older);
    };
    if holder.node == here.node {
        if holder != here {
            return Ok(Standing::Older);
        }
    } else {
        let lease = reads
            .of_store(Operation::get(lease_key(holder.node)))
            .map(Response::object::<Lease>);
        let Some(Ok(Some((lease, _)))) = lease else {
            return Ok(Standing::Older);
        };
        if lease.revoked || lease.expires_ms <= reads.now_ms() || lease.holder.node != holder.node {
            return Ok(Standing::Older);
        }
        if lease.holder.boot > holder.boot {
            return Err(lease.holder);
        }
        if lease.holder != holder {
            return Ok(Standing::Older);
        }
    }
    // Even if evicted, a current claim with a snapshot seals earlier epochs.
    let epoch_files = format!("{}/e{}/", actor_prefix(actor), owner.epoch);
    if listed(reads, &epoch_files)
        .iter()
        .any(|key| key.ends_with(".snapshot"))
    {
        return Ok(Standing::Stored);
    }
    if here != holder {
        return Err(holder);
    }
    let holds = reads.view_of(actor).and_then(|view| view.activation);
    if holds.is_some_and(|held| held.epoch == owner.epoch) {
        Ok(Standing::Claimed)
    } else {
        Ok(Standing::Older)
    }
}

/// Every key under this, page by page, as far as the store answers.
#[must_use]
pub fn listed<R: NodeReads + ?Sized>(reads: &R, prefix: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let mut token = None;
    loop {
        let asked = Operation::List {
            prefix: prefix.to_owned(),
            token: token.take(),
        };
        let Some(Response::Listed { keys: page, next }) = reads.of_store(asked) else {
            return keys;
        };
        keys.extend(page);
        match next {
            Some(more) => token = Some(more),
            None => return keys,
        }
    }
}

/// Every key under this, page by page, or `None` if the store did not answer a page.
fn listed_whole<R: NodeReads + ?Sized>(reads: &R, prefix: &str) -> Option<Vec<String>> {
    let mut keys = Vec::new();
    let mut token = None;
    loop {
        let asked = Operation::List {
            prefix: prefix.to_owned(),
            token: token.take(),
        };
        let Response::Listed { keys: page, next } = reads.of_store(asked)? else {
            return None;
        };
        keys.extend(page);
        match next {
            Some(more) => token = Some(more),
            None => return Some(keys),
        }
    }
}
