# Results of the roll model

Run on a the upstream team workspace at commit `96acf22f`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 51 | 130 | 10 | 0.0 | 7 hold | `a_rollback_runs_before_a_new_kind`, `a_node_joins` |
| `--size=rollback` | 99 | 271 | 12 | 0.0 | 7 hold | `a_node_joins` |
| `--size=join` | 51 | 126 | 10 | 0.0 | 7 hold | `a_rollback_runs_before_a_new_kind` |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `default` | `no_node_stops_holding_an_actor` | 1 | 6 |
| `default` | `at_most_one_node_is_down` | 2 | 19 |
| `default` | `no_node_holds_what_it_cannot_read` | 1 | 16 |
| `default` | `every_two_running_nodes_can_talk` | 2 | 13 |
| `rollback` | `no_older_release_starts_on_what_it_cannot_read` | 9 | 103 |
| `join` | `each_member_has_a_journaled_join` | 1 | 11 |

6 rules taken out, 0 not as required.
