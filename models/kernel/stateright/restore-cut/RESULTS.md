# Results of the restore-cut model

Run on a the upstream team workspace at commit `96acf22f`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 431,394 | 1,075,388 | 16 | 3.6 | 5 hold | none |
| `--size=erasure` | 37,106 | 87,566 | 13 | 0.3 | 5 hold | `a_chain_of_move_backs_crosses_three_actors` |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `default` | `a_restore_keeps_all_that_the_move_back_allows` | 3 | 248 |
| `default` | `no_restored_move_rests_on_what_was_not_restored` | 3 | 399 |
| `default` | `a_restore_keeps_all_that_the_move_back_allows` | 4 | 1,677 |
| `default` | `a_loss_costs_at_most_one_interval_of_moves` | 2 | 190 |
| `erasure` | `no_restore_brings_back_an_erased_value` | 3 | 694 |
| `small` | `the_live_log_only_grows` | 2 | 34 |

6 rules taken out, 0 not as required.
