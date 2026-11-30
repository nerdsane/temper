# Results of the made-records model

Run on workspace-temper-v2-8 at commit `818e1c5f2` on `work/lang-red`, 10 November 2026 about 00:05 UTC, with 4 threads, on a machine at a load of about 35 shared with other work, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins the `default` and `crash` rows and the races; `losses` ran once and is not pinned.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 1,086,828 | 6,527,319 | 29 | 9.5 | 7 hold | `a_make_is_decided_after_its_senders_holder_died`, which needs a crash, and this size has none |
| `--size=crash` | 2,173,656 | 14,141,465 | 30 | 19.5 | 7 hold | none |
| `--size=losses` | 2,793,530 | 18,027,758 | 29 | 31.9 | 7 hold | the same as `default`, for the same reason (run before the minted ids came; it is not pinned and was not run again) |

Makes under ids the kernel mints (decisions 174, 191 (p) 8), run on workspace-temper-v2-3 at commit `c77c5b31c` on `work/made-ids-minted`, 11 November 2026 about 22:33 UTC, with 4 threads. Every search ran to its end, and every size now reports the three properties and three witnesses added with them: `default` and `crash` give the same state counts as above, all ten properties hold, `two_makes_of_one_commit_make_two` is reached and the two minted witnesses are not, since those sizes mint nothing.

| Arguments | States | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---|---|
| `--size=default` | 1,086,828 | 7.0 | 10 hold | `a_make_is_decided_after_its_senders_holder_died`, `a_minted_make_lands_after_a_deploy`, `a_caller_is_refused_the_minted_form` |
| `--size=crash` | 2,173,656 | 14.5 | 10 hold | the two minted witnesses |
| `--size=minted` | 14,328 | 0.1 | 10 hold | `a_make_if_missing_finds_its_record_there`, `a_plain_make_is_refused_for_an_id_its_type_holds`, `two_types_hold_one_id`, which need given ids, and `a_make_is_decided_after_its_senders_holder_died`, which needs a crash |
| `--size=minted-crash` | 28,656 | 0.1 | 10 hold | the three that need given ids |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `a_receiver_answers_a_key_it_holds_from_its_log` | `default` | `each_key_is_decided_once` | 4 | 398 |
| `an_actor_is_named_by_type_and_id` | `default` | `a_make_is_turned_back_only_by_its_own_types_record` | 4 | 526 |
| `a_make_if_missing_writes_nothing_on_a_record_there` | `default` | `a_record_is_as_its_first_make_made_it` | 4 | 907 |
| `a_record_there_takes_the_applied_path_if_missing` | `default` | `a_sender_goes_on_by_what_its_record_came_to` | 5 | 2,498 |
| `the_next_holder_sends_what_the_log_holds` | `crash` | `at_rest_every_make_has_ended` | 1 | 32 |
| `a_minted_id_takes_the_senders_full_name` | `minted` | `a_minted_make_is_never_turned_back` | 4 | 337 |
| `the_commit_stores_the_made_type` | `minted` | `a_record_is_of_the_type_its_commit_names` | 3 | 171 |
| `a_given_id_in_the_minted_form_is_refused` | `minted` | `a_minted_make_is_never_turned_back` | 3 | 172 |

8 rules taken out, 0 not as required.
