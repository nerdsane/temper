# Results of the effect-slots model

Run on a workspace at commit `013c9cc71`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 234 | 378 | 10 | 0.0 | 4 hold | none |
| `--size=crash` | 653 | 1,338 | 11 | 0.1 | 4 hold | none |
| `--size=four` | 6,774 | 14,906 | 14 | 0.1 | 4 hold | none |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `default` | `at_most_one_effect_is_in_flight_per_record` | 4 | 68 |
| `default` | `a_stuck_call_delays_only_its_own_record` | 2 | 17 |
| `default` | `a_records_effects_start_in_log_order` | 3 | 39 |
| `crash` | `at_rest_every_effect_has_ended` | 6 | 350 |

4 rules taken out, 0 not as required.
