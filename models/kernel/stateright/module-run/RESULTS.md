# Results of the module-run model

Run on a the upstream team workspace at commit `96acf22f`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 27 | 27 | 11 | 0.0 | 12 hold | `a_replay_is_handed_back_its_reply`, `a_start_with_no_end_is_journaled_unknown`, `a_request_that_differs_ends_the_run`, `a_claim_refused_reaches_the_module`, `a_cancel_leaves_a_call_already_sent`, `an_erasure_ends_the_run`, `a_late_outcome_is_journaled_refused` |
| `--size=crash` | 320 | 491 | 13 | 0.0 | 12 hold | `a_request_that_differs_ends_the_run`, `a_claim_refused_reaches_the_module`, `a_cancel_leaves_a_call_already_sent`, `an_erasure_ends_the_run`, `a_late_outcome_is_journaled_refused` |
| `--size=drift` | 180 | 250 | 12 | 0.0 | 12 hold | `a_claim_refused_reaches_the_module`, `a_cancel_leaves_a_call_already_sent`, `an_erasure_ends_the_run`, `a_late_outcome_is_journaled_refused` |
| `--size=budget` | 64 | 87 | 10 | 0.0 | 12 hold | `a_run_pages_through_two_calls`, `a_run_past_its_most_calls_ends_failed`, `a_request_that_differs_ends_the_run`, `a_cancel_leaves_a_call_already_sent`, `an_erasure_ends_the_run`, `a_late_outcome_is_journaled_refused` |
| `--size=cancel` | 582 | 890 | 12 | 0.0 | 12 hold | `a_request_that_differs_ends_the_run`, `a_claim_refused_reaches_the_module`, `a_late_outcome_is_journaled_refused` |
| `--size=removal` | 263 | 467 | 13 | 0.0 | 12 hold | `a_request_that_differs_ends_the_run`, `a_cancel_leaves_a_call_already_sent`, `an_erasure_ends_the_run`, `a_late_outcome_is_journaled_refused` |
| `--size=late` | 655 | 904 | 13 | 0.0 | 12 hold | `a_request_that_differs_ends_the_run`, `a_claim_refused_reaches_the_module`, `a_cancel_leaves_a_call_already_sent`, `an_erasure_ends_the_run` |
| `--size=everything` | 1,964 | 3,941 | 12 | 0.1 | 12 hold | `a_run_pages_through_two_calls`, `a_run_past_its_most_calls_ends_failed`, `a_request_that_differs_ends_the_run`, `an_erasure_ends_the_run` |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `crash` | `each_start_is_sent_at_most_once` | 4 | 48 |
| `drift` | `a_run_asks_what_its_journal_says` | 6 | 56 |
| `crash` | `each_start_is_sent_at_most_once` | 3 | 26 |
| `default` | `no_request_went_without_its_start` | 1 | 8 |
| `default` | `a_run_keeps_to_its_most_calls` | 9 | 24 |
| `budget` | `each_call_holds_a_claim_of_its_own` | 1 | 3 |
| `budget` | `each_call_holds_a_claim_of_its_own` | 1 | 6 |
| `cancel` | `no_call_starts_after_its_run_ended` | 2 | 46 |
| `cancel` | `a_run_has_one_final_outcome` | 2 | 37 |
| `removal` | `nothing_goes_to_a_removed_destination` | 1 | 9 |
| `late` | `a_late_outcome_moved_nothing` | 6 | 193 |
| `late` | `every_run_ends_in_what_the_journal_says` | 5 | 123 |

12 rules taken out, 0 not as required.
