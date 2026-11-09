//! One typed status per app, and what a cluster says of itself (S-CLUSTER-07): what a node reports of what it holds, and
//! what an app's state comes to from every node's word. A status is no log line and no free text. Each word of it is one
//! of these types, and [`KernelCommit`] has no way to say it does not know. None of it is a fact of any log, so reading
//! it adds no move and wakes no actor. What a node reports dies with it, and each node's own is the only word on it.
//!
//! An app's state goes by the latest start of each of its actors, whichever node ran it, since a node keeps the word of
//! a start it ran for as long as it lives, and that actor may have moved on.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use crate::commit::Serving;
use crate::control::CONTROL_ACTOR;
use crate::start::{AppStatus, Holding, StartFailure, StartStatus, app_status_of};

/// The commit a node's kernel was built from: hex digits and nothing else, so no node can report `unknown`, and a node
/// with none to report does not start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KernelCommit(String);

impl KernelCommit {
    /// This text as a commit, if it is one.
    pub fn parse(text: &str) -> Option<Self> {
        let lower_hex = |digit: u8| digit.is_ascii_hexdigit() && !digit.is_ascii_uppercase();
        let is_one = !text.is_empty() && text.bytes().all(lower_hex);
        is_one.then(|| Self(String::from(text)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Whether what a node writes survives the loss of a machine (S-CLUSTER-01). A cluster is durable only if its operator
/// says its bucket is, on every node, so a cluster nobody has said this of is labelled not durable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Durability {
    /// Its bucket is a service that outlives any one machine.
    Durable,
    /// Its bucket sits on one machine, as local development runs it.
    OnOneMachine,
}

/// What a node's runtime says of one actor it has a place for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    pub actor: String,
    pub holding: Holding,
    /// The epoch of its activation here, if it has one.
    pub epoch: Option<u64>,
    /// The earliest timer this node knows it has.
    pub next_due_ms: Option<u64>,
}

/// One actor, as one node reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorReport {
    pub actor: String,
    pub holding: Holding,
    pub start: StartStatus,
    /// The epoch of its activation here or of its latest start here, which says whose word is the later.
    pub epoch: Option<u64>,
    pub next_due_ms: Option<u64>,
}

impl ActorReport {
    /// Its start has finished, and this activation serves.
    const fn is_loaded(&self) -> bool {
        matches!(self.holding, Holding::Serving { .. }) && matches!(self.start, StartStatus::Ready { .. })
    }

    /// Something of it is under way here.
    const fn is_on_its_way(&self) -> bool {
        !matches!(self.holding, Holding::NotHeld) && matches!(self.start, StartStatus::Starting)
    }
}

/// What a node's program serves one app under: the app by what each of its actors' names starts with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppServed {
    pub actors: String,
    pub serving: Serving,
}

/// All one node says of itself. It is asked of the node, and nothing stored holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeReport {
    pub node: u64,
    pub commit: KernelCommit,
    pub durability: Durability,
    pub actors: Vec<ActorReport>,
    pub apps: Vec<AppServed>,
}

/// How an app stands (S-CLUSTER-07).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppState {
    /// None of its actors is loaded.
    Asleep,
    /// Something of it is under way, and none of its actors is loaded yet.
    Starting,
    /// Some of its actors are loaded, and its control actor is not.
    Serving,
    /// Its control actor is loaded (S-CLUSTER-03).
    Ready,
    /// Its control actor has failed (S-TENANT-05).
    Failed { why: StartFailure },
}

impl AppState {
    /// How an answer says this.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Asleep => "asleep",
            Self::Starting => "starting",
            Self::Serving => "serving",
            Self::Ready => "ready",
            Self::Failed { .. } => "failed",
        }
    }
}

/// One actor of an app that has failed (S-TENANT-05), by its name under its app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorFailure {
    pub actor: String,
    pub why: StartFailure,
}

/// A node, by what it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeCommit {
    pub node: u64,
    pub commit: KernelCommit,
}

/// What every node's word comes to for one app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppReading {
    pub state: AppState,
    pub failed_actors: Vec<ActorFailure>,
    /// The bundle it serves: the latest any node's program names for it, or none if no node's does.
    pub bundle: Option<String>,
    /// The earliest timer any node knows of among its actors. An actor no node holds has none to say.
    pub next_due_ms: Option<u64>,
    /// Each node that holds any of its actors.
    pub holders: Vec<NodeCommit>,
}

/// The latest word on each of this app's actors, by its name under its app.
fn latest_of<'a>(actors: &str, nodes: &'a [NodeReport]) -> BTreeMap<&'a str, &'a ActorReport> {
    let mut latest: BTreeMap<&str, &ActorReport> = BTreeMap::new();
    let of_this_app = nodes.iter().flat_map(|node| &node.actors);
    for report in of_this_app {
        if let Some(under) = report.actor.strip_prefix(actors)
            && latest.get(under).is_none_or(|held| held.epoch <= report.epoch)
        {
            latest.insert(under, report);
        }
    }
    latest
}

fn state_of(latest: &BTreeMap<&str, &ActorReport>) -> AppState {
    let control = latest.get(CONTROL_ACTOR);
    if let AppStatus::Failed { why } = app_status_of(control.map(|one| (one.start, one.epoch))) {
        return AppState::Failed { why };
    }
    if control.is_some_and(|one| one.is_loaded()) {
        return AppState::Ready;
    }
    if latest.values().any(|one| one.is_loaded()) {
        return AppState::Serving;
    }
    if latest.values().any(|one| one.is_on_its_way()) {
        return AppState::Starting;
    }
    AppState::Asleep
}

/// What every node's word comes to for the app each of whose actors' names starts with `actors`.
pub fn reading_of(actors: &str, nodes: &[NodeReport]) -> AppReading {
    let latest = latest_of(actors, nodes);
    let failed_actors = latest
        .iter()
        .filter_map(|(under, one)| match one.start {
            StartStatus::Failed { why } => Some(ActorFailure {
                actor: String::from(*under),
                why,
            }),
            StartStatus::Starting | StartStatus::Ready { .. } => None,
        })
        .collect();
    let holds_any = |node: &&NodeReport| {
        let held = |one: &ActorReport| one.actor.starts_with(actors) && !matches!(one.holding, Holding::NotHeld);
        node.actors.iter().any(held)
    };
    let holders = nodes
        .iter()
        .filter(holds_any)
        .map(|node| NodeCommit {
            node: node.node,
            commit: node.commit.clone(),
        })
        .collect();
    let served = nodes.iter().flat_map(|node| &node.apps);
    let bundle = served
        .filter(|app| app.actors == actors)
        .max_by_key(|app| app.serving.control_position)
        .map(|app| app.serving.bundle.clone());
    AppReading {
        state: state_of(&latest),
        failed_actors,
        bundle,
        next_due_ms: latest.values().filter_map(|one| one.next_due_ms).min(),
        holders,
    }
}

/// Whether a cluster of these nodes is durable.
pub fn cluster_is_durable(nodes: &[NodeReport]) -> bool {
    !nodes.is_empty() && nodes.iter().all(|node| node.durability == Durability::Durable)
}
