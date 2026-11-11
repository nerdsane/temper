//! What a node says of itself for a status (S-CLUSTER-07), from what its runtime says of each actor it has a place for
//! and what its board says each app is served under, as a node's shell reads them.

use temper_kernel::commit::Serving;
use temper_kernel::control::ControlReply;
use temper_kernel::start::{Holding, NodeStarts, StoreSaid};
use temper_kernel::status::{AppServed, Placed};
use temper_kernel::{NodeRow, Row};

use crate::pointers::BoardApp;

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

/// Each app this node's program serves, and what under: the pointer it adopted, as the reply that named it, which the
/// board keeps under the app's own prefix. A row that doesn't read as a pointer says nothing.
#[must_use]
pub fn served_on_board(board: &[Row]) -> Vec<AppServed> {
    board
        .iter()
        .filter_map(|(key, value)| {
            let app = BoardApp::in_key(key, NodeRow::Pointer)?;
            let Ok(ControlReply::Pointer { bundle, position }) = ControlReply::from_bytes(value) else {
                return None;
            };
            Some(AppServed {
                actors: app.prefix().to_owned(),
                serving: Serving {
                    bundle,
                    control_position: position,
                },
            })
        })
        .collect()
}

/// How one start ended, as the runtime tells a node's program, told to this life's starts. A failure the store reports
/// as its own is the store's, and any other the hook's.
pub fn start_ended(starts: &mut NodeStarts, (actor, epoch): (&str, u64), ended: Result<&[u8], (StoreSaid, &str)>) {
    match ended {
        Ok(said) => starts.hook_said(actor, epoch, said),
        Err((StoreSaid::Other, said)) => starts.hook_failed(actor, epoch, said),
        Err((said @ (StoreSaid::FileUnreadable | StoreSaid::DiskRefused), _)) => {
            starts.store_failed(actor, epoch, said);
        }
    }
}
