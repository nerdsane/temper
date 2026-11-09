//! covers = ["S-TENANT-05", "S-CLUSTER-03"]
//! route = "dst"
//!
//! Why a start failed comes from what the runtime gives by type, and never from its words (C-05). A record's stored
//! files rot, so no restore of it can read them: its start ends as a corrupt record, the seed's faults say nothing else
//! of it, and the record beside it serves.
use super::starting::{Heard, NODES, Orders, PAST_ANY_LEASE_MS, Run, on_the_seam, read_of, scripted};
use crate::Ending;
use temper_kernel::outcome::ReadOutcome;
use temper_kernel::start::{StartFailure, StartStatus};
use temper_sim::{Failure, Schedule};

type Script = Run<Orders>;

const ROTTED: &str = "rotted";
const BESIDE: &str = "beside-it";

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

    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted::<Orders>(seed, on_the_seam(), Heard::holding_ready_to_its_word(), script)
}
