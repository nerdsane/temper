//! covers = ["S-DOOR-03"]
//! route = "dst"
//!
//! The vault is recoverable with the backup. In v1 the vault key lived only on a volume, so a restore could not decrypt,
//! and secret changes left no log (TEMPER-META:206). Here every value is written under the seed's faults, each by a
//! vault that keeps nothing, and then each node in turn goes with its disk: with all three lost one after another,
//! what the platform log says of each key is still there, at its version, and a new vault with only the store and the
//! cluster's root key opens each value. Under any other root key it does not open, and fails closed. Each write has a
//! commit that names it, so no value is on the store that no log knows of. A node lost at the seed's own time is among
//! the faults the writes and first reads run under. The losses in turn come after those faults end, so each is sure to
//! land on a node that is up, and the store's own faults stay on through them.
use super::world::{Canary, Going, Run, Written, holds, person, run_with};
use crate::Ending;
use temper_egress::vault::VaultFailed;
use temper_kernel::outside::OutsideChange;

const KEYS: usize = 3;

fn scenario(run: &mut Run) -> Going<()> {
    let tenant = run.tenant("acme")?;
    let app = run.app(&tenant, "records")?;
    let ann = person("ann", &tenant.people);
    let mut written: Vec<(String, Canary, Written)> = vec![];
    for at in 0..KEYS {
        let handle = format!("key_{at}");
        let value = Canary::drawn(&mut run.rng, &handle);
        run.never_lets_out(&value);
        let wrote = run.write_key(&ann, &app, (None, &handle), 0, &value)?;
        written.push((handle, value, wrote));
    }

    for (handle, value, wrote) in &written {
        run.opens_as(wrote, handle, value)?;
    }
    run.faults_over()?;
    for node in [1, 2, 3] {
        run.loses(node)?;
        for (handle, value, wrote) in &written {
            holds(run.version_read(&app, None, handle)? == wrote.version, || {
                format!("after node {node} was lost, the log's version of {handle} is not its last write's")
            })?;
            run.opens_as(wrote, handle, value)?;
        }
    }

    // Under any other root key, nothing opens.
    let (handle, _, wrote) = &written[0];
    let mut other_root = [0; 32];
    for byte in &mut other_root {
        *byte = u8::try_from(run.rng.choose(256)).unwrap_or(0);
    }
    let vault = run.vault_under(other_root);
    let failed = run.does_not_open(&vault, (&wrote.key, wrote.version), "its root key is another")?;
    holds(failed == VaultFailed::DoesNotOpen, || {
        format!("{handle} under another root key said {failed:?}")
    })?;

    // The log knows every value the store holds.
    let commits = run.commits(&tenant.log)?;
    for (handle, _, wrote) in &written {
        let names_it = commits.iter().any(|commit| {
            commit.position == wrote.version
                && commit.outside_changes().is_ok_and(|changes| {
                    changes
                        .iter()
                        .any(|one| matches!(one.change(), OutsideChange::VaultSealed { key } if *key == wrote.key))
                })
        });
        holds(names_it, || format!("no commit names the write of {handle}"))?;
    }
    run.look_at_everything()
}

pub fn run(seed: u64) -> Ending {
    run_with(seed, scenario)
}
