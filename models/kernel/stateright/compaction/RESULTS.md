# Results of the compaction model

Run on a the upstream team workspace at commit `96acf22f`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 1,822 | 5,266 | 15 | 0.1 | 5 hold | none |
| `--size=three-moves` | 10,650 | 34,004 | 18 | 0.2 | 5 hold | none |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `default` | `every_confirmed_move_reads_from_the_log_or_a_snapshot` | 6 | 546 |
| `default` | `the_columnar_copy_holds_what_left_the_log` | 6 | 537 |
| `default` | `a_move_in_the_window_reads_from_the_log` | 7 | 957 |
| `default` | `a_repeat_in_the_window_gets_its_first_receipt` | 4 | 161 |
| `default` | `a_repeat_in_the_window_gets_its_first_receipt` | 3 | 52 |
| `default` | `every_confirmed_move_reads_from_the_log_or_a_snapshot` | 8 | 1,880 |
| `default` | `at_rest_nothing_outlasts_the_window_in_the_log` | 8 | 1,162 |

7 rules taken out, 0 not as required.
