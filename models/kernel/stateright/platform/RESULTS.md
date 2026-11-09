# Results of the platform model

Run on a workspace at commit `e8618871a`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 113,724 | 711,505 | 22 | 2.6 | 7 hold | none |
| `--size=claims` | 39 | 63 | 6 | 0.0 | 7 hold | `a_rotation_is_answered`, `a_node_is_behind_a_rotation_not_yet_answered` |
| `--size=rotation` | 12 | 19 | 6 | 0.0 | 7 hold | `one_tenant_binds_after_another_gave_up` |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `claims` | `a_pair_is_bound_in_one_tenant` | 4 | 61 |
| `claims` | `no_binding_commits_with_no_claim_it_holds` | 3 | 31 |
| `rotation` | `no_node_verifies_by_a_key_an_answered_rotation_replaced` | 3 | 19 |
| `rotation` | `each_decision_names_the_position_it_read` | 1 | 9 |
| `ids` | `no_id_is_given_twice` | 3 | 11 |
| `boots` | `the_first_start_is_recorded_once` | 2 | 6 |
| `vault` | `no_vault_write_loses_another` | 2 | 8 |

7 rules taken out, 0 not as required.

## Walked against the code

`models/platform-tie` walks this model's own source against the real platform logs on `main`, `PlatformMachine` for the cluster's log and each tenant's and `NodeStarts` for a boot, in `checks/79-models-of-the-rest`. That check passed on `workspace-temper-v2-4` at commit `2c8a3c9cb`, 9 November 2026, in 1,043 s for every model it runs, and the tie it built printed this there, in 105 s of wall clock on a shared machine. It passed again at `d99f7d9a1`, in 580 s, with the same line, and the tie takes its rules from the check from the commit that lands it:

```
platform-tie: 300 walks at each of ["default", "claims", "rotation", "ids", "boots", "vault"], 108000 steps, 600 claims and 784 refused while another held the pair, 492 bindings, 558 rotations, 6765 reads by the door, 1500 apps (1085 after a delete), 1800 tenants deleted, 600 first starts recorded and 600 boots after, 963 vault writes and 39 stale, the model and the machine at one on each, and each of ["a_pair_is_claimed_from_the_clusters_log", "a_decision_names_what_it_read", "an_id_is_never_reused", "a_first_start_records_once", "a_vault_key_is_written_by_compare_and_set"] taken out of the model makes a walk differ
```

Each guard those five stand for, taken out of `platform.rs` or `start.rs` on a scratch commit, made the walk exit 1 too. A first start's three guards had to go together: `AlreadyRecorded` alone out, the walk still agrees. The tie's README has the line each printed, both ways. `a_binding_commits_only_holding_its_claim` and `a_rotation_waits_for_every_node` aren't walked, since nothing on `main` releases a claim or waits for every node to adopt a rotation.

It found the model and the code at one on each step it walks, so nothing goes to `docs/DST-FINDINGS.md`. The model lets a deleted tenant go on binding, rotating and writing its vault, which its log refuses as `Gone`. The model leaves a delete's walls out on purpose, and `isolation` holds them, so this isn't a finding, and the walk takes no step of a deleted tenant.
