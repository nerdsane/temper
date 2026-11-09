# Results of the node-core model

Run on a workspace at commit `327f7410f` (the model as it stands; later commits change only its documents), 9 November
2026, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end.
`checks/79-models-of-the-rest` pins the default size's words and state count, and the races.

## Searches

| Arguments | States | Generated | Depth | Seconds | Threads | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---:|---|---|
| `--size=default` | 1,729,992 | 6,099,064 | 37 | 49.6 | 4 | 9 hold | none |
| `--size=two-messages` | 564,408 | 1,854,174 | 30 | 17.8 | 6 | 9 hold | `the_timer_fires_and_is_durable`: the size has no timer |
| `--size=three-epochs` | 195,244 | 652,354 | 30 | 6.0 | 6 | 9 hold | `a_failed_run_is_rebuilt_and_the_next_commits`: the size has no failures |
| `--set MAX_TIME=4` | 4,579,343 | 16,783,927 | 39 | 106.8 | 6 | 9 hold | none |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Rule out | What fails | Steps | States searched |
|---|---|---:|---:|
| `one_run_at_a_time` | `at_most_one_live_run_on_a_node` | 7 | 2,916 |
| `a_failed_run_is_rebuilt` | `a_run_starts_from_its_database` | 6 | 1,552 |
| `an_old_run_s_result_changes_nothing` | `a_run_starts_from_its_database` | 10 | 20,251 |
| `a_closed_database_takes_no_commit` | `a_run_starts_from_its_database` | 13 | 76,724 |
| `reply_waits_for_the_check` | `every_ok_reply_is_durable` | 7 | 3,850 |
| `the_check_names_its_epoch` | `no_durable_commit_is_lost` | 14 | 118,503 |
| `checks_land_in_commit_order` | `no_durable_commit_is_lost` | 12 | 42,517 |
| `serve_only_within_the_lease` | `at_most_one_node_serves` | 4 | 426 |
| `take_only_a_lapsed_lease` | `at_most_one_node_serves` | 2 | 79 |
| `a_fence_refuses_only_what_never_ran` | `each_message_takes_effect_at_most_once` | 19 | 611,335 |
| `a_firing_consumes_its_arming_in_its_commit` | `each_arming_takes_effect_at_most_once` | 11 | 30,047 |
| `fire_only_when_due` | `no_timer_fires_before_its_time` | 3 | 215 |

12 rules taken out, 0 not as required.

## What the runs say

- `the_check_names_its_epoch`'s run: a holder whose lease ran out while its firing was out still lands that firing's
  commit and sends its check, and the next holder fires the same arming from the bucket. Only the bucket's conditional
  write keeps the second from being written over the first. The core cannot stop this itself: its run was out when the
  lease went, and the run's commit is a disk job already given.
- `a_fence_refuses_only_what_never_ran`'s run needs a check that passes after its node fenced the actor: the reply held
  for it must end unknown, or a caller sends again what the bucket already holds.
- `a_closed_database_takes_no_commit`'s run is an old run's commit landing on the node's disk after the node took the
  actor back under a new epoch, beneath the instance its new load built.
