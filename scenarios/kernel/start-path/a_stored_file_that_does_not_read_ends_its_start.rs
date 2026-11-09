//! covers = ["S-TENANT-05", "S-CLUSTER-03"]
//! route = "dst"
//!
//! Why a start failed comes from what the runtime gives by type, and never from its words (C-05). A record's stored
//! files rot, so no restore of it can read them: its start ends as a corrupt record, the seed's faults say nothing else
//! of it, and the record beside it serves. A hook's error that only reads like a store's, which may hold a word its app
//! chose, says nothing of a store, and is a recovery that failed.
use super::starting::{Heard, NODES, Orders, PAST_ANY_LEASE_MS, Run, on_the_seam, read_of, scripted};
use crate::Ending;
use temper_kernel::outcome::ReadOutcome;
use temper_kernel::start::{Holding, NodeStarts, OperatorConfig, StartFailure, StartStatus};
use temper_sim::{Failure, Schedule};

type Script = Run<Orders>;

const ROTTED: &str = "rotted";
const BESIDE: &str = "beside-it";
/// A hook's errors that only read like what a store says: an app's own word in a timer's name, and each of the words a
/// file system, SQLite and the runtime have for what stops a store.
const ONLY_READS_LIKE_ONE: [&str; 5] = [
    "fully_paid is due at a time no seam takes",
    "No space left on device (os error 28)",
    "database or disk is full",
    "disk I/O error",
    "a stored file does not read: it holds a different file",
];

fn script(run: &mut Script) -> Result<(), Failure> {
    run.committed(NODES[0], ROTTED, "Open")?;
    run.committed(NODES[0], ROTTED, "Note")?;
    run.committed(NODES[1], BESIDE, "Open")?;

    run.every_node_dies()?;
    if run.sim.rot_stored_files(ROTTED) == 0 {
        return run.fail(format!(
            "{ROTTED} had no files in the bucket to rot, so nothing is tested"
        ));
    }
    run.heard.damaged(ROTTED, StartFailure::CorruptRecord);
    run.every_node_boots_after(PAST_ANY_LEASE_MS)?;

    let mut turns = Schedule::stream(run.seed, "asker");
    let from = NODES[turns.choose(NODES.len())];
    run.send_now(from, ROTTED, &read_of(ROTTED))?;
    run.send_now(from, BESIDE, &read_of(BESIDE))?;
    run.under_the_seeds_faults()?;

    run.ask_once(from, ROTTED, &read_of(ROTTED))?;
    let told = run.read(from, BESIDE)?;
    if !matches!(told, ReadOutcome::Found { .. }) {
        return run.fail(format!(
            "{BESIDE} stands beside a rotted record, and a read was told {told:?}"
        ));
    }
    let statuses = run.statuses(ROTTED);
    let corrupt = StartStatus::Failed {
        why: StartFailure::CorruptRecord,
    };
    if !statuses.iter().any(|(_, status)| *status == corrupt) {
        return run.fail(format!(
            "{ROTTED}'s stored files do not read, and the nodes say {statuses:?}"
        ));
    }

    let mut starts = NodeStarts::booted_on(&OperatorConfig::default());
    for (epoch, said) in (1..).zip(ONLY_READS_LIKE_ONE) {
        starts.hook_failed(ROTTED, epoch, said);
        let status = starts.status(ROTTED, Holding::NotHeld);
        let failed = StartStatus::Failed {
            why: StartFailure::RecoveryFailed,
        };
        if status != failed {
            return run.fail(format!("a hook that ended with {said:?} stands as {status:?}"));
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted::<Orders>(seed, on_the_seam(), Heard::holding_ready_to_its_word(), script)
}
