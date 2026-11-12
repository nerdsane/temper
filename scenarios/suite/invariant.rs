//! What the suite judges a run by. An invariant is checked after every step of a run, and reads only what a real
//! observer could see: the answers the one client heard, the bucket's files, and each node's log as it serves it. Never
//! the simulator's private state. Each names the SPEC promises it holds (`covers`), for run/unit-notes/suite-coverage.md.
#![expect(
    dead_code,
    reason = "what an observer sees, for the suite's invariants that come next (run/unit-notes/new-dst-design.md)"
)]
use std::collections::{BTreeMap, BTreeSet};

use crate::client::{Asks, To};
use temper_ir::kinds::App;
use temper_kernel::commit::CommitRecord;
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::start::Holding;
use temper_sim::{Event, ReadFailed, Request, StoreFailure, StoreFailureKind, StoredFile, World};

/// A SPEC promise, by its id.
pub type SpecId = &'static str;

/// A node's log of one actor as it serves it: each row's key, and the commit the row holds.
pub type ServedLog = Vec<(Vec<u8>, CommitRecord)>;

/// What an invariant found broken, and which one found it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Broken {
    pub invariant: &'static str,
    pub what: String,
}

/// One promise the suite holds a run to.
pub trait Invariant {
    /// How a failure names it.
    fn name(&self) -> &'static str;
    /// The SPEC promises it holds.
    fn covers(&self) -> &'static [SpecId];
    /// Whether what an observer sees now keeps it.
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken>;
    /// Whether what an observer saw once the run was over, after its quiet phase, keeps it: what had to wait for a look
    /// that could see it has had its last chance. It is handed a snapshot of plain data, with no handle to the run, so
    /// it can take no step of it.
    fn at_the_end(&self, _seen: &Snapshot) -> Result<(), Broken> {
        Ok(())
    }
}

/// The reads an invariant may make of a run: of the run as it is now (`Observed`), or as it was once its quiet phase
/// was over (`Snapshot`), the same reads either way.
pub trait Sees {
    /// The nodes there are.
    fn nodes(&self) -> Vec<u64>;
    /// Each actor this node has a place for, by the name the node gives it.
    fn held(&self, node: u64) -> Vec<String>;
    /// Each actor this node holds, by its runtime name.
    fn holding(&self, node: u64) -> Vec<String>;
    /// This node's log of this actor as it serves it: `None` if it holds no such log, `Err` if the read fails.
    fn served_log(&self, node: u64, actor: &str) -> Result<Option<ServedLog>, String>;
    /// A fault has changed this node's disk where it lay.
    fn disk_damaged(&self, node: u64) -> bool;
    /// Each ask the one client has finished.
    fn heard(&self) -> &[Heard];
    /// Every request the one client has sent, the one it is asking now last.
    fn sent(&self) -> Vec<&Heard>;
    /// The app a bundle of this hash is, as the storm loaded it.
    fn app_of(&self, bundle: &str) -> Option<&App>;
    /// The app this actor is one of, as the storm loaded it at its app's place.
    fn app_served(&self, actor: &str) -> Option<&App>;
    /// The time on a clock with no skew.
    fn wall_ms(&self) -> u64;
}

/// Every invariant the suite holds a run to, beside the simulator's own assertion library, which judges a run's
/// commits, restores and replies as they happen. Each invariant's file adds its one line here.
#[must_use]
pub fn every() -> Vec<Box<dyn Invariant>> {
    vec![
        Box::new(super::inv_no_gap::NoGap),
        Box::new(super::inv_holder::OneHolderAtAPosition),
        Box::new(super::inv_timers_messages::EachArmingEndsOnce),
        Box::new(super::inv_timers_messages::MessagesInTheirSendersOrder),
        Box::new(super::inv_door::DoorHolds::default()),
        Box::new(super::inv_grants::GrantsReachInTime::default()),
        Box::new(super::inv_tenant::NoTenantCrossed),
        Box::new(super::inv_policy::PolicyHolds::default()),
    ]
}

/// One ask the one client made: what it asked, which node its first try went to, and how its last try ended (`None`:
/// nothing was heard of it).
#[derive(Clone, Debug)]
pub struct Heard {
    pub actor: String,
    pub body: Vec<u8>,
    pub is: Asks,
    pub to: To,
    pub ended: Option<Event>,
}

impl Heard {
    /// The request it was, to ask again under its own key.
    #[must_use]
    pub fn request(&self) -> Request {
        Request {
            actor: self.actor.clone(),
            body: self.body.clone(),
        }
    }

    /// An answer came back to it, whatever the answer said: not "may have run", and not nothing.
    #[must_use]
    pub const fn answered(&self) -> bool {
        answered(self.ended.as_ref())
    }
}

/// An answer came back to an ask that ended so: its actor replied, whatever the reply said.
#[must_use]
pub const fn answered(ended: Option<&Event>) -> bool {
    matches!(ended, Some(Event::Answered { .. }))
}

/// Each app a storm loaded, by the hash of the bundle it is served under.
pub type Loaded = [(String, App)];

/// Each app's control actor, by its runtime name, with the hash of the bundle its app was loaded under there.
pub type ServedAt = [(String, String)];

/// What a real observer of the run can see at one moment.
pub struct Observed<'a> {
    world: &'a World<'a>,
    heard: &'a [Heard],
    asking: Option<&'a Heard>,
    actors: &'a [String],
    apps: &'a Loaded,
    served: &'a ServedAt,
}

impl<'a> Observed<'a> {
    #[must_use]
    pub const fn of(
        world: &'a World<'a>,
        (heard, asking): (&'a [Heard], Option<&'a Heard>),
        actors: &'a [String],
        (apps, served): (&'a Loaded, &'a ServedAt),
    ) -> Self {
        Self {
            world,
            heard,
            asking,
            actors,
            apps,
            served,
        }
    }

    /// The run's clock.
    #[must_use]
    pub fn now_ms(&self) -> u64 {
        self.world.elapsed_ms()
    }

    /// The time now on a clock with no skew, which each node's own clock is within the stated skew of.
    #[must_use]
    pub fn wall_ms(&self) -> u64 {
        self.world.wall_ms()
    }

    /// The nodes there are.
    #[must_use]
    pub fn nodes(&self) -> Vec<u64> {
        self.world.nodes().iter().map(temper_sim::NodeView::id).collect()
    }

    /// Each actor a client has asked of, by its runtime name: its tenant's and app's scope, then the name its app's door
    /// gives it (`t<tenant>-a<app>-<Set>-<id>`), as `temper_kernel::scope::mint_running` reads it.
    #[must_use]
    pub const fn actors(&self) -> &[String] {
        self.actors
    }

    /// Each actor this node has a place for now, by its runtime name: a message's receiver among them, which no client
    /// may have asked of.
    #[must_use]
    pub fn held(&self, node: u64) -> Vec<String> {
        let nodes = self.world.nodes();
        nodes
            .iter()
            .find(|view| view.id() == node)
            .map_or_else(Vec::new, temper_sim::NodeView::actors)
    }

    /// Each ask the one client has finished, and how its last try ended.
    #[must_use]
    pub const fn heard(&self) -> &[Heard] {
        self.heard
    }

    /// Every request the one client has sent, in order, the one it is asking now last, with nothing heard of it yet:
    /// what an observer of the client sees, answered or not.
    #[must_use]
    pub fn sent(&self) -> Vec<&Heard> {
        self.heard.iter().chain(self.asking).collect()
    }

    /// The app a bundle of this hash is, as the storm loaded it.
    #[must_use]
    pub fn app_of(&self, bundle: &str) -> Option<&App> {
        app_of(self.apps, bundle)
    }

    /// The app this actor is one of, as the storm loaded it at that app's place: what a caller knows of what it asks,
    /// where no commit names a bundle (a refused first move's actor has none).
    #[must_use]
    pub fn app_served(&self, actor: &str) -> Option<&App> {
        app_served(self.apps, self.served, actor)
    }

    /// Each actor this node holds now, by its runtime name: each its status reports it serves (S-CLUSTER-07) at the epoch
    /// the bucket's owner record names, so the one node the runtime says owns it.
    #[must_use]
    pub fn holding(&self, node: u64) -> Vec<String> {
        let nodes = self.world.nodes();
        let Some(view) = nodes.iter().find(|view| view.id() == node) else {
            return vec![];
        };
        let owns = |actor: &str, epoch: u64| self.world.owner_epoch(actor) == Some(epoch);
        let holds = view.actor_reports().into_iter().filter(|report| match report.holding {
            Holding::Serving { epoch } => owns(&report.actor, epoch),
            Holding::NotHeld | Holding::InItsHook | Holding::OnItsWay => false,
        });
        holds.map(|report| report.actor).collect()
    }

    /// The change files the bucket holds for this actor.
    #[must_use]
    pub fn bucket_files(&self, actor: &str) -> Vec<StoredFile> {
        self.world.stored_files(actor)
    }

    /// This node's log of this actor as it serves it, each row by the key it is under and the commit it holds: `None`
    /// if the node holds no such log now.
    pub fn served_log(&self, node: u64, actor: &str) -> Result<Option<ServedLog>, String> {
        let nodes = self.world.nodes();
        let Some(view) = nodes.iter().find(|view| view.id() == node) else {
            return Ok(None);
        };
        let Some(rows) = view.rows(actor, LOG_PREFIX)? else {
            return Ok(None);
        };
        let mut log = vec![];
        for (key, row) in rows {
            let commit = CommitRecord::from_row(&row)
                .map_err(|why| format!("{actor} on node {node}: a row of its log does not read: {why:?}"))?;
            log.push((key, commit));
        }
        Ok(Some(log))
    }

    /// This node's rows of this actor's log as it serves them, undecoded: `Err` if the node's read of them fails, and
    /// `None` if the node holds no such log now.
    pub fn served_rows(&self, node: u64, actor: &str) -> temper_sim::Rows {
        let nodes = self.world.nodes();
        let Some(view) = nodes.iter().find(|view| view.id() == node) else {
            return Ok(None);
        };
        view.rows(actor, LOG_PREFIX)
    }

    /// This node's rows of this actor's log as it serves them, undecoded, for an invariant to judge: `None` if the node
    /// holds no such log now (an actor that has left the node holds none), and `None` too if the read failed for a
    /// cause that is the storm's own fault on this node at this step and says nothing of what the log holds, which a
    /// later step reads again: the disk refused it (the storage's own `DiskRefused`) while the run's record says a
    /// drawn `DiskReadsFail` has this node's reads fail, or the storage failed it on a disk the run's record says a
    /// fault changed where it lay. Any other failure is `Err`, for the invariant to break on, and a lock a handler's
    /// panic poisoned always is, on any disk, since a handler's panic is a bug.
    pub fn log_rows(&self, node: u64, actor: &str) -> Result<Option<Vec<temper_kernel::Row>>, String> {
        let nodes = self.world.nodes();
        let Some(view) = nodes.iter().find(|view| view.id() == node) else {
            return Ok(None);
        };
        let unread = |failure: &StoreFailure| format!("{actor} on node {node}: its log does not read: {failure}");
        match view.rows_or_failure(actor, LOG_PREFIX) {
            Ok(rows) => Ok(rows),
            Err(ReadFailed::Poisoned(failure)) => Err(unread(&failure)),
            Err(ReadFailed::Storage(failure))
                if (failure.kind == StoreFailureKind::DiskRefused && self.world.reads_failing(node))
                    || self.world.disk_damaged(node) =>
            {
                Ok(None)
            }
            Err(ReadFailed::Storage(failure)) => Err(unread(&failure)),
        }
    }

    /// As [`Self::log_rows`], each row by the key it is under and the commit it holds, as [`Self::served_log`] gives
    /// them: a row that does not decode is `Err`.
    pub fn log(&self, node: u64, actor: &str) -> Result<Option<ServedLog>, String> {
        let Some(rows) = self.log_rows(node, actor)? else {
            return Ok(None);
        };
        let mut log = vec![];
        for (key, row) in rows {
            let commit = CommitRecord::from_row(&row)
                .map_err(|why| format!("{actor} on node {node}: a row of its log does not read: {why:?}"))?;
            log.push((key, commit));
        }
        Ok(Some(log))
    }

    /// A fault has changed this node's own disk where it lay, so what its database shows says nothing of what a commit
    /// left (the simulator's assertion library reads no rows from it either).
    #[must_use]
    pub fn disk_damaged(&self, node: u64) -> bool {
        self.world.disk_damaged(node)
    }

    /// The key a log keeps the commit at this position under.
    #[must_use]
    pub fn log_key(position: u64) -> Vec<u8> {
        log_key(position)
    }
}

impl Sees for Observed<'_> {
    fn nodes(&self) -> Vec<u64> {
        Observed::nodes(self)
    }
    fn held(&self, node: u64) -> Vec<String> {
        Observed::held(self, node)
    }
    fn holding(&self, node: u64) -> Vec<String> {
        Observed::holding(self, node)
    }
    fn served_log(&self, node: u64, actor: &str) -> Result<Option<ServedLog>, String> {
        Observed::served_log(self, node, actor)
    }
    fn disk_damaged(&self, node: u64) -> bool {
        Observed::disk_damaged(self, node)
    }
    fn heard(&self) -> &[Heard] {
        Observed::heard(self)
    }
    fn sent(&self) -> Vec<&Heard> {
        Observed::sent(self)
    }
    fn app_of(&self, bundle: &str) -> Option<&App> {
        Observed::app_of(self, bundle)
    }
    fn app_served(&self, actor: &str) -> Option<&App> {
        Observed::app_served(self, actor)
    }
    fn wall_ms(&self) -> u64 {
        Observed::wall_ms(self)
    }
}

/// What an observer saw of one node, as plain data.
#[derive(Clone, Debug)]
struct NodeSeen {
    id: u64,
    held: Vec<String>,
    holding: Vec<String>,
    disk_damaged: bool,
    /// Each log the snapshot read of this node, by the name it was asked under, and how the read came out.
    logs: BTreeMap<String, Result<Option<ServedLog>, String>>,
}

/// What an observer saw of a run once its quiet phase was over, as plain data: every read an invariant may make, made
/// once, with no handle to the simulator or its world (checks/dst-guards holds it so), so a look at it takes no step.
/// It reads each node's log of every actor it can name: each the node has a place for or holds, each a client asked
/// of, and each app's control actor.
#[derive(Clone, Debug)]
pub struct Snapshot {
    each_node: Vec<NodeSeen>,
    heard: Vec<Heard>,
    asking: Option<Heard>,
    apps: Vec<(String, App)>,
    served: Vec<(String, String)>,
    wall_ms: u64,
    /// The run's seed, the transition it was taken at, and the run's trace so far, for a failure it shows.
    pub seed: u64,
    pub transition: usize,
    pub trace: String,
}

impl Snapshot {
    /// What this observer sees now, read once, with the run's seed, the transition it is at and its trace so far.
    #[must_use]
    pub fn of(seen: &Observed<'_>, (seed, transition, trace): (u64, usize, String)) -> Self {
        let named = |node: u64| {
            let mut names: BTreeSet<String> = seen.held(node).into_iter().collect();
            names.extend(seen.holding(node));
            names.extend(seen.actors().iter().cloned());
            names.extend(seen.served.iter().map(|(control, _)| control.clone()));
            names
        };
        let each_node = seen
            .nodes()
            .into_iter()
            .map(|id| NodeSeen {
                id,
                held: seen.held(id),
                holding: seen.holding(id),
                disk_damaged: seen.disk_damaged(id),
                logs: named(id)
                    .into_iter()
                    .map(|name| {
                        let log = seen.served_log(id, &name);
                        (name, log)
                    })
                    .collect(),
            })
            .collect();
        Self {
            each_node,
            heard: seen.heard.to_vec(),
            asking: seen.asking.cloned(),
            apps: seen.apps.to_vec(),
            served: seen.served.to_vec(),
            wall_ms: seen.wall_ms(),
            seed,
            transition,
            trace,
        }
    }

    fn node(&self, node: u64) -> Option<&NodeSeen> {
        self.each_node.iter().find(|seen| seen.id == node)
    }
}

impl Sees for Snapshot {
    fn nodes(&self) -> Vec<u64> {
        self.each_node.iter().map(|seen| seen.id).collect()
    }
    fn held(&self, node: u64) -> Vec<String> {
        self.node(node).map_or_else(Vec::new, |seen| seen.held.clone())
    }
    fn holding(&self, node: u64) -> Vec<String> {
        self.node(node).map_or_else(Vec::new, |seen| seen.holding.clone())
    }
    fn served_log(&self, node: u64, actor: &str) -> Result<Option<ServedLog>, String> {
        let Some(seen) = self.node(node) else {
            return Ok(None);
        };
        seen.logs.get(actor).cloned().unwrap_or_else(|| {
            Err(format!(
                "{actor} on node {node}: the snapshot at the run's end read no log of it"
            ))
        })
    }
    fn disk_damaged(&self, node: u64) -> bool {
        self.node(node).is_some_and(|seen| seen.disk_damaged)
    }
    fn heard(&self) -> &[Heard] {
        &self.heard
    }
    fn sent(&self) -> Vec<&Heard> {
        self.heard.iter().chain(self.asking.as_ref()).collect()
    }
    fn app_of(&self, bundle: &str) -> Option<&App> {
        app_of(&self.apps, bundle)
    }
    fn app_served(&self, actor: &str) -> Option<&App> {
        app_served(&self.apps, &self.served, actor)
    }
    fn wall_ms(&self) -> u64 {
        self.wall_ms
    }
}

/// The app a bundle of this hash is, among those the storm loaded.
fn app_of<'a>(apps: &'a Loaded, bundle: &str) -> Option<&'a App> {
    apps.iter().find(|(hash, _)| hash == bundle).map(|(_, app)| app)
}

/// The app this actor is one of, by the bundle the storm loaded at its app's place.
fn app_served<'a>(apps: &'a Loaded, served: &ServedAt, actor: &str) -> Option<&'a App> {
    let Ok(RunningScope::Actor(actor)) = mint_running(actor) else {
        return None;
    };
    let control = format!("{}{CONTROL_ACTOR}", actor.app().app_key_prefix());
    let (_, bundle) = served.iter().find(|(named, _)| *named == control)?;
    app_of(apps, bundle)
}
