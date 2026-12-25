//! What a node says of itself for a status (S-CLUSTER-07), from what its runtime says of each actor it has a place for
//! and what its board says each app is served under, as a node's shell reads them.

use temper_ir::built_from;
use temper_kernel::commit::Serving;
use temper_kernel::control::ControlReply;
use temper_kernel::start::{Holding, StartEnded, StoreSaid};
use temper_kernel::status::{ActorReport, AppServed, Durability, KernelCommit, NodeReport, OlderLife, Placed};
use temper_kernel::{NodeRow, Row};

use crate::pointers::BoardApp;

/// What an operator named as a node's kernel commit, when it is no commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotACommit;

/// The kernel commit a node says it runs (S-CLUSTER-07): what a release stamped into it, or else what its operator
/// names, for a development build. With neither it names none, and gives no status.
pub fn kernel_commit(operator: Option<&str>) -> Result<Option<KernelCommit>, NotACommit> {
    let stamped = built_from::stamped().map(|from| from.commit);
    match stamped.or(operator) {
        Some(commit) => KernelCommit::parse(commit).map(Some).ok_or(NotACommit),
        None => Ok(None),
    }
}

/// How a node holds one actor, by what its runtime says of it: the epoch of its activation there if it has one, whether
/// that activation serves, and whether its activation hook is running; with its earliest timer if the node knows it.
#[must_use]
pub fn placed(
    actor: String,
    epoch: Option<u64>,
    (serving, in_its_hook): (bool, bool),
    next_due_ms: Option<u64>,
) -> Placed {
    let holding = match epoch {
        Some(epoch) if serving => Holding::Serving { epoch },
        _ if in_its_hook => Holding::InItsHook,
        _ => Holding::OnItsWay,
    };
    Placed {
        actor,
        holding,
        epoch,
        next_due_ms,
    }
}

/// Each app this node's program serves a bundle of, and what under: the pointer it adopted, as the reply that named it,
/// which the board keeps under the app's own prefix. A row that doesn't read as a pointer, or stands retired
/// (`ControlReply::Retired`, S-TENANT-09), says nothing.
#[must_use]
pub fn served_on_board(board: &[Row]) -> Vec<AppServed> {
    board
        .iter()
        .filter_map(|(key, value)| {
            let app = BoardApp::in_key(key, NodeRow::Pointer)?;
            let reply = ControlReply::from_bytes(value).ok()?;
            if matches!(reply, ControlReply::Retired { .. }) {
                return None;
            }
            let (bundle, position) = reply.pointer_named()?;
            // Nothing is deployed at position zero: the app serves no bundle yet.
            if position == 0 {
                return None;
            }
            Some(AppServed {
                actors: app.prefix().to_owned(),
                serving: Serving {
                    bundle: bundle.to_owned(),
                    control_position: position,
                },
                older_life: None,
            })
        })
        .collect()
}

/// Each app prefix whose pointer on this node's board stands retired (`ControlReply::Retired`, S-TENANT-09).
#[must_use]
pub fn retired_on_board(board: &[Row]) -> Vec<String> {
    board
        .iter()
        .filter_map(|(key, value)| {
            let app = BoardApp::in_key(key, NodeRow::Pointer)?;
            let reply = ControlReply::from_bytes(value).ok()?;
            matches!(reply, ControlReply::Retired { .. }).then(|| app.prefix().to_owned())
        })
        .collect()
}

/// What a node says of itself to a status that reads these apps (S-CLUSTER-07), as its shell answers one: each actor of
/// theirs it reports, and each app its board says it serves, under the kernel commit it runs. It knows only itself, as
/// the node transport carries no status between nodes, and no operator says yet whether its bucket outlives a machine,
/// so it says it sits on one (docs/NOT-WIRED.md).
#[must_use]
pub fn node_report(
    node: u64,
    commit: KernelCommit,
    actors: impl IntoIterator<Item = ActorReport>,
    (apps, board): (&[String], &[Row]),
) -> NodeReport {
    let of_an_app = |one: &ActorReport| apps.iter().any(|prefix| one.actor.starts_with(prefix.as_str()));
    NodeReport {
        node,
        commit,
        durability: Durability::OnOneMachine,
        actors: actors.into_iter().filter(of_an_app).collect(),
        apps: served_on_board(board),
    }
}

/// This node's report, with how its pointer turns wait for an older life for each app it serves, by the app's key prefix
/// (`crate::pointers::PointerTurns::older_lives`).
#[must_use]
pub fn with_older_lives(mut report: NodeReport, looks: &[(String, OlderLife)]) -> NodeReport {
    for app in &mut report.apps {
        app.older_life = looks
            .iter()
            .find(|(prefix, _)| *prefix == app.actors)
            .map(|(_, look)| *look);
    }
    report
}

/// How one start ended, as the runtime tells a node's program: what its hook said, or a failure the store reports as its
/// own, which is the store's, or any other, which is the hook's.
#[must_use]
pub fn start_ended(epoch: u64, ended: Result<&[u8], (StoreSaid, &str)>) -> StartEnded {
    match ended {
        Ok(said) => StartEnded::of_hook(epoch, said),
        Err((StoreSaid::Other, said)) => StartEnded::hook_failed(epoch, said),
        Err((said @ (StoreSaid::FileUnreadable | StoreSaid::DiskRefused), _)) => StartEnded::store_failed(epoch, said),
    }
}
