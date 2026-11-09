# Results of the refusal-counts model

Run on a the upstream team workspace at commit `96acf22f`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 1,058,510 | 6,134,981 | 36 | 16.7 | 6 hold | none |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `default` | `each_key_is_committed_once` | 9 | 9,288 |
| `default` | `at_most_one_commit_a_period` | 9 | 8,083 |
| `default` | `a_count_committed_is_the_count_refused` | 5 | 1,037 |
| `default` | `a_node_lets_go_only_of_what_a_commit_holds` | 3 | 98 |
| `default` | `nothing_is_committed_for_a_period_with_none` | 4 | 676 |

5 rules taken out, 0 not as required.
