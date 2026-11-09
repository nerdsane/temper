# Results of the chain-bound model

Run on a the upstream team workspace at commit `96acf22f`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 282,444 | 302,675 | 13 | 1.6 | 4 hold | `a_copy_comes_after_it_was_decided` |
| `--size=small` | 38,648 | 92,975 | 12 | 0.3 | 4 hold | `a_chain_of_sent_calls_runs_past_the_bound` |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `small` | `no_chain_passes_the_bound_between_outside_calls` | 4 | 917 |
| `default` | `no_chain_passes_the_bound_between_outside_calls` | 4 | 461 |
| `default` | `no_chain_passes_the_bound_between_outside_calls` | 4 | 441 |
| `default` | `no_follow_on_ends_with_nothing_journaled` | 4 | 441 |
| `default` | `no_chain_passes_the_bound_between_outside_calls` | 4 | 447 |
| `default` | `no_move_passes_the_fan_out` | 3 | 70 |
| `small` | `each_follow_on_is_decided_once` | 4 | 895 |

7 rules taken out, 0 not as required.
