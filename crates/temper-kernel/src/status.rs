//! One typed status per app, and what a cluster says of itself (S-CLUSTER-07): what a node reports of what it holds, and
//! what an app's state comes to from every node's word. A status is no log line and no free text. Each word of it is one
//! of these types, and [`KernelCommit`] has no way to say it does not know. None of it is a fact of any log, so reading
//! it adds no move. A read of an app none of whose actors its node holds asks its control actor what that actor's node
//! has adopted, which loads that actor. What a node reports dies with it, and each node's own is the only word on it.
//!
//! An app's state goes by the latest start of each of its actors, whichever node ran it, since a node keeps the word of
//! a start it ran for as long as it lives, and that actor may have moved on.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::encoding::write_u64;

use crate::commit::Serving;
use crate::control::CONTROL_ACTOR;
use crate::log::Reader;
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
    /// What this actor's confirmed commits have missed on this node, over all its starts here.
    pub missed: MissesHeard,
}

/// Something a record actor's commit was due to do and did not, though the move committed: told to the operator by its
/// node's status and log, since nothing else would show it (S-CLUSTER-07).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missed {
    /// The commit at `position` was due a checkpoint and stored none, nor took anything out, since the dedup entry at
    /// `head_at` has its chain head in no row it could read and no checkpoint before it kept (S-LOG-10, S-LOG-07).
    CheckpointSkipped { position: u64, head_at: u64 },
    /// The checkpoint the commit at `position` stored took out no commit before it, since no file its store keeps
    /// outside the node held them all yet (S-LOG-10, t-v2-delete-starts-a-file): they wait for one. `rows` is how many
    /// of them the trim before that gate took out here, while the newest was in no file, so at most this many were lost
    /// to it. Its node says it by the actor's app alone and counts it for no actor.
    TrimWaited { position: u64, rows: u64 },
}

impl Missed {
    /// How a status names its kind.
    pub const fn word(self) -> &'static str {
        match self {
            Self::CheckpointSkipped { .. } => "checkpoint_skipped",
            Self::TrimWaited { .. } => "trim_waited",
        }
    }

    /// Its one form, its kind's byte first, which a node is told it by with its commit, and nothing stores.
    pub fn to_bytes(self) -> Vec<u8> {
        let (kind, position, second) = match self {
            Self::CheckpointSkipped { position, head_at } => (b'c', position, head_at),
            Self::TrimWaited { position, rows } => (b'w', position, rows),
        };
        let mut out = alloc::vec![kind];
        write_u64(position, &mut out);
        write_u64(second, &mut out);
        out
    }

    /// Reads that form back, or nothing from bytes of any other.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let mut reader = Reader::over(bytes);
        let kind = reader.byte().ok()?;
        let position = reader.number().ok()?;
        let second = reader.number().ok()?;
        reader.finished().ok()?;
        match kind {
            b'c' => Some(Self::CheckpointSkipped {
                position,
                head_at: second,
            }),
            b'w' => Some(Self::TrimWaited { position, rows: second }),
            _ => None,
        }
    }
}

/// What a node has heard an actor's confirmed commits miss, over all its starts there (S-CLUSTER-07): the latest, and
/// how many. It dies with the process, as the rest of what a node reports does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MissesHeard {
    pub latest: Option<Missed>,
    pub count: u64,
}

impl MissesHeard {
    /// One more confirmed commit missed this.
    pub const fn heard(&mut self, missed: Missed) {
        self.latest = Some(missed);
        self.count = self.count.saturating_add(1);
    }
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
    /// How this life's wait for an older life of the node stands for the app, once it was asked for a deploy's answer:
    /// none before that (S-EVOLVE-03).
    pub older_life: Option<OlderLife>,
}

/// How a node's wait for an older life of it stands for one app (S-EVOLVE-03): the barrier waits until no write an
/// older life signed can still land, and until the work open at the latest swap has ended, so a status says which of
/// the two it waits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OlderLife {
    /// How long until no write an older life of the node signed can still land, in milliseconds: 0 once none can. It is
    /// one wait for the node's life, the same for every app.
    pub left_ms: u64,
    /// The actors whose work open at the latest swap has yet to end, which the barrier waits for as well.
    pub older_work: u64,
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

/*@ data { @*/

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

/*@ } @*/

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
    /// Each actor whose confirmed commits missed something on the node with the latest word on it, by its name under
    /// its app.
    pub missed_actors: Vec<(String, MissesHeard)>,
    /// The bundle it serves: the latest any node's program names for it, or none if no node's does.
    pub bundle: Option<String>,
    /// The latest position of its control log that every node holding any of its actors serves under, which is what a
    /// deploy's caller waits for (S-EVOLVE-03, decision 191 (o)): none while one of them serves none of its bundles,
    /// or while no node serves it at all. A node that holds none of its actors decides nothing for it, so it doesn't
    /// count. With none holding any, what the node holding its control actor has adopted, if the read asked it
    /// (decision 198 (d)): never a position no node has adopted. Every node means every node whose report the reading
    /// is given: a status read gives the answering node's alone (`temper_api::shell::ShellsNode::reports`), named in its
    /// `nodes`, so there it says what that node serves under and nothing of the rest of the cluster (DST findings 296:
    /// a node that read 6 here while another, holding only counters, served under 3).
    pub adopted_through: Option<u64>,
    /// The earliest timer any node knows of among its actors. An actor no node holds has none to say.
    pub next_due_ms: Option<u64>,
    /// Each node that holds any of its actors.
    pub holders: Vec<NodeCommit>,
    /// How the first node that says so looks at an older life of it for this app: on a status read, the answering
    /// node's alone, as `adopted_through` is.
    pub older_life: Option<OlderLife>,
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

/*@ verus! { @*/

/// What an app's state is read from: what its control actor's latest ended start says, whether that actor is loaded,
/// and whether any of its actors is loaded or on its way, each by the latest word on it.
#[derive(Clone, Copy)]
struct AppSeen {
    control: AppStatus,
    control_loaded: bool,
    any_loaded: bool,
    any_on_its_way: bool,
}

/// How an app stands (S-CLUSTER-07): failed once its control actor has failed (S-TENANT-05); otherwise ready once its
/// control actor is loaded (S-CLUSTER-03), serving while some of its actors are loaded and its control actor is not,
/// starting while something of it is under way and none is loaded, and asleep while none is loaded or on its way.
fn state_from(seen: AppSeen) -> AppState /*@ named state @*/
/*@
    ensures
        (state is Failed) == (seen.control is Failed),
        state matches AppState::Failed { why } ==> seen.control == (AppStatus::Failed { why }),
        (state is Ready) == (!(seen.control is Failed) && seen.control_loaded),
        (state is Serving) == (!(seen.control is Failed) && !seen.control_loaded && seen.any_loaded),
        (state is Starting) == (!(seen.control is Failed) && !seen.control_loaded && !seen.any_loaded
            && seen.any_on_its_way),
        (state is Asleep) == (!(seen.control is Failed) && !seen.control_loaded && !seen.any_loaded
            && !seen.any_on_its_way),
@*/
{
    if let AppStatus::Failed { why } = seen.control {
        return AppState::Failed { why };
    }
    if seen.control_loaded {
        return AppState::Ready;
    }
    if seen.any_loaded {
        return AppState::Serving;
    }
    if seen.any_on_its_way {
        return AppState::Starting;
    }
    AppState::Asleep
}

/*@ } @*/

fn state_of(latest: &BTreeMap<&str, &ActorReport>) -> AppState {
    let control = latest.get(CONTROL_ACTOR);
    state_from(AppSeen {
        control: app_status_of(control.map(|one| (one.start, one.epoch))),
        control_loaded: control.is_some_and(|one| one.is_loaded()),
        any_loaded: latest.values().any(|one| one.is_loaded()),
        any_on_its_way: latest.values().any(|one| one.is_on_its_way()),
    })
}

/// What this node's program serves the app each of whose actors' names starts with `actors` under, if it serves it.
fn served_on<'a>(node: &'a NodeReport, actors: &str) -> Option<&'a Serving> {
    node.apps
        .iter()
        .find(|app| app.actors == actors)
        .map(|app| &app.serving)
}

/// Whether this node holds any of the actors whose names start with `actors`.
pub fn holds_any_of(node: &NodeReport, actors: &str) -> bool {
    let held = |one: &ActorReport| one.actor.starts_with(actors) && !matches!(one.holding, Holding::NotHeld);
    node.actors.iter().any(held)
}

/// What every node's word comes to for the app each of whose actors' names starts with `actors`, with what the node
/// holding its control actor has adopted of its pointer, if that was asked (S-CLUSTER-07).
pub fn reading_of<'a>(actors: &str, nodes: &'a [NodeReport], adopted: Option<&'a Serving>) -> AppReading {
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
    let missed = latest.iter().filter(|(_, one)| one.missed.latest.is_some());
    let missed_actors = missed.map(|(under, one)| (String::from(*under), one.missed)).collect();
    let holds_any = |node: &&NodeReport| holds_any_of(node, actors);
    let holders = nodes
        .iter()
        .filter(holds_any)
        .map(|node| NodeCommit {
            node: node.node,
            commit: node.commit.clone(),
        })
        .collect();
    let served_by = |node: &'a NodeReport| served_on(node, actors);
    let latest_served = nodes
        .iter()
        .filter_map(served_by)
        .max_by_key(|serving| serving.control_position);
    // Each node that holds any of its actors, by what it serves the app under. With none holding any, the later of what
    // the node holding its control actor has adopted, if that was asked, both its bundle and its position, and none at
    // position zero, where nothing is deployed, and the latest any of these nodes serves; or else that latest. Each is a
    // reply of the control actor's that a node adopted, so neither names a position its log has not recorded (decision
    // 221: a node a status wait is held on adopts for it, DST-FINDINGS 282).
    let held_under: Vec<Option<u64>> = nodes
        .iter()
        .filter(holds_any)
        .map(|node| served_by(node).map(|serving| serving.control_position))
        .collect();
    let named = match adopted {
        Some(adopted) if held_under.is_empty() => Some(adopted)
            .filter(|one| one.control_position > 0)
            .into_iter()
            .chain(latest_served)
            .max_by_key(|serving| serving.control_position),
        Some(_) | None => latest_served,
    };
    let bundle = named.map(|serving| serving.bundle.clone());
    let adopted_through = if held_under.is_empty() {
        named.map(|serving| serving.control_position)
    } else {
        let positions: Option<Vec<u64>> = held_under.into_iter().collect();
        positions.and_then(|positions| positions.into_iter().min())
    };
    AppReading {
        state: state_of(&latest),
        failed_actors,
        missed_actors,
        bundle,
        adopted_through,
        next_due_ms: latest.values().filter_map(|one| one.next_due_ms).min(),
        holders,
        older_life: nodes
            .iter()
            .flat_map(|node| &node.apps)
            .filter(|app| app.actors == actors)
            .find_map(|app| app.older_life),
    }
}

/// Whether a cluster of these nodes is durable.
pub fn cluster_is_durable(nodes: &[NodeReport]) -> bool {
    !nodes.is_empty() && nodes.iter().all(|node| node.durability == Durability::Durable)
}
