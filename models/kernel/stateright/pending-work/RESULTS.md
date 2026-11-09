# Results of the pending-work model

Run on a the upstream team workspace at commit `96acf22f`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 760,608 | 1,169,702 | 12 | 8.5 | 9 hold | none |
| `--size=at-most-once` | 574,262 | 866,779 | 12 | 6.0 | 9 hold | `a_retry_of_a_call_sends_again_under_its_key` |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `default` | `no_work_leaves_with_nothing_journaled` | 1 | 58 |
| `default` | `no_move_on_pending_work_was_forbidden` | 1 | 197 |
| `default` | `every_attempt_of_a_call_has_one_key` | 2 | 680 |
| `default` | `no_timer_fires_before_its_time` | 1 | 111 |
| `default` | `no_retry_goes_past_its_bound` | 2 | 794 |
| `at-most-once` | `an_at_most_once_destination_gets_one_attempt` | 2 | 680 |
| `default` | `what_was_sent_never_ends_cancelled` | 2 | 692 |
| `default` | `each_piece_of_work_ends_once` | 2 | 469 |
| `default` | `each_piece_of_work_ends_once` | 3 | 3,692 |

9 rules taken out, 0 not as required.
