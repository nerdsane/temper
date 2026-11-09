# The platform model

What's particular to the platform logs: a pair claimed across tenants, a rotation decided after its barrier, ids that never come back, a vault's compare-and-set and a cluster's one first start. That's S-LOG-11, S-AUTH-02, S-TENANT-09, S-DOOR-03 and S-CLUSTER-02. It is small, checked to a stated size, and proves nothing for any size.

`claims` holds what a fence does to a claim's steps, on a registry actor, and platform logs use those steps. Each commit here lands in one step.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `a_pair_is_claimed_from_the_clusters_log` | S-AUTH-02, S-LOG-11 | `a_pair_is_bound_in_one_tenant` |
| `a_binding_commits_only_holding_its_claim` | S-AUTH-02, S-COMMIT-04 | `no_binding_commits_with_no_claim_it_holds` |
| `a_rotation_waits_for_every_node` | S-POLICY-04, S-LOG-11 | `no_node_verifies_by_a_key_an_answered_rotation_replaced` |
| `a_decision_names_what_it_read` | S-LOG-11 | `each_decision_names_the_position_it_read` |
| `an_id_is_never_reused` | S-TENANT-09 | `no_id_is_given_twice` |
| `a_first_start_records_once` | S-CLUSTER-02 | `the_first_start_is_recorded_once` |
| `a_vault_key_is_written_by_compare_and_set` | S-DOOR-03 | `no_vault_write_loses_another` |

`each_decision_names_the_position_it_read` and `no_vault_write_loses_another` read a ghost the rule's own branch sets, so those two say only that no other step gets there. The rules are the author's own. No plant agent has tried this model.

## What it leaves out

The fence, leases, what a credential verifies, who may do what in a platform log (a closed table in `platform.rs`, S-LOG-11's default), an app's delete, and readable names. `isolation` holds a delete's walls.

## How the code is tied

`crates/temper-kernel/src/platform.rs` holds `claim_pair`, and `a_pair_is_bound_in_one_tenant`, `a_rotated_key_stays_rotated`, `first_start_records_the_platform_issuer_once` and `ids_are_the_kernels_and_never_come_back` hold those rows on the real machine.

`models/platform-tie` walks this model against the real platform logs, `PlatformMachine` for the cluster's log and each tenant's and `NodeStarts` for a boot, and `checks/79-models-of-the-rest` runs it. It holds five rules there: `a_pair_is_claimed_from_the_clusters_log`, `a_decision_names_what_it_read`, `an_id_is_never_reused`, `a_first_start_records_once` and `a_vault_key_is_written_by_compare_and_set`, and with each taken out of the model a walk differs. Two it doesn't reach. `docs/NOT-WIRED.md` says a claim has no slot or attempt in its id, and nothing releases one, so `Abandon` here is ahead of the code and `a_binding_commits_only_holding_its_claim` isn't walked. A rotation is one commit, answered at once, so `Adopt` and `Answer` are ahead of it too and `a_rotation_waits_for_every_node` isn't walked. Its README says how each step is asked.

## Runs

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- races
```
