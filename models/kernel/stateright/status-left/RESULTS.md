# Results of the status-left model

Run on workspace-temper-v2-8 at commit `818e1c5f2` on `work/lang-red`, 10 November 2026 about 00:06 UTC, with 4 threads, on a machine at a load of about 35 shared with other work, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins the `default` and `crash` rows and the races; `longer` ran once and is not pinned, as it holds 12 million states.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 65,527 | 164,623 | 12 | 0.3 | 4 hold | `a_nudge_lands_after_its_holder_died`, which needs a crash, and this size has none |
| `--size=crash` | 131,054 | 394,772 | 13 | 0.7 | 4 hold | none |
| `--size=longer` | 12,473,180 | 44,189,089 | 16 | 93.0 | 4 hold | none |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `follow_ons_read_the_status_the_move_leaves` | `default` | `a_silenced_pager_has_no_nag_set` | 4 | 186 |
| `the_commit_keeps_what_the_step_worked_out` | `default` | `a_nudge_comes_only_of_a_move_that_left_it_ringing` | 3 | 101 |
| `a_restore_works_out_what_is_pending_from_the_log` | `crash` | `at_rest_each_move_that_left_it_ringing_was_nudged` | 3 | 54 |
| `a_nudge_is_deduped_by_its_key` | `default` | `each_move_is_nudged_at_most_once` | 4 | 140 |

4 rules taken out, 0 not as required.
