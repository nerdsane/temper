# Results of the platform model

Run on a the upstream team workspace at commit `96acf22f`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 113,724 | 711,505 | 22 | 3.1 | 7 hold | none |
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
