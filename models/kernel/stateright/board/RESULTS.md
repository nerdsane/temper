# Results of the board model

Run on a the upstream team workspace at commit `96acf22f`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 7,699 | 27,905 | 32 | 0.3 | 10 hold | none |
| `--size=restart` | 22,471 | 74,431 | 40 | 0.3 | 10 hold | none |
| `--size=two-from-one-base` | 24,274 | 68,169 | 31 | 0.4 | 10 hold | `a_move_commits_while_a_deploy_waits_for_its_answer`, `a_handler_outlives_the_swap`, `a_move_under_the_old_rules_lands_before_the_answer`, `a_move_runs_under_the_new_bundle` |
| `--size=two-asks` | 977,774 | 4,212,482 | 49 | 22.8 | 10 hold | none |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `default` | `the_pointer_moves_only_to_an_admitted_bundle` | 6 | 47 |
| `two-from-one-base` | `the_pointer_moves_only_from_its_parent` | 14 | 3,536 |
| `restart` | `an_admission_ends_under_the_holder_that_began_it` | 9 | 478 |
| `default` | `no_handler_decides_under_what_could_drop_out` | 14 | 569 |
| `restart` | `a_position_never_goes_back_along_an_actors_log` | 23 | 10,378 |
| `two-asks` | `a_position_never_goes_back_along_an_actors_log` | 23 | 94,590 |
| `default` | `no_move_lands_under_old_rules_after_the_answer` | 26 | 7,206 |
| `default` | `no_move_lands_under_old_rules_after_the_answer` | 24 | 5,874 |
| `restart` | `no_move_lands_under_old_rules_after_the_answer` | 27 | 20,723 |
| `default` | `no_move_lands_under_old_rules_after_the_answer` | 20 | 3,459 |
| `two-asks` | `the_row_catches_up_with_no_one_asking` | 19 | 22,970 |
| `two-asks` | `the_row_catches_up_with_no_one_asking` | 21 | 43,857 |
| `restart` | `no_move_lands_under_old_rules_after_the_answer` | 31 | 40,270 |

13 rules taken out, 0 not as required.
