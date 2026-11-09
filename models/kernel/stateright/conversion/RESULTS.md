# Results of the conversion model

Run on a the upstream team workspace at commit `96acf22f`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 2,274 | 3,182 | 11 | 0.1 | 9 hold | none |
| `--size=stranding` | 70 | 104 | 6 | 0.0 | 9 hold | `a_record_crosses_two_versions`, `a_record_goes_to_quarantine`, `an_intent_is_refused_naming_quarantine`, `an_outcome_is_held`, `a_quarantined_record_is_released`, `a_read_sees_a_record_as_mapped` |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `stranding` | `no_record_stands_where_its_version_says_nothing` | 2 | 25 |
| `default` | `each_move_runs_on_a_record_of_its_own_version` | 2 | 27 |
| `default` | `each_conversion_goes_one_version_at_a_time` | 3 | 64 |
| `default` | `no_deploy_wrote_a_record` | 1 | 6 |
| `default` | `no_read_wrote` | 2 | 31 |
| `default` | `a_quarantined_record_takes_nothing_but_its_release` | 6 | 609 |
| `default` | `a_quarantined_record_takes_nothing_but_its_release` | 6 | 609 |
| `default` | `a_quarantined_record_takes_nothing_but_its_release` | 6 | 607 |
| `default` | `a_release_lands_in_a_state_of_the_served_version` | 6 | 611 |
| `default` | `each_fire_runs_under_what_is_served` | 3 | 70 |

10 rules taken out, 0 not as required.
