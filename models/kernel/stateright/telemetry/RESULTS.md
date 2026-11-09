# Results of the telemetry model

Run on a the upstream team workspace at commit `96acf22f`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 1,161 | 2,810 | 18 | 0.0 | 6 hold | none |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `default` | `no_event_is_of_a_commit_not_confirmed` | 2 | 26 |
| `default` | `each_event_has_one_id` | 4 | 109 |
| `default` | `exporting_made_no_commit` | 3 | 48 |
| `default` | `no_answer_waited_on_the_collector` | 2 | 31 |
| `default` | `at_rest_every_confirmed_commit_has_its_event` | 3 | 57 |
| `default` | `an_outage_leaves_an_actor_free_to_unload` | 2 | 20 |

6 rules taken out, 0 not as required.
