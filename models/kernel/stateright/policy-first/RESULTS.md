# Results of the policy-first model

Run on a the upstream team workspace at commit `96acf22f`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 13,209 | 71,911 | 8 | 0.8 | 11 hold | none |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `default` | `a_refused_caller_hears_only_the_refusal` | 0 | 1 |
| `default` | `a_used_key_tells_a_stranger_nothing` | 1 | 22 |
| `default` | `a_repeat_gets_its_first_receipt` | 2 | 222 |
| `default` | `a_repeat_gets_its_first_receipt` | 2 | 213 |
| `default` | `a_refused_caller_hears_the_same_on_every_record` | 1 | 22 |
| `default` | `a_refused_caller_hears_only_the_refusal` | 0 | 1 |
| `default` | `who_may_move_hears_why` | 1 | 22 |
| `default` | `each_commit_had_a_permit_at_its_position` | 3 | 1,556 |
| `default` | `a_refused_request_writes_nothing` | 0 | 1 |
| `default` | `a_receipt_shows_only_what_may_be_read_now` | 2 | 525 |
| `default` | `at_most_one_decision_waits` | 2 | 1,279 |
| `default` | `an_engine_error_is_never_a_permit` | 0 | 1 |
| `default` | `a_refused_read_tells_nothing` | 0 | 1 |

13 rules taken out, 0 not as required.
