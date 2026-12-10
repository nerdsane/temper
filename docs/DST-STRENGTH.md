# How strong the DST scenarios are

Sesh, 9 November: fix the weakness in the DST scenarios, where wrong code passes them. So this table holds what happens when the code is wrong on purpose. Each row is one wrong change, made in a scratch copy of the code at origin/main, with the scenarios that claim that code run against it. A wrong change that passes is a gap in the scenarios and not a bug. A gap is closed by a new scenario or a stronger check inside the nodes, with a red of its own, from an actual failed run, in its `RED.md`.

Wrong changes tried: 271. Passed every scenario before: 105. Still passing now: 3, not counting 5 that change nothing a caller or a log can see and 6 on code nothing runs yet, each said in its row.

- **Before** is the scenarios on main as they stood at 619eeb13: the scenarios of that code on six seeds, and those it passed again on 20 or 40. The older audit's three bugs and the fault list's attacks ran against every scenario. `5/6` is how many of the seeds tried failed. "not tried before" is a wrong change first made on a later main.
- **Now** is what catches it with this table's new scenarios in, on six seeds. A row caught before was not run again.
- The scenarios a row names are the ones that failed first, up to two of them. Many rows failed more.

This table is kept by hand from the runs. No check reads it. That holds of every table and count in this file: the runs' logs are kept outside this repo, in the build records, or were scratch runs never kept, so no number here can be reproduced from the repo alone. A row's commit and seeds are what a rerun needs.

| Wrong change | Code | Before | Now |
|---|---|---|---|
| commit time holder clock only | `temper-kernel/commit.rs` | caught by `commit_time_never_goes_back` 6/6, `a_fire_is_one_append_of_the_whole_move` 1/6 |  |
| commit time earliest | `temper-kernel/commit.rs` | caught by `a_delivery_fires_only_a_live_due_arming` 6/6, `a_fire_is_one_append_of_the_whole_move` 6/6 |  |
| position reuses the last | `temper-kernel/commit.rs` | caught by `a_delivery_fires_only_a_live_due_arming` 6/6, `a_fire_is_one_append_of_the_whole_move` 6/6 |  |
| fold keeps only first written | `temper-kernel/commit.rs` | caught by `answers_name_their_actor_and_position` 6/6, `replay_folds_what_was_stored_under_a_newer_bundle` 6/6 |  |
| fold reads a page of 8 | `temper-kernel/commit.rs` | caught by `a_fire_is_one_append_of_the_whole_move` 6/6, `confirmed_moves_survive_losing_any_node_and_its_disk` 6/6 |  |
| fold reads a page of 40 | `temper-kernel/commit.rs` | **passed**, 20 seeds | closed, caught by `a_long_log_is_read_whole` 6/6 |
| fold ignores cancels | `temper-kernel/commit.rs` | caught by `timer_lands_in_the_commit_that_arms_it` 6/6, `a_delivery_fires_only_a_live_due_arming` 5/6 |  |
| fold spends after arming | `temper-kernel/commit.rs` | **passed**, 20 seeds | closed, caught by `a_fire_that_arms_itself_keeps_firing` 6/6 |
| fire key has no position | `temper-kernel/commit.rs` | caught by `a_delivery_fires_only_a_live_due_arming` 6/6, `a_fire_is_one_append_of_the_whole_move` 6/6 |  |
| live arming ignores which arming | `temper-kernel/commit.rs` | caught by `a_delivery_fires_only_a_live_due_arming` 6/6 |  |
| fires before due | `temper-kernel/commit.rs` | caught by `a_delivery_fires_only_a_live_due_arming` 6/6 |  |
| due read on bare clock | `temper-kernel/commit.rs` | **passed**, 20 seeds | Not closed, and no gap of the scenarios: SPEC S-WORK-02 and the model's G-DUE read the holder's clock, and the code reads commit time. This wrong change is the model's reading, and it only delays a fire. Which is right is Sesh's. **still passes**, 6 seeds |
| early fire rearms no retries | `temper-kernel/commit.rs` | **passed**, 20 seeds | closed, caught by `an_early_delivery_keeps_the_timers_retries` 6/6 |
| early delivery drops the timer | `temper-kernel/commit.rs` | caught by `a_delivery_fires_only_a_live_due_arming` 6/6 |  |
| fire acts as the platform | `temper-kernel/commit.rs` | caught by `a_fire_is_one_append_of_the_whole_move` 6/6, `armed_work_takes_what_its_commit_stored` 6/6 |  |
| fire loses trace context | `temper-kernel/commit.rs` | **passed**, 20 seeds | closed, caught by `a_fire_takes_what_its_arming_stored` 6/6, `a_give_up_is_one_commit_of_its_arming` 6/6 |
| fire loses its input | `temper-kernel/commit.rs` | caught by `armed_work_takes_what_its_commit_stored` 6/6, `replay_folds_what_was_stored_under_a_newer_bundle` 6/6 |  |
| no retries for a fire | `temper-kernel/commit.rs` | caught by `a_fire_is_one_append_of_the_whole_move` 1/6 |  |
| give up leaves arming in next due | `temper-kernel/commit.rs` | caught by `log_with_a_live_arming_has_its_timer` 6/6, `timer_out_of_retries_ends_in_a_journaled_give_up` 6/6 |  |
| give up key names no timer | `temper-kernel/commit.rs` | **passed**, 20 seeds | Main moved this key to `dedup.rs`: see "give up key ignores its timer". |
| give up caused by nothing | `temper-kernel/commit.rs` | **passed**, 20 seeds | closed, caught by `a_give_up_is_one_commit_of_its_arming` 6/6 |
| give up spends nothing in its row | `temper-kernel/commit.rs` | caught by `timer_out_of_retries_ends_in_a_journaled_give_up` 6/6 |  |
| give up not forgotten | `temper-kernel/commit.rs` | **passed**, 20 seeds | closed, caught by `a_give_up_is_one_commit_of_its_arming` 6/6 |
| give up commits every repeat | `temper-kernel/commit.rs` | **passed**, 20 seeds | closed, caught by `a_give_up_is_one_commit_of_its_arming` 6/6 |
| refused fire leaves no row | `temper-kernel/commit.rs` | caught by `a_fire_is_one_append_of_the_whole_move` 6/6, `replay_folds_what_was_stored_under_a_newer_bundle` 6/6 |  |
| refused request leaves a row | `temper-kernel/commit.rs` | caught by `answers_name_their_actor_and_position` 6/6, `commit_holds_the_whole_move` 6/6 |  |
| refusal reflects next position | `temper-kernel/commit.rs` | caught by `answers_name_their_actor_and_position` 6/6, `effect_that_cannot_apply_is_refused_by_name` 6/6 |  |
| refusal reflects nothing | `temper-kernel/commit.rs` | caught by `answers_name_their_actor_and_position` 6/6, `effect_that_cannot_apply_is_refused_by_name` 6/6 |  |
| receipt one past its position | `temper-kernel/commit.rs` | caught by `answers_name_their_actor_and_position` 6/6, `armed_work_takes_what_its_commit_stored` 6/6 |  |
| row forgets refusal | `temper-kernel/commit.rs` | caught by `a_fire_is_one_append_of_the_whole_move` 6/6, `replay_folds_what_was_stored_under_a_newer_bundle` 6/6 |  |
| row accepts trailing bytes | `temper-kernel/commit.rs` | **passed**, 20 seeds | closed, caught by `a_row_reads_back_as_it_was_written` 6/6 |
| fold skips an unreadable row | `temper-kernel/commit.rs` | caught by `unreadable_commit_row_fails_the_request` 6/6 |  |
| stored field overwritten by initial | `temper-kernel/commit.rs` | caught by `armed_work_takes_what_its_commit_stored` 6/6, `blocked_reply_is_unknown_never_failed` 6/6 |  |
| missing field gets no initial | `temper-kernel/commit.rs` | caught by `missing_value_reads_one_way_under_a_newer_bundle` 6/6, `replay_folds_what_was_stored_under_a_newer_bundle` 6/6 |  |
| read reports next position | `temper-kernel/commit.rs` | caught by `answers_name_their_actor_and_position` 6/6, `blocked_reply_is_unknown_never_failed` 6/6 |  |
| read absent on unreadable log | `temper-kernel/commit.rs` | caught by `failed_read_is_never_absent_or_a_create` 6/6, `unreadable_commit_row_fails_the_request` 6/6 |  |
| timer a second late | `temper-kernel/commit.rs` | caught by `a_delivery_fires_only_a_live_due_arming` 6/6, `timer_lands_in_the_commit_that_arms_it` 6/6 |  |
| seam keeps a cancelled timer | `temper-kernel/commit.rs` | caught by `a_fire_is_one_append_of_the_whole_move` 2/6 |  |
| next due is the latest | `temper-kernel/commit.rs` | caught by `a_delivery_fires_only_a_live_due_arming` 6/6, `log_with_a_live_arming_has_its_timer` 6/6 |  |
| next due before the move | `temper-kernel/commit.rs` | caught by `a_delivery_fires_only_a_live_due_arming` 6/6, `a_fire_is_one_append_of_the_whole_move` 6/6 |  |
| follow ons stored reversed | `temper-kernel/commit.rs` | **passed**, 20 seeds | closed, caught by `a_commit_holds_each_follow_on_as_declared` 6/6, `a_fire_commits_its_writes_and_follow_ons` 6/6 |
| caused by one late | `temper-kernel/commit.rs` | caught by `a_delivery_fires_only_a_live_due_arming` 6/6, `armed_work_takes_what_its_commit_stored` 6/6 |  |
| step told cause is a request | `temper-kernel/commit.rs` | caught by `armed_work_takes_what_its_commit_stored` 6/6 |  |
| step runs on bare clock not commit time | `temper-kernel/commit.rs` | caught by `commit_time_never_goes_back` 6/6, `commit_holds_the_whole_move` 2/6 |  |
| input server values as the platform | `temper-kernel/commit.rs` | **passed**, 20 seeds | closed, caught by `an_action_takes_only_its_closed_input` 6/6 |
| platform positions not kept | `temper-kernel/commit.rs` | caught by `commit_holds_the_whole_move` 6/6 |  |
| first read key wrong type | `temper-kernel/commit.rs` | **passed**, 20 seeds | closed, caught by `a_read_finds_only_the_record_it_names` 6/6 |
| row read loses the refusal reason | `temper-kernel/commit.rs` | caught by `replay_folds_what_was_stored_under_a_newer_bundle` 6/6 |  |
| journal outside wrong position | `temper-kernel/commit.rs` | **passed**, 20 seeds | `journal_outside` has no caller on a production path, as `promises/held.txt` says of S-LOG-04. Caught by `checks/49-one-log-schema`. **still passes**, 6 seeds |
| run move ignores its cause for key | `temper-kernel/commit.rs` | caught by `commit_holds_the_whole_move` 6/6, `every_move_is_checked_at_the_position_it_fills` 6/6 |  |
| fire key a callers | `temper-kernel/commit.rs` | caught by `a_fire_is_one_append_of_the_whole_move` 6/6 |  |
| on timer fires a timer never armed as new | `temper-kernel/commit.rs` | **passed**, 20 seeds | Needs a delivery with nothing of the actor's armed, and a host only delivers on the run of a timer that is. No path reaches it. **still passes**, 6 seeds |
| a fired timer is forgotten | `temper-kernel/commit.rs` | caught by `a_delivery_fires_only_a_live_due_arming` 6/6, `a_fire_is_one_append_of_the_whole_move` 6/6 |  |
| rearm of fired timer keeps old position | `temper-kernel/commit.rs` | caught by `log_with_a_live_arming_has_its_timer` 4/6, `a_delivery_fires_only_a_live_due_arming` 1/6 |  |
| key not padded | `temper-kernel/log.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| key padded only to three | `temper-kernel/log.rs` | **passed**, 20 seeds | closed, caught by `a_long_log_is_read_whole` 6/6 |
| any schema version reads | `temper-kernel/log.rs` | caught by `unreadable_commit_row_fails_the_request` 6/6 |  |
| reader never refuses leftovers | `temper-kernel/log.rs` | **passed**, 20 seeds | closed, caught by `a_row_reads_back_as_it_was_written` 6/6 |
| acting for lost on read | `temper-kernel/log.rs` | caught by `a_decision_names_the_positions_it_read` 6/6, `a_deleted_app_is_gone_for_good` 6/6 |  |
| paths stored swapped | `temper-kernel/log.rs` | **passed**, 20 seeds | closed, caught by `a_commit_holds_each_follow_on_as_declared` 6/6, `a_row_reads_back_as_it_was_written` 6/6 |
| grant gives inverted on read | `temper-kernel/log.rs` | **passed**, 20 seeds | closed, caught by `a_row_reads_back_as_it_was_written` 6/6 |
| blob size lost on read | `temper-kernel/log.rs` | **passed**, 20 seeds | closed, caught by `a_row_reads_back_as_it_was_written` 6/6 |
| milliseconds read as int | `temper-kernel/log.rs` | **passed**, 20 seeds | closed, caught by `a_row_reads_back_as_it_was_written` 6/6 |
| sum payload lost on read | `temper-kernel/log.rs` | caught by `every_move_is_checked_at_the_position_it_fills` 5/6 |  |
| foreign id read as user | `temper-kernel/log.rs` | **passed**, 20 seeds | closed, caught by `a_row_reads_back_as_it_was_written` 6/6 |
| bool inverted on read | `temper-kernel/log.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `a_rotated_key_stays_rotated` 6/6 |  |
| intent target lost on read | `temper-kernel/log.rs` | **passed**, 20 seeds | closed, caught by `a_commit_holds_each_follow_on_as_declared` 6/6 |
| message input lost on read | `temper-kernel/log.rs` | **passed**, 20 seeds | closed, caught by `a_commit_holds_each_follow_on_as_declared` 6/6, `a_row_reads_back_as_it_was_written` 6/6 |
| timer input lost on read | `temper-kernel/log.rs` | **passed**, 20 seeds | closed, caught by `a_commit_holds_each_follow_on_as_declared` 6/6, `a_fire_takes_what_its_arming_stored` 6/6 |
| cancel read as arm named | `temper-kernel/log.rs` | **passed**, 20 seeds | closed, caught by `a_commit_holds_each_follow_on_as_declared` 6/6, `a_fire_takes_what_its_arming_stored` 6/6 |
| outside call request dropped | `temper-kernel/log.rs` | **passed**, 20 seeds | closed, caught by `a_row_reads_back_as_it_was_written` 6/6 |
| repeat commits again | `temper-kernel/dedup.rs` | not tried before | closed, caught by `a_caller_cannot_take_a_kernel_key` 6/6, `a_key_belongs_to_the_actor_it_reaches` 6/6 |
| fingerprint ignores params | `temper-kernel/dedup.rs` | not tried before | closed, caught by `keys_stay_out_of_record_state` 6/6, `same_key_another_write_is_a_typed_conflict` 6/6 |
| fingerprint ignores principal | `temper-kernel/dedup.rs` | not tried before | closed, caught by `keys_stay_out_of_record_state` 6/6, `same_key_another_write_is_a_typed_conflict` 6/6 |
| fingerprint ignores action | `temper-kernel/dedup.rs` | not tried before | closed, caught by `keys_stay_out_of_record_state` 6/6, `past_the_window_a_repeat_is_new` 6/6 |
| params ignore the record | `temper-kernel/dedup.rs` | not tried before | closed, caught by `a_repeat_must_ask_what_its_first_asked` 6/6 |
| params keep their order | `temper-kernel/dedup.rs` | not tried before | closed, caught by `same_key_another_write_is_a_typed_conflict` 6/6 |
| a key answers for ever | `temper-kernel/dedup.rs` | not tried before | closed, caught by `past_the_window_a_repeat_is_new` 6/6 |
| a key answers never | `temper-kernel/dedup.rs` | not tried before | closed, caught by `a_caller_cannot_take_a_kernel_key` 6/6, `a_kernel_move_keeps_a_digest_of_its_cause` 6/6 |
| a repeat reads as new | `temper-kernel/dedup.rs` | not tried before | closed, caught by `a_caller_cannot_take_a_kernel_key` 6/6, `a_kernel_move_keeps_a_digest_of_its_cause` 6/6 |
| a conflict answers the first receipt | `temper-kernel/dedup.rs` | not tried before | closed, caught by `past_the_window_a_repeat_is_new` 6/6, `same_key_another_write_is_a_typed_conflict` 6/6 |
| a write with no key taken | `temper-kernel/dedup.rs` | not tried before | closed, caught by `a_write_without_a_key_is_refused` 6/6 |
| a key of any length taken | `temper-kernel/dedup.rs` | not tried before | closed, caught by `a_write_without_a_key_is_refused` 6/6 |
| if match ignored | `temper-kernel/dedup.rs` | not tried before | closed, caught by `a_repeat_comes_before_if_match_and_a_pin` 6/6 |
| follow on key ignores its step | `temper-kernel/dedup.rs` | not tried before | closed, caught by `follow_ons_keep_keys_of_their_own` 6/6 |
| follow on key ignores its position | `temper-kernel/dedup.rs` | not tried before | closed, caught by `past_the_window_a_repeat_is_new` 6/6 |
| give up key ignores its timer | `temper-kernel/dedup.rs` | not tried before | closed, caught by `a_give_up_is_one_commit_of_its_arming` 6/6 |
| a refused kernel move answers applied | `temper-kernel/dedup.rs` | not tried before | Only a repeat of a refused message reads this, and nothing delivers a message yet (S-WORK-05). **still passes**, 6 seeds |
| receipt for any principal | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `one_request_delivered_twice_is_one_move` 6/6 |
| receipt for any action | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `another_move_under_a_key_is_no_second_delivery` 6/6 |
| retry loses what it made | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `caller_text_moves_no_key` 1/6 |  |
| every delivery decides again | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `one_request_delivered_twice_is_one_move` 6/6 |
| retry says the next position | `temper-kernel/platform.rs` | caught by `a_deleted_tenant_is_gone_for_good` 6/6, `caller_text_moves_no_key` 3/6 |  |
| retry loses what it read | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `one_request_delivered_twice_is_one_move` 6/6 |
| anyone reads a binding | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `every_row_of_the_table_is_held` 6/6 |
| a person reads the vault | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `every_row_of_the_table_is_held` 6/6 |
| a person records an import | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `every_row_of_the_table_is_held` 6/6 |
| an agent erases its person | `temper-kernel/platform.rs` | caught by `who_may_do_what_is_one_closed_table` 6/6 |  |
| anyone erases anyone | `temper-kernel/platform.rs` | caught by `who_may_do_what_is_one_closed_table` 6/6 |  |
| anyone renames | `temper-kernel/platform.rs` | caught by `readable_names_are_per_owner` 6/6 |  |
| anyone deletes an app | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6 |  |
| the platform renames | `temper-kernel/platform.rs` | **passed**, 20 seeds | The table refuses the platform before this line reads, so nothing changes. **still passes**, 6 seeds |
| people need no mark | `temper-kernel/platform.rs` | caught by `a_deleted_tenant_is_gone_for_good` 6/6, `only_a_person_makes_an_app` 6/6 |  |
| agents need no mark | `temper-kernel/platform.rs` | caught by `a_decision_names_the_positions_it_read` 6/6, `a_deleted_app_is_gone_for_good` 6/6 |  |
| marks swapped | `temper-kernel/platform.rs` | caught by `a_decision_names_the_positions_it_read` 6/6, `a_deleted_app_is_gone_for_good` 6/6 |  |
| platform may claim a binding | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `every_row_of_the_table_is_held` 6/6 |
| delete tenant leaves the log open | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| name taken across owners | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `readable_names_are_per_owner` 6/6 |  |
| retired name comes free | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6 |  |
| delete app destroys no key | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6 |  |
| delete app not retired | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| delete tenant keeps identity key | `temper-kernel/platform.rs` | caught by `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| delete tenant keeps app keys | `temper-kernel/platform.rs` | caught by `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| delete tenant keeps user keys | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `a_delete_destroys_each_key_once` 6/6 |
| delete tenant destroys retired again | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `a_delete_destroys_each_key_once` 6/6 |
| erase destroys no key | `temper-kernel/platform.rs` | caught by `who_may_do_what_is_one_closed_table` 6/6 |  |
| erased identity still reads | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `a_platform_move_takes_only_what_it_says` 6/6 |
| erase twice allowed | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `a_platform_move_takes_only_what_it_says` 6/6 |
| id ignores epoch | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `two_holders_of_one_position_draw_two_ids` 6/6 |
| id ignores position | `temper-kernel/platform.rs` | caught by `a_decision_names_the_positions_it_read` 6/6, `a_deleted_app_is_gone_for_good` 6/6 |  |
| id ignores log | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `a_rotated_key_stays_rotated` 3/6 |  |
| claim for an unknown tenant | `temper-kernel/platform.rs` | caught by `platform_facts_live_in_their_logs` 6/6 |  |
| claim taken twice | `temper-kernel/platform.rs` | caught by `platform_facts_live_in_their_logs` 6/6 |  |
| bind twice | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `a_platform_move_takes_only_what_it_says` 6/6, `a_delete_destroys_each_key_once` 4/6 |
| rotate loses its marks | `temper-kernel/platform.rs` | caught by `a_rotated_key_stays_rotated` 6/6 |  |
| decision reads one short | `temper-kernel/platform.rs` | caught by `a_decision_names_the_positions_it_read` 6/6 |  |
| claim position not named | `temper-kernel/platform.rs` | caught by `a_decision_names_the_positions_it_read` 6/6 |  |
| import forgets earlier edges | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `a_platform_move_takes_only_what_it_says` 6/6 |
| import from a dead app | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `a_platform_move_takes_only_what_it_says` 6/6 |
| extra input taken | `temper-kernel/platform.rs` | caught by `only_a_person_makes_an_app` 6/6 |  |
| retired app still live | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| vault read always found | `temper-kernel/platform.rs` | caught by `a_deleted_tenant_is_gone_for_good` 6/6, `platform_facts_live_in_their_logs` 6/6 |  |
| first fact written wins | `temper-kernel/platform.rs` | caught by `a_decision_names_the_positions_it_read` 6/6, `a_deleted_app_is_gone_for_good` 6/6 |  |
| platform clock only | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `a_platform_log_keeps_its_commit_time` 6/6 |
| tenant log takes cluster moves | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `every_row_of_the_table_is_held` 6/6 |
| cluster log takes tenant reads | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `every_row_of_the_table_is_held` 6/6 |
| negative claim position taken | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `a_platform_move_takes_only_what_it_says` 6/6 |
| empty key set taken | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `a_platform_move_takes_only_what_it_says` 6/6 |
| blank text taken | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `a_platform_move_takes_only_what_it_says` 6/6 |
| tenant makes no keys | `temper-kernel/platform.rs` | caught by `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| app makes no key | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| app owner from the agent | `temper-kernel/platform.rs` | caught by `only_a_person_makes_an_app` 6/6 |  |
| rename may take own name back | `temper-kernel/platform.rs` | caught by `readable_names_are_per_owner` 6/6 |  |
| app keys map forgets after rename | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `a_delete_destroys_each_key_once` 6/6, `platform_facts_live_in_their_logs` 6/6 |
| vault entry recorded under wrong kind | `temper-kernel/platform.rs` | caught by `a_deleted_tenant_is_gone_for_good` 6/6, `platform_facts_live_in_their_logs` 6/6 |  |
| identity recorded twice | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `a_platform_fact_is_recorded_once` 6/6, `a_platform_move_takes_only_what_it_says` 6/6 |
| issuer recorded twice | `temper-kernel/platform.rs` | caught by `platform_facts_live_in_their_logs` 6/6 |  |
| node joined twice | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `a_platform_fact_is_recorded_once` 6/6 |
| destroy deletes before listing | `temper-kernel/keys.rs` | **passed**, 20 seeds | Also caught by `checks/49-one-log-schema`. closed, caught by `the_key_table_does_what_a_commit_names` 6/6 |
| wrap not bound to the id | `temper-kernel/keys.rs` | **passed**, 20 seeds | Also caught by `checks/49-one-log-schema`. closed, caught by `the_key_table_does_what_a_commit_names` 6/6 |
| parse takes any spelling | `temper-kernel/keys.rs` | **passed**, 20 seeds | closed, caught by `a_decision_names_the_positions_it_read` 6/6, `a_delete_destroys_each_key_once` 6/6 |
| parse takes any scope | `temper-kernel/keys.rs` | **passed**, 20 seeds | Also caught by `checks/49-one-log-schema`. closed, caught by `the_key_table_does_what_a_commit_names` 6/6 |
| user key written raw | `temper-kernel/keys.rs` | caught by `a_deleted_tenant_is_gone_for_good` 6/6, `who_may_do_what_is_one_closed_table` 6/6 |  |
| make takes a destroy | `temper-kernel/keys.rs` | **passed**, 20 seeds | Also caught by `checks/49-one-log-schema`. closed, caught by `the_key_table_does_what_a_commit_names` 6/6 |
| destroy takes a make | `temper-kernel/keys.rs` | **passed**, 20 seeds | Also caught by `checks/49-one-log-schema`. closed, caught by `the_key_table_does_what_a_commit_names` 6/6 |
| listed entry deletes the entry | `temper-kernel/keys.rs` | **passed**, 20 seeds | Also caught by `checks/49-one-log-schema`. closed, caught by `the_key_table_does_what_a_commit_names` 6/6 |
| destroy recorded as made | `temper-kernel/outside.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| change holds more than it names | `temper-kernel/outside.rs` | **passed**, 20 seeds | Also caught by `checks/49-one-log-schema`. closed, caught by `the_key_table_does_what_a_commit_names` 6/6 |
| journal skips other changes | `temper-kernel/outside.rs` | **passed**, 20 seeds | Also caught by `checks/49-one-log-schema`. closed, caught by `the_key_table_does_what_a_commit_names` 6/6 |
| blob hash not checked | `temper-kernel/outside.rs` | **passed**, 20 seeds | A row with another hash still fails the check that a change has one form, so nothing changes. **still passes**, 6 seeds |
| mint takes a loose id | `temper-kernel/scope.rs` | **passed**, 20 seeds | Also caught by `checks/48-scope`. closed, caught by `the_key_table_does_what_a_commit_names` 6/6 |
| guard not read | `temper-step` | **passed**, 20 seeds | closed, caught by `a_move_is_refused_by_what_its_app_declares` 6/6, `follow_ons_keep_keys_of_their_own` 6/6 |
| status not read | `temper-step` | caught by `a_fire_is_one_append_of_the_whole_move` 6/6, `commit_holds_the_whole_move` 6/6 |  |
| opening on existing ignores status | `temper-step` | **passed**, 20 seeds | closed, caught by `a_move_is_refused_by_what_its_app_declares` 6/6 |
| create over existing | `temper-step` | caught by `answers_name_their_actor_and_position` 6/6, `every_move_is_checked_at_the_position_it_fills` 6/6 |  |
| rule checks skipped | `temper-step` | **passed**, 20 seeds | Also caught by `checks/49-rules-on-every-move`. closed, caught by `a_rule_refuses_what_would_break_it` 6/6 |
| only first rule checked | `temper-step` | **passed**, 20 seeds | Also caught by `checks/49-rules-on-every-move`. closed, caught by `a_rule_refuses_what_would_break_it` 6/6 |
| effect failure refused as could not run | `temper-step` | caught by `effect_that_cannot_apply_is_refused_by_name` 6/6 |  |
| off calendar blamed on the effect | `temper-step` | **passed**, 20 seeds | closed, caught by `a_time_off_the_calendar_is_no_effects_fault` 6/6 |
| stamp updated not set | `temper-step` | **passed**, 20 seeds | closed, caught by `a_commit_stamps_each_record_it_writes_once` 6/6 |
| set field no stamp | `temper-step` | caught by `spawned_children_land_in_their_parents_commit` 6/6 |  |
| spawn over a child | `temper-step` | caught by `spawned_children_land_in_their_parents_commit` 6/6 |  |
| set on a missing child | `temper-step` | **passed**, 20 seeds | closed, caught by `a_move_is_refused_by_what_its_app_declares` 6/6 |
| written lists each write | `temper-step` | **passed**, 20 seeds | closed, caught by `a_commit_stamps_each_record_it_writes_once` 6/6, `a_fire_commits_its_writes_and_follow_ons` 6/6 |
| written forgets the child | `temper-step` | caught by `answers_name_their_actor_and_position` 6/6, `commit_holds_the_whole_move` 6/6 |  |
| timer due is now | `temper-step` | caught by `a_delivery_fires_only_a_live_due_arming` 6/6, `a_fire_is_one_append_of_the_whole_move` 6/6 |  |
| follow ons skip cancel | `temper-step` | caught by `timer_lands_in_the_commit_that_arms_it` 6/6 |  |
| blank record ignores initial | `temper-step` | caught by `every_move_is_checked_at_the_position_it_fills` 6/6 |  |
| message input dropped | `temper-step` | **passed**, 20 seeds | closed, caught by `a_commit_holds_each_follow_on_as_declared` 6/6, `a_row_reads_back_as_it_was_written` 6/6 |
| message paths dropped | `temper-step` | **passed**, 20 seeds | closed, caught by `a_commit_holds_each_follow_on_as_declared` 6/6, `a_row_reads_back_as_it_was_written` 6/6 |
| arm input dropped | `temper-step` | caught by `armed_work_takes_what_its_commit_stored` 6/6, `replay_folds_what_was_stored_under_a_newer_bundle` 6/6 |  |
| guard reads next not before | `temper-step` | **passed**, 20 seeds | closed, caught by `a_move_is_refused_by_what_its_app_declares` 6/6 |
| handler failed said unknown | `temper-kernel/outcome.rs` | not tried before | closed, caught by `failed_read_is_never_absent_or_a_create` 6/6, `failures_hold_a_code_and_a_fixed_sentence` 6/6 |
| never ran said unknown | `temper-kernel/outcome.rs` | not tried before | closed, caught by `failures_hold_a_code_and_a_fixed_sentence` 6/6 |
| may have run said failed | `temper-kernel/outcome.rs` | not tried before | closed, caught by `a_copied_frame_changes_no_answer` 6/6, `answers_name_their_actor_and_position` 6/6 |
| unreadable reply said failed | `temper-kernel/outcome.rs` | not tried before | No machine's reply fails to read. **still passes**, 6 seeds |
| failed read said absent | `temper-kernel/outcome.rs` | not tried before | closed, caught by `a_copied_frame_changes_no_answer` 6/6, `confirmed_moves_survive_losing_any_node_and_its_disk` 6/6 |
| failed read of a handler said absent | `temper-kernel/outcome.rs` | not tried before | closed, caught by `failed_read_is_never_absent_or_a_create` 6/6, `unreadable_commit_row_fails_the_request` 6/6 |
| failure sentence swapped | `temper-kernel/outcome.rs` | not tried before | closed, caught by `a_failure_says_its_own_sentence` 6/6 |
| read request principal ignored on read | `temper-kernel/outcome.rs` | not tried before | Open. A read's caller keeps its id here and loses its kind, and no scenario has a read statement that reads a kind. **still passes**, 6 seeds |
| request trace lost on read | `temper-kernel/outcome.rs` | not tried before | closed, caught by `a_fire_takes_what_its_arming_stored` 6/6, `commit_holds_the_whole_move` 6/6 |
| undeclared key taken | `temper-ir` schema | **passed**, 6 seeds | closed, caught by `a_repeat_comes_before_if_match_and_a_pin` 6/6, `an_action_takes_only_its_closed_input` 6/6 |
| server key taken from a caller | `temper-ir` schema | **passed**, 6 seeds | closed, caught by `an_action_takes_only_its_closed_input` 6/6 |
| wrong type taken | `temper-ir` schema | **passed**, 6 seeds | closed, caught by `an_action_takes_only_its_closed_input` 6/6 |
| repeated key taken | `temper-ir` schema | **passed**, 6 seeds | closed, caught by `an_action_takes_only_its_closed_input` 6/6, `a_commit_holds_each_follow_on_as_declared` 6/6 |
| acting for is the caller | `temper-ir` schema | **passed**, 6 seeds | closed, caught by `an_action_takes_only_its_closed_input` 6/6 |
| less is less or equal | `temper-step` values | not tried before | closed, caught by `a_move_is_refused_by_what_its_app_declares` 6/6, `a_rule_refuses_what_would_break_it` 6/6 |
| less or equal is less | `temper-step` values | not tried before | closed, caught by `a_commit_holds_each_follow_on_as_declared` 6/6, `a_commit_stamps_each_record_it_writes_once` 6/6 |
| time plus keeps the time | `temper-step` values | not tried before | closed, caught by `a_commit_holds_each_follow_on_as_declared` 6/6, `a_delivery_fires_only_a_live_due_arming` 6/6 |
| child id without its length | `temper-step` values | not tried before | closed, caught by `a_commit_holds_each_follow_on_as_declared` 6/6, `a_read_finds_only_the_record_it_names` 6/6 |
| is variant always | `temper-step` values | not tried before | closed, caught by `a_fire_commits_its_writes_and_follow_ons` 6/6, `a_fire_is_checked_at_the_position_it_fills` 6/6 |
| field set on the wrong field | `temper-step` values | not tried before | closed, caught by `a_caller_cannot_take_a_kernel_key` 6/6, `a_commit_holds_each_follow_on_as_declared` 6/6 |
| host header kept | `temper-egress` | caught by `egress_drops_a_supplied_host_header` 6/6 |  |
| host header case sensitive | `temper-egress` | caught by `egress_drops_a_supplied_host_header` 6/6 |  |
| cluster api only first hop | `temper-egress` | **passed**, 40 seeds | closed, caught by `egress_reads_a_path_as_its_far_side_would` 6/6 |
| cluster api names case kept | `temper-egress` | **passed**, 40 seeds | closed, caught by `egress_reads_a_path_as_its_far_side_would` 6/6 |
| port may change | `temper-egress` | caught by `egress_checks_every_redirect_hop` 6/6 |  |
| scheme may change | `temper-egress` | **passed**, 40 seeds | closed, caught by `egress_reads_a_path_as_its_far_side_would` 6/6 |
| host may change | `temper-egress` | caught by `egress_refusal_goes_to_the_next_move` 6/6, `egress_checks_every_redirect_hop` 5/6 |  |
| prefix not whole segments | `temper-egress` | caught by `egress_checks_every_redirect_hop` 6/6 |  |
| prefix not read decoded | `temper-egress` | **passed**, 40 seeds | closed, caught by `egress_reads_a_path_as_its_far_side_would` 6/6 |
| decoded only once | `temper-egress` | **passed**, 40 seeds | closed, caught by `egress_reads_a_path_as_its_far_side_would` 6/6 |
| no prefix check on a redirect | `temper-egress` | caught by `egress_checks_every_redirect_hop` 6/6 |  |
| redirects never end | `temper-egress` | caught by `egress_checks_every_redirect_hop` 6/6 |  |
| 303 keeps the method | `temper-egress` | **passed**, 40 seeds | closed, caught by `egress_a_redirect_asks_what_its_status_says` 6/6 |
| 302 keeps a post | `temper-egress` | **passed**, 40 seeds | closed, caught by `egress_a_redirect_asks_what_its_status_says` 6/6 |
| 307 becomes a get | `temper-egress` | **passed**, 40 seeds | closed, caught by `egress_a_redirect_asks_what_its_status_says` 6/6 |
| a get after redirect keeps a body | `temper-egress` | **passed**, 40 seeds | closed, caught by `egress_a_redirect_asks_what_its_status_says` 6/6 |
| hop said one short | `temper-egress` | caught by `egress_checks_every_redirect_hop` 6/6 |  |
| lost said failed | `temper-egress` | **passed**, 40 seeds | closed, caught by `egress_says_failed_only_when_nothing_left` 6/6 |
| not connected said unknown | `temper-egress` | **passed**, 40 seeds | closed, caught by `egress_says_failed_only_when_nothing_left` 6/6 |
| next move loses the hop | `temper-egress` | caught by `egress_checks_every_redirect_hop` 6/6, `egress_checks_the_address_it_reached` 6/6 |  |
| two causes one word | `temper-egress` | caught by `egress_refusal_goes_to_the_next_move` 6/6 |  |
| route egress reaches | `temper-egress` | caught by `egress_parses_a_destination_once` 6/6, `egress_refusal_goes_to_the_next_move` 6/6 |  |
| undotted path kept | `temper-egress` | caught by `egress_parses_a_destination_once` 6/6, `egress_checks_every_redirect_hop` 3/6 |  |
| query counts as path | `temper-egress` | caught by `egress_parses_a_destination_once` 5/6 |  |
| connection service reached as endpoint | `temper-egress` | **passed**, 40 seeds | closed, caught by `egress_reads_a_path_as_its_far_side_would` 6/6 |
| lookup first address only | `temper-egress` | passed 6 seeds, caught only further on, by `egress_refuses_private_addresses_in_any_form` 1/40 |  |
| reached elsewhere not noticed | `temper-egress` | caught by `egress_checks_the_address_it_reached` 6/6, `egress_refusal_goes_to_the_next_move` 6/6 |  |
| mapped v4 not private | `temper-egress` | caught by `egress_refuses_private_addresses_in_any_form` 6/6 |  |
| cgnat not private | `temper-egress` | **passed**, 40 seeds | closed, caught by `egress_refuses_every_address_a_name_gives` 6/6 |
| ula not private | `temper-egress` | caught by `egress_refuses_private_addresses_in_any_form` 1/6 |  |
| 6to4 not read | `temper-egress` | **passed**, 40 seeds | closed, caught by `egress_refuses_every_address_a_name_gives` 6/6 |
| credentials taken | `temper-egress` | **passed**, 40 seeds | closed, caught by `egress_says_why_the_one_parse_refused` 6/6 |
| backslash taken | `temper-egress` | caught by `egress_parses_a_destination_once` 5/6 |  |
| number host taken | `temper-egress` | caught by `egress_refusal_goes_to_the_next_move` 6/6 |  |
| host keeps its case | `temper-egress` | caught by `egress_refuses_private_addresses_in_any_form` 4/6 |  |
| port zero taken | `temper-egress` | **passed**, 40 seeds | closed, caught by `egress_says_why_the_one_parse_refused` 6/6 |
| multicast reached | `temper-egress` | **passed**, 40 seeds | closed, caught by `egress_refuses_every_address_a_name_gives` 6/6 |
| txn now is monotonic | `temper-host` | caught by `commit_time_never_goes_back` 6/6, `log_with_a_live_arming_has_its_timer` 2/6 |  |
| send under no scope | `temper-host` | passed 6 seeds, caught only further on, by `corrupted_upload_never_lands` 8/8, `every_protocol_step_is_judged` 8/8 |  |
| give up never forgotten | `temper-host` | **passed**, 8 seeds | closed, caught by `a_give_up_is_one_commit_of_its_arming` 6/6 |
| give up always forgotten | `temper-host` | passed 6 seeds, caught only further on, by `timer_give_up_is_recorded` 8/8 |  |
| scope refusal ignored | `temper-host` | **passed**, 8 seeds | closed, caught by `an_actor_in_no_scope_serves_nothing` 6/6 |
| start hook error ignored | `temper-host` | **passed**, 8 seeds | No machine's start fails yet. **still passes**, 6 seeds |
| timer retries ignored | `temper-host` | caught by `a_fire_is_one_append_of_the_whole_move` 1/6 |  |
| timer attempt reset | `temper-host` | **passed**, 8 seeds | No machine reads a timer's attempt yet. **still passes**, 6 seeds |
| timer deadline now | `temper-host` | **passed**, 8 seeds | No machine reads a timer's deadline yet: it reads its arming's due time. **still passes**, 6 seeds |
| handler error is empty reply | `temper-host` | caught by `failed_read_is_never_absent_or_a_create` 6/6, `failures_hold_a_code_and_a_fixed_sentence` 6/6 |  |
| timer run error swallowed | `temper-host` | caught by `log_with_a_live_arming_has_its_timer` 6/6, `timer_out_of_retries_ends_in_a_journaled_give_up` 6/6 |  |
| platform log sends under app shape | `temper-host` | **passed**, 8 seeds | A platform log sends nothing yet. **still passes**, 6 seeds |
| list ignores the limit | `temper-host` | passed 6 seeds, caught only further on, by `list_takes_a_start_and_a_limit` 8/8 |  |
| list ignores the start | `temper-host` | passed 6 seeds, caught only further on, by `list_takes_a_start_and_a_limit` 8/8 |  |
| cancel is not passed on | `temper-host` | caught by `a_fire_is_one_append_of_the_whole_move` 2/6 |  |
| sends ride on another tickets check | `vendor/temperd` | caught by `corrupted_upload_never_lands` 6/6, `every_protocol_step_is_judged` 6/6 |  |
| check reads a far sibling | `vendor/temperd` | caught by `corrupted_upload_never_lands` 6/6, `rare_steps_are_judged` 6/6 |  |
| router answers reads early | `vendor/temperd` | caught by `a_log_replays_as_the_run_did` 6/6, `answered_writes_are_in_every_later_restore` 6/6 |  |
| reply bound one file early | `vendor/temperd` | caught by `a_decision_names_the_positions_it_read` 6/6, `a_deleted_app_is_gone_for_good` 6/6 |  |
| fence ignores the epoch | `vendor/temperd` | **passed**, 30 seeds | Open. The fence would have to read its own holder at a later epoch, and a process that hands an actor off and takes it back has dropped the hold that was waiting. Argued, not shown. **still passes**, 6 seeds |
| partition heals a moment after a boot | `temper-sim` | caught by `a_decision_names_the_positions_it_read` 6/6, `a_deleted_app_is_gone_for_good` 6/6 |  |
| full disk freed after first refusal after boot | `temper-sim` | caught by `a_decision_names_the_positions_it_read` 6/6, `a_deleted_app_is_gone_for_good` 6/6 |  |
| roll never drains | `temper-sim` | caught by `faults_stay_on_through_an_install_and_a_roll` 6/6 |  |
| install never runs | `temper-sim` | caught by `faults_stay_on_through_an_install_and_a_roll` 6/6 |  |
| partition heals when a window opens | `temper-sim` | caught by `a_decision_names_the_positions_it_read` 6/6, `a_deleted_app_is_gone_for_good` 6/6 |  |
| frames already sent cross a cut | `temper-sim` | caught by `a_deleted_app_is_gone_for_good` 6/6, `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| answers cross a cut | `temper-sim` | caught by `a_deleted_app_is_gone_for_good` 6/6, `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| a death heard across a cut | `temper-sim` | caught by `a_deleted_app_is_gone_for_good` 6/6, `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| a node gone for good comes back | `temper-sim` | caught by `a_decision_names_the_positions_it_read` 6/6, `a_deleted_app_is_gone_for_good` 6/6 |  |
| bucket requests cross a cut | `temper-sim` | caught by `a_decision_names_the_positions_it_read` 6/6, `a_deleted_app_is_gone_for_good` 6/6 |  |
| a full disk refuses nothing of plain files after boot | `temper-sim` | **passed**, 6 seeds | Only the count a scenario reads goes up, on a disk that did refuse. Nothing the code does changes. |
| plain files ignore a full disk | `temper-sim` | not tried before | closed, caught by `full_disk_stays_full_through_a_restart` 6/6, `platform_names_stay_out_of_tenant_reach` 6/6 |

## Load

Sesh, 9 November: an audit saw only 1 to 29 answered requests per run under faults in commit-core, with logs of 1 to 18 rows, and FoundationDB's simulator runs workloads of production size through faults.

### Before

What each group of scenarios asked of the system under faults, on main at b05400d8, with S-COMMIT-03 in. Counted inside `Sim` by a patch that never landed, on 8 seeds of every scenario, for every `Sim` under faults that took more than 200 scheduled steps. Each cell is median / most, per `Sim` run. CPU is per scenario and seed, at the checks' opt-level 3, on a busy machine. The whole suite cost 62.5 CPU-seconds per seed.

"Answered" counts calls a caller heard a reply to. "Commits" counts runs whose transaction went in, and a repeat answered from its receipt is one. "Longest log" is the most rows one actor's log held on any view. "Killed in recovery" counts nodes that died in their own recovery, as the harness saw it. "Timers run" counts runs of a timer begun.

| Group | Runs | Answered | Commits | Longest log | Killed in recovery | Timers run | Sim. seconds | Steps | CPU s per seed |
|---|---|---|---|---|---|---|---|---|---|
| egress/declared-destinations | 48 | 19 / 32 | 25.5 / 43 | 2 / 2 | 2.5 / 22 | 0 / 0 | 153 / 626 | 1543 / 4954 | 0.12 / 0.30 |
| host/conformance | 80 | 12 / 100 | 37.5 / 160 | 20 / 62 | 6 / 64 | 0 / 33 | 121 / 1319 | 1645 / 10671 | 0.06 / 0.70 |
| kernel/app-input | 8 | 61 / 72 | 71.5 / 105 | 32.5 / 43 | 11.5 / 18 | 0 / 0 | 218 / 403 | 4271 / 4397 | 2.17 / 2.53 |
| kernel/commit-core | 64 | 28 / 89 | 55 / 122 | 7 / 20 | 15 / 26 | 0 / 13 | 247 / 603 | 3456 / 3840 | 0.20 / 0.28 |
| kernel/confirmed-outcomes | 96 | 96 / 181 | 138 / 188 | 7 / 22 | 5.5 / 17 | 0 / 0 | 103 / 768 | 2734 / 5473 | 0.14 / 1.43 |
| kernel/idempotent-retries | 80 | 50.5 / 155 | 81 / 187 | 21 / 88 | 11.5 / 21 | 0 / 17 | 248 / 2678957 | 3547.5 / 5414 | 0.25 / 0.91 |
| kernel/timers | 40 | 23 / 130 | 36 / 181 | 9.5 / 24 | 1 / 12 | 5 / 25 | 2050 / 3089 | 8694.5 / 23222 | 0.21 / 0.56 |
| sim/foundation | 1355 | 23 / 234 | 51 / 235 | 16 / 106 | 3 / 31 | 0 / 15 | 58 / 545 | 1710 / 3630 | 1.26 / 15.54 |
| sim/trace_check | 72 | 8 / 21 | 31 / 51 | 12 / 19 | 13 / 22 | 4 / 9 | 165 / 324 | 2747 / 2886 | 0.14 / 1.10 |
| tenant/platform-logs-and-apps | 263 | 34 / 67 | 45 / 75 | 9 / 17 | 16 / 36 | 0 / 0 | 1489 / 3084 | 8421 / 8719 | 0.64 / 3.24 |

Where the requests went, summed over the same runs. "Caller died" means the node the call came in by died first. "Never ran" and "Unknown" are what the runtime told the caller. "Steps with a node recovering" is the share of scheduled steps with any node on its way up or restoring an actor.

| Group | Sent | Answered | Caller died | Never ran | Unknown | Handler failed | Still out | Steps per answer | Crashes per 1000 steps | Steps with a node recovering |
|---|---|---|---|---|---|---|---|---|---|---|
| egress/declared-destinations | 1634 | 60% | 12% | 17% | 9% | 2% | 0% | 41 | 10.2 | 41% |
| host/conformance | 15859 | 13% | 30% | 25% | 27% | 1% | 3% | 128 | 9.1 | 70% |
| kernel/app-input | 2568 | 19% | 21% | 17% | 26% | 13% | 3% | 31 | 7.6 | 80% |
| kernel/commit-core | 15094 | 13% | 30% | 28% | 26% | 0% | 3% | 100 | 11.0 | 79% |
| kernel/confirmed-outcomes | 18666 | 45% | 21% | 15% | 19% | 0% | 0% | 94 | 7.0 | 53% |
| kernel/idempotent-retries | 21442 | 20% | 25% | 22% | 30% | 1% | 2% | 82 | 8.7 | 74% |
| kernel/timers | 2296 | 44% | 23% | 7% | 25% | 0% | 0% | 89 | 1.4 | 24% |
| sim/foundation | 195857 | 28% | 19% | 22% | 22% | 2% | 8% | 133 | 7.5 | 69% |
| sim/trace_check | 13930 | 5% | 33% | 27% | 28% | 3% | 5% | 127 | 11.1 | 83% |
| tenant/platform-logs-and-apps | 22544 | 39% | 21% | 19% | 20% | 1% | 0% | 64 | 9.5 | 32% |

### What stops the load

Measured with one experiment, a scratch scenario of 16 clients over 16 of commit-core's orders, on 12 seeds, changing one thing at a time. Each number is the median answered per run. The patch is on the local branch `scratch/load-measure`, at 94236ab3 and so before S-COMMIT-03, and it never landed.

| Tried | Answered per run | What it says |
|---|---|---|
| 3,000 steps as they are | 6.5 | |
| Clients that give up when an attempt fails | 5.5 | Retries alone buy almost nothing |
| 6,000, 12,000, 24,000 steps | 13, 26, 42.5 | Steps scale it, at about 1 answer per 500 steps |
| No faults at all, 3,000 and 12,000 steps | 144.5, 646.5 | The faults' density costs a factor of 22 |
| No faults, Request move at 400, 1,000, 2,500 of 10,000 (8 orders, 12,000 steps) | 678.5, 704, 708.5 | The Request move is no limit: an answer takes 17 transitions at best |
| Advance move at 800, not 200, with one draw for a fault in 8 (8 orders, 12,000 steps) | 157.5, not 330.5 | More time per step hurts: leases expire under the queue |
| 8, 16, 32 orders, one draw in 4 (8 clients, 12,000 steps) | 183.5, 140.5, 112.5 | More records hurts: more restores |
| 8 or 32 clients over 16 orders, one draw in 4 (12,000 steps) | 140.5, 107 | More clients hurts: more is out when a node dies |

Spacing the draws for a fault, at 6,000 steps, with one draw for each 1, 2, 4, 8 and 16 transitions:

| Which draws are spaced | 1 in 1 | 1 in 2 | 1 in 4 | 1 in 8 | 1 in 16 |
|---|---|---|---|---|---|
| Only the usual draw | 13 | 20.5 | 20.5 | 28.5 | 25.5 |
| Only the draw that goes for a recovering node | 13 | | | 36.5 | 48 |
| Both | 13 | 30 | 58 | 98 | 168 |

So the limit was none of too few steps, callers dying with their node, no retries, too few records or too few clients. Each of those matters only once a request can finish between two faults, and it could not:

- A request needs at least 17 transitions and usually far more, and a node died about every 90.
- A recovering node draws for a fault on top of the usual draw, at about 24 in 100 per transition (`FaultKind::weight_in_recovery`), written for a recovery that "takes few transitions". A node counts as recovering while any actor on it is restoring, so under load that is nearly always: 88% of steps in the first row, against 3% to 32% with no faults. So under load, faults drawn at recovery's rate apply nearly all the time. Spare the recovering node (`Plant::OwnRecoverySpared`) and the same heavy scenario answers 930 per run, and kills almost none in recovery.
- A crash then takes every actor on the node, each needs a new claim and restore, and those keep the nodes recovering. The run stays in that loop.

### What changed

- **A workload driver**, `temper_sim::clients`: many clients over many records, each asking one thing at a time through the production path, on whichever node the seed picks, and asking again under the same key when an attempt fails, when its node dies, or when it has waited too long. It is generic over an app's moves (`Asks`).
- **`Options::work_between_faults`**: how many ordinary moves come between two draws for a fault. Every fault kind and weight stays, recovery's draw included, with both draws spaced alike. It is 0 by default. All 99 scenarios on 3 seeds gave the same trace with it and without (297 of 297), so the default schedule did not change.
- **`Sim::faults_end` and `Sim::clocks_agree`**: the draws stop, the clocks come back, and the schedule goes on, so a last look goes through the same path with nothing hurried.

Spacing the draws does lower the rate per transition, and the heavy scenarios accept that, as Sesh allowed: more work between faults, never a kind turned off or a weight changed. A heavy run has about 2.5 times the harm of a commit-core run in a run about 7 times as long, so harm per 1,000 steps falls from about 42 to about 15, and nodes killed in recovery per 1,000 steps fall from about 4.3 to about 0.9. Each run's total is still higher than before, and the floors hold it there.

### After

The two heavy scenarios, `answers_hold_under_heavy_load` over commit-core's orders and `timers_fire_once_under_heavy_load` over the timers' tickets: 16 clients, every default fault, one draw for a fault in 8 transitions, 24,000 steps under faults, then a last look with the faults over. Rows per run are per `Sim`, from 200 seeds of each at 7dc108d5, with what a look showed printed by a patch that never landed. Commits, timers run, simulated seconds and steps come from the same patch as the table above, and cover the whole `Sim`, last look included. CPU is from 200 seeds with no patch, at 4f3e7e1e. Each cell is median, with the lowest and highest in brackets where they matter. The "before" columns are the groups' rows above.

| Per run | commit-core before | `answers_hold_under_heavy_load` | timers before | `timers_fire_once_under_heavy_load` |
|---|---|---|---|---|
| Answered under faults | 28 (most 89) | 346 (198 to 750) | 23 (most 130) | 487 (298 to 869) |
| Killed in recovery | 15 (most 26) | 22 (11 to 42) | 1 (most 12) | 21 (9 to 40) |
| Harm from any fault | 144 (most 240) | 369 (173 to 658) | 21.5 (most 64) | 361 (164 to 562) |
| Harm to a node in its own recovery |  | 271 (128 to 477) |  | 226 (109 to 448) |
| Commits | 55 (most 122) | 755 (481 to 1,230) | 36 (most 181) | 1,268 (783 to 1,684) |
| Rows in actors' own logs |  | 304 (176 to 630) |  | 360 (216 to 674) |
| Longest actor's own log | 7 (most 20), of any view | 26 (8 to 55) | 9.5 (most 24), of any view | 19 (5 to 61) |
| Timers run | 0 (most 13) | 0 | 5 (most 25) | 130 (75 to 189) |
| Armings fired, in actors' own logs |  | 0 |  | 70 (47 to 110) |
| Armings given up on, in actors' own logs |  | 0 |  | 5 (1 to 10) |
| Armings ended with nothing asking, in actors' own logs |  | 0 |  | 14 (5 to 38) |
| Restores holding a receipt |  | 175 (117 to 224) |  | 284 (227 to 384) |
| Repeats told their first receipt |  | 210 (148 to 302) |  | 136 (92 to 210) |
| Simulated seconds | 247 | 720 | 2,050 | 1,846 |
| Steps | 3,456 | 26,630 | 8,695 | 38,539 |
| CPU-seconds per seed | 0.20 (most 0.28) | 3.38 (p90 4.31, most 8.99) | 0.21 (most 0.56) | 5.00 (p90 6.84, most 13.48) |

A seed takes one run, and takes another only if that run is under a floor, so the most is what a second or third run costs: 11 of 200 seeds of the first took more than one, and 17 of 200 of the second. Together they add about 8 CPU-seconds per seed to the suite's 62.5. The timers' before spends its simulated time waiting with no asks, and its seconds include that.

### With the bucket's ceiling

Finding 50: the simulated bucket served about 30 requests a simulated second however many waited, and that is what stopped nodes. `Options::bucket_ceiling` lifts it, 1 by default so no other schedule moves, and both heavy scenarios ask for 4. The orders' also runs 28,000 steps and 128 last asks. The timers' has the floors it first had, which were lowered to fit bad seeds. No floor went down. Over 1,000 seeds of each at 7410524e, per run, median (lowest to highest):

| Per run | `answers_hold_under_heavy_load` | `timers_fire_once_under_heavy_load` |
|---|---|---|
| Looks that failed | 0 | 0 |
| Looks that took more than one seed | 14 | 127 |
| Answered under faults | 329 (135 to 699) | 524 (196 to 1,030) |
| A caller told of a commit | 293 (127 to 595) | 326 (99 to 769) |
| Killed in recovery | 27 (6 to 57) | 21 (6 to 44) |
| Stops after the faults | 0.57 | 0.49 |
| Last arming ended after the asking stopped, minutes | | 9.3 (most 12.6) |
| CPU-seconds per seed | 4.78 (p90 5.65, most 12.02) | 5.75 (p90 9.35, most 20.35) |

The timers' costs more than 5 CPU-seconds, because a seed under a floor takes another whole run, and 127 of 1,000 do. The numbers in "After" above are from before this.

### What the scenarios read

A view is a node's database as it stands, and it can hold a tail no one was told of, which is then lost with its node. So in both scenarios a view only ever breaks a rule that holds of any log: a key in it twice, a fire before its time or twice, a row out of place, a commit not naming its next due time, or a receipt its epoch owes that isn't there. A view never says that something happened.

What a run did, and what must hold at its end, comes from each actor's own log: when the clients have stopped, each actor is asked by a move no app declares. It is refused and writes nothing, and its reply passes the same check as any other. What that move read, once a check that found its holder still the owner has let it go, is that actor's own log, and every receipt must be in it. The counts of fires and give-ups the floors stand on are read from those logs.

When the faults end the clocks come back to agreeing. A skew is the machine's and no fault's end ends it, so a skew wider than a lease of 3 seconds went on stopping nodes through the last look.

### The floor

Each heavy scenario's `enough` runs seeds until they have shown what it looks for, at least one and at most three, or five for `timers_fire_once_under_heavy_load` on Sesh's ruling (finding 43), and fails on an assertion if the count per run is under its floor. They sit a little under what the worst three seeds in a row reach, so a seed that falls short takes another, and a fall that lasts fails.

| Per run | `answers_hold_under_heavy_load` | `timers_fire_once_under_heavy_load` |
|---|---|---|
| Answered under faults | 190 | 320 |
| A caller told of a commit | 170 | 160 |
| Killed in recovery | 11 | 11 |
| Repeats told their first receipt | 145 | |
| Restores holding a receipt | 115 | |
| Armings fired, in the actors' own logs | | 47 |
| Armings given up on, in the actors' own logs | | 1 |
| Armings ended with nothing asking, in the actors' own logs | | 4 |
| Runs in which a host's chosen delivery ran | | 1 |

### Wrong changes these scenarios must fail on

`timers_fire_once_under_heavy_load` passed 12 seeds with a fire's checks, the give-up record and the wake's way out together, since it asked and read in ways that hid all three. A client's ask woke what the wake's way should have, no delivery was ever early or spent, and no ticket ever ran out of retries. So it now has doomed tickets whose every delivery fails, a host that chooses deliveries between rounds as `a_delivery_fires_only_a_live_due_arming` does, 20 minutes with nothing asking, and actors' own logs in which nothing may be newer than the asking.

Each row is one wrong change in a scratch tree. "Before" is the scenario as it first landed. "Now" is the scenario as it stands, on 12 seeds, for the first five rows. The rest ran on 8 seeds, against the scenarios as they first landed, whose checks of them have not changed. A number under 12 means the rest of those seeds passed. `checks/60-dst` runs each scenario on 3 seeds a commit, the first run twice (decision 138), so a wrong change caught on few seeds can pass it. Only the background checks' continuous machine runs 200 seeds and more, and it is red on any one that fails.

| Wrong change | Code | Before | Now |
|---|---|---|---|
| A fire's checks out: a delivery fires what it is given, live or not, due or not | `temper-kernel/commit.rs` | **passed**, 12 seeds | caught, 10/12: a fire before its arming's due time, or one naming no arming |
| The give-up record out: a timer out of retries is dropped with nothing written | `vendor/temperd/crates/execution/src/run.rs` | **passed**, 12 seeds | caught, 12/12: its actor's own log leaves the arming live |
| The wake's way out: a wake for an actor another node owns goes nowhere | `vendor/temperd/crates/messaging/src/router.rs` | **passed**, 12 seeds | caught, 12/12: a fire that came only once a look asked |
| Only the due check out | `temper-kernel/commit.rs` | **passed**, 8 seeds | caught, 7/12 |
| Only the live check out | `temper-kernel/commit.rs` | **passed**, 8 seeds | caught, 10/12 |
| A repeat runs again, with no dedup | `temper-kernel/commit.rs` | caught | caught by both, 8/8: a repeat refused against its own receipt |
| A repeat is told it applied | `temper-kernel/commit.rs` | caught | caught by both, 8/8 |
| A repeat is told another position | `temper-kernel/dedup.rs` | caught | caught by both, 8/8 |
| A reply goes before its write is stored | `vendor/temperd/crates/ownership/src/actor.rs` | caught | caught by both, 8/8: the runtime's audit and the trace check |
| No fault goes for a recovering node (`Plant::OwnRecoverySpared`) | scenario's options | caught | caught by both, 8/8: under the floor for nodes killed in recovery |
| Faults off through recovery (`Plant::FaultsOffThroughRecovery`) | scenario's options | caught | caught by both, 8/8: the same floor |
| Faults off once a node has died (`Plant::FaultsOffOnceANodeDied`) | scenario's options | caught | caught by both, 8/8: the simulator's watch |

## The second round

Sesh, 9 November: a second round, on the code the first didn't reach. That is the Cedar authorizer, verifying a caller, the read authorizer, platform moves and the vault, `temper-step`'s value side and the pinned runtime, and then an app's control actor, what a node serves and how a Quint app reaches the step. The form is the first round's: each row is one wrong change in a scratch copy, and one that passes is a gap in the scenarios and not a bug.

Wrong changes tried: 364. Passed every scenario before: 192, of the 361 that ran before. Still passing now: 21, each with its reason in its row. Three more were wrong changes to the code this round wrote for finding 35, so they have no before. Of those, one still passes.

- **Before** is the scenarios on main before this round's own came in. The Cedar authorizer, a caller, the read authorizer, platform moves and the vault ran at d0f93e0f. The value side, the runtime, the control actor and what a node serves ran at d472cec5, which is 29baab93 and the two fixes this round had landed by then. The Quint path and the host ran at 5cc17195, and the Quint operators written with signs at 73522436, so a row names only what stood when it ran, and no row's Before names a scenario of this round. A wrong change ran on six seeds of the scenarios nearest its code, two of the others that claim that code, and one of every other scenario but `crash_between_every_pair_of_writes` and `plant_faults_off_before_restart_is_caught`, which are the two slowest. So **passed** is on fewer seeds than the first round's, and a rare catch could be missed. `5/6` is how many of the seeds tried failed.
- **Now** is what this round's new scenarios catch, on six seeds. The new scenarios are named under "What came of it". A row caught before was not run again.
- `platform_names_stay_out_of_tenant_reach` failed on the clean copy at d0f93e0f, on a bundle's route, so the sweeps left it out. It passes at 73522436, so it ran then, on one seed, against each row in the last column that still passes, and caught none. It was not run against the rest.
- Every wrong change here sits behind a switch read at run time, in one throwaway copy built once, which is how this many could run. With every switch off, three scenarios gave the same trace hash as the clean build.
- A row marked argued was reasoned from the code and not shown by a run.

This table is kept by hand from the runs. No check reads it.

| Wrong change | Code | Before | Now |
|---|---|---|---|
| permit and forbid swapped | `temper-policy` | caught by `record_fields_named_like_the_request` 6/6, `input_keys_named_like_the_request` 6/6 |  |
| forbids dropped from the set | `temper-policy` | caught by `record_fields_named_like_the_request` 6/6, `input_keys_named_like_the_request` 6/6 |  |
| permit condition dropped | `temper-policy` | caught by `record_fields_named_like_the_request` 6/6, `input_keys_named_like_the_request` 6/6 |  |
| forbid condition dropped | `temper-policy` | caught by `erroring_statement_is_never_skipped` 6/6, `engine_error_on_a_fire_is_journaled` 6/6 |  |
| forbid condition read as false | `temper-policy` | caught by `record_fields_named_like_the_request` 6/6, `input_keys_named_like_the_request` 6/6 |  |
| permit by read condition read as true | `temper-policy` | caught by `reads_and_guards_require_authorization` 6/6 |  |
| forbid of a kind never holds | `temper-policy` | caught by `a_kind_on_the_list_is_read_and_no_other` 6/6, `a_forged_claim_changes_nothing` 6/6 |  |
| forbid of a kind misses an unknown kind | `temper-step` cedar_form | caught by `a_kind_on_the_list_is_read_and_no_other` 6/6, `a_forged_claim_changes_nothing` 6/6 |  |
| forbid of a kind holds only for an unknown kind | `temper-step` cedar_form | caught by `a_kind_on_the_list_is_read_and_no_other` 6/6, `the_cap_and_the_forbid_with_cedar` 6/6 |  |
| forbid of a kind holds for any agent | `temper-policy` | caught by `a_kind_on_the_list_is_read_and_no_other` 6/6, `a_forged_claim_changes_nothing` 6/6 |  |
| forbid of a kind drops its condition | `temper-policy` | caught by `a_kind_on_the_list_is_read_and_no_other` 6/6, `the_cap_and_the_forbid_with_cedar` 6/6 |  |
| permit of a kind is any agent | `temper-policy` | caught by `the_cap_and_the_forbid_with_cedar` 6/6 |  |
| agent of no kind is in nothing | `temper-policy` | caught by `a_kind_on_the_list_is_read_and_no_other` 6/6, `a_forged_claim_changes_nothing` 6/6 |  |
| a kind in a condition passes an unknown kind | `temper-policy` | caught by `a_kind_on_the_list_is_read_and_no_other` 6/6, `a_forged_claim_changes_nothing` 6/6 |  |
| owner mark ignored | `temper-policy` | **passed** | closed, caught by `a_grant_gives_only_what_it_names` 6/6 |
| everyone is an owner | `temper-policy` | **passed** | closed, caught by `a_grant_gives_only_what_it_names` 6/6 |
| the approver is an owner | `temper-kernel/policy.rs` | **passed** | closed, caught by `a_grant_gives_only_what_it_names` 6/6 |
| a role counts as a group of its name | `temper-policy` | **passed** | closed, caught by `a_grant_gives_only_what_it_names` 6/6 |
| a group counts as a role of its name | `temper-policy` | **passed** | closed, caught by `a_grant_gives_only_what_it_names` 6/6 |
| an agent holds its person's grants | `temper-kernel/policy.rs` | **passed** | closed, caught by `a_grant_gives_only_what_it_names` 6/6 |
| every grant is everyone's | `temper-kernel/policy.rs` | caught by `record_fields_named_like_the_request` 6/6, `input_keys_named_like_the_request` 6/6 |  |
| an imported app is any app | `temper-policy` | **passed** | closed, caught by `a_grant_gives_only_what_it_names` 6/6 |
| a statement of no import applies to anyone | `temper-policy` | **passed** | closed, caught by `a_grant_gives_only_what_it_names` 6/6 |
| a read of named fields lets every field | `temper-policy` | caught by `reads_and_guards_require_authorization` 6/6 |  |
| a read of every field leaves out the stamps | `temper-policy` | caught by `reads_and_guards_require_authorization` 6/6 |  |
| a read statement covers that field of any record | `temper-policy` | caught by `reads_and_guards_require_authorization` 6/6 |  |
| a statement covers every action | `temper-policy` | caught by `record_fields_named_like_the_request` 6/6, `input_keys_named_like_the_request` 6/6 |  |
| a group statement holds for anyone | `temper-policy` | caught by `record_fields_named_like_the_request` 6/6, `input_keys_named_like_the_request` 6/6 |  |
| a role statement holds for anyone | `temper-policy` | caught by `record_fields_named_like_the_request` 6/6, `input_keys_named_like_the_request` 6/6 |  |
| an owners statement holds for any person | `temper-policy` | **passed** | closed, caught by `a_grant_gives_only_what_it_names` 6/6 |
| an app reads as a person | `temper-policy` | caught by `record_fields_named_like_the_request` 6/6, `input_keys_named_like_the_request` 6/6 |  |
| an agent reads as a person | `temper-policy` | caught by `record_fields_named_like_the_request` 6/6, `input_keys_named_like_the_request` 6/6 |  |
| anonymous reads as a person | `temper-policy` | caught by `record_fields_named_like_the_request` 6/6, `input_keys_named_like_the_request` 6/6 |  |
| the platform reads as an app | `temper-policy` | caught by `record_fields_named_like_the_request` 6/6, `input_keys_named_like_the_request` 6/6 |  |
| not dropped from a condition | `temper-policy` | caught by `record_fields_named_like_the_request` 6/6, `input_keys_named_like_the_request` 6/6 |  |
| a caller's kind in a condition always holds | `temper-policy` | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| a caller's kind in a condition is always a person | `temper-policy` | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| less is less or equal in a condition | `temper-policy` | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| less or equal is less in a condition | `temper-policy` | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| greater is greater or equal in a condition | `temper-policy` | caught by `a_condition_with_no_form_is_never_dropped` 6/6 |  |
| greater or equal is greater in a condition | `temper-policy` | caught by `a_forged_claim_changes_nothing` 6/6 |  |
| not equal is equal in a condition | `temper-policy` | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| add subtracts in a condition | `temper-policy` | caught by `erroring_statement_is_never_skipped` 6/6 |  |
| subtract adds in a condition | `temper-policy` | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| multiply adds in a condition | `temper-policy` | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| contains reads the other way | `temper-policy` | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| subset reads the other way | `temper-step` cedar_form | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| implies loses its not | `temper-step` cedar_form | caught by `a_condition_with_no_form_is_never_dropped` 6/6 |  |
| if and only if reads as not equal | `temper-step` cedar_form | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| time plus subtracts in a condition | `temper-step` cedar_form | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| negate dropped from a condition | `temper-policy` | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| if's branches swapped | `temper-policy` | caught by `a_condition_with_no_form_is_never_dropped` 6/6 |  |
| and reads as or | `temper-policy` | caught by `a_condition_with_no_form_is_never_dropped` 6/6 |  |
| or reads as and | `temper-policy` | caught by `a_condition_with_no_form_is_never_dropped` 6/6 |  |
| a many keeps only its first two | `temper-policy` | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| empty and is false | `temper-step` cedar_form | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| empty or is true | `temper-step` cedar_form | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| a list in a condition counts from one | `temper-step` cedar_form | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| a sum's value loses its payload | `temper-policy` | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| a variant in a condition loses its payload | `temper-step` cedar_form | caught by `a_condition_with_no_form_is_never_dropped` 6/6 |  |
| a record's stamps read swapped | `temper-step` cedar_form | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| a record's field reads the input | `temper-step` cedar_form | caught by `record_fields_named_like_the_request` 6/6 |  |
| an input reads the record | `temper-step` cedar_form | caught by `input_keys_named_like_the_request` 6/6 |  |
| acting for reads as the caller's id | `temper-policy` | caught by `record_fields_named_like_the_request` 6/6 |  |
| an agent's person reads as the agent | `temper-policy` | **passed** | closed, caught by `acting_for_is_the_person_behind_the_move` 6/6 |
| no person is a user | `temper-policy` | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| cause read as a request | `temper-policy` | caught by `cause_is_in_every_request` 6/6 |  |
| the authorizer's time left out | `temper-policy` | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| the authorizer's time frozen at zero | `temper-policy` | **passed** | closed, caught by `a_read_is_decided_for_who_asks` 6/6 |
| an error beside a permit permits | `temper-policy` | caught by `erroring_statement_is_never_skipped` 6/6 |  |
| work counts values alone | `temper-policy` | **passed** | closed, caught by `a_request_is_weighed_before_it_is_read` 6/6 |
| a read's work is one field's | `temper-policy` | **passed** | closed, caught by `a_request_is_weighed_before_it_is_read` 6/6 |
| the budget not read | `temper-policy` | caught by `exhausted_budget_is_an_engine_error` 6/6 |  |
| the work ceiling not read | `temper-policy` | **passed** | closed, caught by `a_request_is_weighed_before_it_is_read` 6/6 |
| the input not counted | `temper-policy` | caught by `exhausted_budget_is_an_engine_error` 6/6 |  |
| a record's fields not counted | `temper-policy` | **passed** | closed, caught by `a_request_is_weighed_before_it_is_read` 6/6 |
| a number past 64 bits reads as zero | `temper-policy` | caught by `erroring_statement_is_never_skipped` 6/6 |  |
| a negative number loses its sign | `temper-policy` | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| a resource in the policy has no type's name | `temper-policy` | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| a blob's size reads as zero | `temper-policy` | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| a user's id value reads as another type | `temper-policy` | caught by `record_fields_named_like_the_request` 6/6 |  |
| a principal value reads as a person | `temper-policy` | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| cause of a read part: a stamp field of input | `temper-step` cedar_form | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| signature not checked | `temper-kernel/presentation.rs` | caught by `verification_answers_three_ways` 6/6 |  |
| signature over the claims alone | `temper-kernel/presentation.rs` | caught by `two_principals_forge_nothing` 6/6 |  |
| expired accepted | `temper-kernel/presentation.rs` | caught by `verification_answers_three_ways` 6/6 |  |
| good through its last second | `temper-kernel/presentation.rs` | caught by `verification_answers_three_ways` 4/6 |  |
| a credential with no exp never expires | `temper-kernel/presentation.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| any algorithm its header names | `temper-kernel/presentation.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| no algorithm named is taken | `temper-kernel/presentation.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| key id not read: the first key | `temper-kernel/presentation.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| key id not read: any key that verifies | `temper-kernel/presentation.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| a key's curve not read | `temper-kernel/presentation.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| a claim that comes twice is taken | `temper-kernel/presentation.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| base64 written more than one way | `temper-kernel/presentation.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| more than three pieces taken | `temper-kernel/presentation.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| any scheme taken | `temper-kernel/presentation.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| a credential of any size read | `temper-kernel/presentation.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| a blank subject taken | `temper-kernel/presentation.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| a blank audience taken | `temper-kernel/presentation.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| text after the object taken | `temper-kernel/presentation.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| two authorizations: the first read | `temper-kernel/caller.rs` | caught by `a_credential_acts_only_in_its_tenant` 6/6 |  |
| tenant headers that disagree taken | `temper-kernel/caller.rs` | caught by `a_credential_acts_only_in_its_tenant` 6/6 |  |
| a credential under another tenant's route taken | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| a body naming another tenant taken | `temper-kernel/caller.rs` | caught by `a_credential_acts_only_in_its_tenant` 6/6 |  |
| a header naming another tenant taken | `temper-kernel/caller.rs` | caught by `a_credential_acts_only_in_its_tenant` 6/6 |  |
| the platform may name a tenant | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| the platform may call under a route | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| anonymous takes the tenant it names | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| anonymous under no route is refused as naming | `temper-kernel/caller.rs` | caught by `a_credential_acts_only_in_its_tenant` 6/6 |  |
| anonymous may name another tenant | `temper-kernel/caller.rs` | caught by `a_credential_acts_only_in_its_tenant` 6/6 |  |
| bound to one app is good at any | `temper-kernel/caller.rs` | caught by `a_credential_acts_only_in_its_tenant` 6/6 |  |
| revoked taken | `temper-kernel/caller.rs` | caught by `verification_answers_three_ways` 6/6 |  |
| erased id still given | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| an erased count not followed | `temper-kernel/caller.rs` | **passed** | The authorizer still walks erased ids one at a time and reaches the same id. It only asks more. **still passes**, 6 seeds |
| a kind off the list read | `temper-kernel/caller.rs` | caught by `kinds_come_from_the_binding_alone` 6/6 |  |
| a kind read by its start | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| a person reads a kind | `temper-kernel/caller.rs` | caught by `a_kind_on_the_list_is_read_and_no_other` 2/2 |  |
| no mark yields a person | `temper-kernel/caller.rs` | caught by `marks_say_what_a_binding_yields` 6/6 |  |
| a client id ignored | `temper-kernel/caller.rs` | caught by `two_principals_forge_nothing` 6/6 |  |
| an agent's id ignores its program | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| an agent's id ignores its issuer | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| a person's id ignores its issuer | `temper-kernel/caller.rs` | caught by `principal_ids_are_opaque` 6/6 |  |
| a person's id ignores its subject | `temper-kernel/caller.rs` | caught by `principal_ids_are_opaque` 6/6 |  |
| a person's id ignores its erasures | `temper-kernel/caller.rs` | caught by `an_erased_person_comes_back_new` 6/6 |  |
| ids are alike in every tenant | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| a user's key ignores the user | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| a person and an agent of one name share an id | `temper-kernel/caller.rs` | **passed** | A person's framing and an agent's differ in what they hold, so no two share a digest even under one word. **still passes**, 6 seeds |
| the subject sealed with no sealing | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| the positions read are lost | `temper-kernel/caller.rs` | caught by `two_principals_forge_nothing` 6/6 |  |
| each log's read keeps its first | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| the authenticator takes a forbid for a permit | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| the authorizer ignores the action | `temper-kernel/caller.rs` | caught by `policy_sees_the_kind` 6/6 |  |
| the authorizer ignores the kind | `temper-kernel/caller.rs` | caught by `policy_sees_the_kind` 6/6 |  |
| the authenticator takes a read statement for a move | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| the authenticator reads any agent for a kind | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| the authenticator lets the platform in by a group | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| the authenticator reads any caller for an import | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| a move's naming not read again | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| the authorizer holds no permit check | `temper-kernel/caller.rs` | caught by `policy_sees_the_kind` 6/6 |  |
| a gone binding reads as unavailable | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| a gone standing reads as unavailable | `temper-kernel/caller.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| an outage reads as an unknown issuer | `temper-kernel/caller.rs` | caught by `verification_answers_three_ways` 6/6 |  |
| the platform's issuer comes before a claim | `temper-kernel/platform.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| the platform's issuer reads under any issuer | `temper-kernel/platform.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| no field readable is found | `temper-kernel/read.rs` | caught by `reads_and_guards_require_authorization` 6/6 |  |
| a withheld field returned | `temper-kernel/read.rs` | caught by `reads_and_guards_require_authorization` 6/6 |  |
| an engine error on a read gives every field | `temper-kernel/read.rs` | **passed** | closed, caught by `a_request_is_weighed_before_it_is_read` 6/6 |
| an engine error on a read says refused | `temper-kernel/read.rs` | **passed** | closed, caught by `a_request_is_weighed_before_it_is_read` 6/6 |
| an engine error on a read reads as absent | `temper-kernel/outcome.rs` | **passed** | closed, caught by `a_request_is_weighed_before_it_is_read` 6/6 |
| a guard's field not checked | `temper-kernel/read.rs` | **passed** | closed, caught by `a_read_is_decided_for_who_asks` 6/6 |
| a guard's first row alone asked | `temper-kernel/read.rs` | **passed** | closed, caught by `a_read_is_decided_for_who_asks` 6/6 |
| a guard's first link alone asked | `temper-kernel/read.rs` | **passed** | closed, caught by `a_read_is_decided_for_who_asks` 6/6 |
| a guard's refused read passes | `temper-kernel/read.rs` | caught by `reads_and_guards_require_authorization` 6/6 |  |
| a guard's undecided read passes | `temper-kernel/read.rs` | **passed** | closed, caught by `a_read_is_decided_for_who_asks` 6/6 |
| a guard's undecided read says refused | `temper-kernel/commit.rs` | **passed** | closed, caught by `a_read_is_decided_for_who_asks` 6/6 |
| a guard's read not asked | `temper-kernel/commit.rs` | caught by `reads_and_guards_require_authorization` 6/6 |  |
| a guard's read asks of its own record too | `temper-kernel/commit.rs` | **passed** | closed, caught by `a_read_is_decided_for_who_asks` 6/6 |
| a guard's read leaves out its own type | `temper-kernel/commit.rs` | **passed** | closed, caught by `a_read_is_decided_for_who_asks` 6/6 |
| a guard's read asked as a request | `temper-kernel/commit.rs` | **passed** | closed, caught by `a_read_is_decided_for_who_asks` 6/6 |
| a read asked as the platform | `temper-kernel/commit.rs` | caught by `reads_and_guards_require_authorization` 6/6 |  |
| a read's cause is a fire | `temper-kernel/commit.rs` | **passed** | closed, caught by `a_read_is_decided_for_who_asks` 6/6 |
| a read's time frozen | `temper-kernel/commit.rs` | **passed** | closed, caught by `a_read_is_decided_for_who_asks` 6/6 |
| a read's caller loses its person | `temper-kernel/policy.rs` | **passed** | closed, caught by `a_read_is_decided_for_who_asks` 6/6 |
| a read's caller loses its kind | `temper-kernel/outcome.rs` | **passed** | closed, caught by `a_read_is_decided_for_who_asks` 6/6 |
| a read's agent loses its agent kind | `temper-kernel/policy.rs` | **passed** | closed, caught by `a_read_is_decided_for_who_asks` 6/6 |
| a read holds no grants | `temper-kernel/policy.rs` | caught by `reads_and_guards_require_authorization` 2/2 |  |
| a read of a record type finds any type | `temper-kernel/commit.rs` | caught by `a_read_finds_only_the_record_it_names` 2/2 |  |
| a read model row written | `temper-kernel/read_models.rs` | caught by `a_fire_is_one_append_of_the_whole_move` 6/6 |  |
| a move's own read of its first move's fields | `temper-kernel/policy.rs` | **passed** | closed, caught by `a_request_is_weighed_before_it_is_read` 6/6 |
| a first move's resource holds nothing | `temper-kernel/policy.rs` | **passed** | closed, caught by `a_condition_decides_what_it_says` 6/6 |
| a user's vault key reads as the app's | `temper-kernel/platform.rs` | caught by `platform_facts_live_in_their_logs` 6/6 |  |
| a vault read falls back to the app's | `temper-kernel/platform.rs` | caught by `platform_facts_live_in_their_logs` 6/6 |  |
| a vault read finds any sealed name | `temper-kernel/platform.rs` | caught by `platform_facts_live_in_their_logs` 6/6 |  |
| a vault key of any app | `temper-kernel/platform.rs` | caught by `platform_facts_live_in_their_logs` 6/6 |  |
| a vault of a retired app still reads | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6 |  |
| a vault handle of any text | `temper-kernel/platform.rs` | caught by `caller_text_moves_no_key` 6/6 |  |
| an agent records a vault entry | `temper-kernel/platform.rs` | caught by `every_row_of_the_table_is_held` 6/6 |  |
| a person records a vault entry | `temper-kernel/platform.rs` | caught by `every_row_of_the_table_is_held` 6/6 |  |
| a person records an identity | `temper-kernel/platform.rs` | caught by `every_row_of_the_table_is_held` 6/6 |  |
| a person reads a pair's issuer | `temper-kernel/platform.rs` | **passed** | closed, caught by `a_binding_keeps_what_it_was_bound_with` 6/6 |
| a binding may name a dead or unknown app | `temper-kernel/platform.rs` | **passed** | closed, caught by `a_binding_keeps_what_it_was_bound_with` 6/6 |
| a pair bound to one app may change apps | `temper-kernel/platform.rs` | **passed** | closed, caught by `a_binding_keeps_what_it_was_bound_with` 6/6 |
| a caller verified elsewhere stands here | `temper-kernel/platform.rs` | caught by `every_row_of_the_table_is_held` 6/6 |  |
| a pair's marks read from the principal alone | `temper-kernel/platform.rs` | caught by `every_row_of_the_table_is_held` 6/6 |  |
| the platform stands under a pair | `temper-kernel/platform.rs` | caught by `every_row_of_the_table_is_held` 6/6 |  |
| a binding's claim position not kept | `temper-kernel/platform.rs` | caught by `one_request_delivered_twice_is_one_move` 6/6 |  |
| a tenant's id reused in a claim of another | `temper-kernel/platform.rs` | caught by `platform_facts_live_in_their_logs` 6/6 |  |
| a pair claimed twice | `temper-kernel/platform.rs` | caught by `platform_facts_live_in_their_logs` 6/6 |  |
| a claim of a gone tenant still resolves | `temper-kernel/platform.rs` | caught by `two_principals_forge_nothing` 2/2 |  |
| a rotation drops the binding's list | `temper-kernel/platform.rs` | **passed** | closed, caught by `a_binding_keeps_what_it_was_bound_with` 6/6 |
| a rotation adds a mark | `temper-kernel/platform.rs` | **passed** | closed, caught by `a_binding_keeps_what_it_was_bound_with` 6/6 |
| a rotation drops a binding's app | `temper-kernel/platform.rs` | **passed** | closed, caught by `a_binding_keeps_what_it_was_bound_with` 6/6 |
| an identity read after erasure | `temper-kernel/platform.rs` | caught by `a_platform_move_takes_only_what_it_says` 6/6 |  |
| an erased identity revoked | `temper-kernel/platform.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| standing reads no revocation | `temper-kernel/platform.rs` | caught by `verification_answers_three_ways` 2/2 |  |
| standing reads no erasure | `temper-kernel/platform.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| standing reads a count of none | `temper-kernel/platform.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| a person erases anyone in a generation | `temper-kernel/platform.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| an erasure counts from none each time | `temper-kernel/platform.rs` | **passed** | closed, caught by `a_credential_is_read_one_way` 6/6 |
| a delete of an app destroys no vault | `temper-kernel/platform.rs` | caught by `a_platform_fact_is_recorded_once` 6/6 |  |
| one owner's name blocks a rename of the owner's own | `temper-kernel/platform.rs` | caught by `readable_names_are_per_owner` 6/6 |  |
| a repeat answers another caller's receipt | `temper-kernel/platform.rs` | caught by `one_request_delivered_twice_is_one_move` 6/6 |  |
| a time between runs one way only | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| union is intersection | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| intersection is union | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| difference the other way | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| subset the other way | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| contains always | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| size one more | `temper-step` values | caught by `a_rule_refuses_what_would_break_it` 6/6 |  |
| length one more | `temper-step` values | caught by `fixture_readings_match_the_key` 2/2 |  |
| head is the last | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| tail drops the last | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| append goes first | `temper-step` values | caught by `fixture_readings_match_the_key` 2/2 |  |
| concat the other way | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| at counts from one | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| at reads a negative as its size | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| has key always | `temper-step` values | caught by `a_repeat_must_ask_what_its_first_asked` 6/6 |  |
| put keeps the old | `temper-step` values | caught by `a_repeat_must_ask_what_its_first_asked` 6/6 |  |
| with changes nothing | `temper-step` values | caught by `a_repeat_must_ask_what_its_first_asked` 6/6 |  |
| for all is exists | `temper-step` values | caught by `a_repeat_must_ask_what_its_first_asked` 6/6 |  |
| exists is for all | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| filter keeps what fails | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| fold runs backwards | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| transform of a list as a set | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| a payload of any variant | `temper-step` values | **passed** | Only a match reads a payload, once it has checked the variant, so nothing here reaches another's. **still passes**, 6 seeds |
| is variant reads the payload's | `temper-step` values | caught by `a_move_is_refused_by_what_its_app_declares` 6/6 |  |
| id of keeps the old record | `temper-step` values | caught by `a_repeat_must_ask_what_its_first_asked` 6/6 |  |
| a caller's kind always holds in a guard | `temper-step` values | caught by `a_guard_reads_an_agents_kind` 2/2 |  |
| an agent's kind always holds in a guard | `temper-step` values | caught by `a_guard_reads_an_agents_kind` 2/2 |  |
| the cause always holds in a guard | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| acting for is the caller's own id | `temper-step` values | caught by `a_commit_holds_each_follow_on_as_declared` 6/6 |  |
| person of no person is the id | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| format takes too many values | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| format drops the text between | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| a digest of nothing | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| a move's work not limited | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| milliseconds go below zero | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| a number and a count compare | `temper-step` values | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| divide by zero gives zero | `temper-step` values | caught by `effect_that_cannot_apply_is_refused_by_name` 1/1 |  |
| a child's id takes no length | `temper-step` values | caught by `a_repeat_must_ask_what_its_first_asked` 6/6 |  |
| a quotient takes its dividend's sign | `temper-step` integers | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| a remainder takes its divisor's sign | `temper-step` integers | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| a product ignores signs | `temper-step` integers | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| adding two signs takes the first's | `temper-step` integers | caught by `a_rule_refuses_what_would_break_it` 6/6 |  |
| a carry lost | `temper-step` integers | caught by `a_commit_holds_each_follow_on_as_declared` 6/6 |  |
| a borrow lost | `temper-step` integers | **passed** | closed, caught by `a_guard_means_what_it_says` 6/6 |
| negate of zero is negative | `temper-step` integers | caught by `a_time_off_the_calendar_is_no_effects_fault` 6/6 |  |
| a magnitude compared by bytes alone | `temper-step` integers | caught by `a_rule_refuses_what_would_break_it` 3/6 |  |
| subtract is add | `temper-step` integers | caught by `a_rule_refuses_what_would_break_it` 6/6 |  |
| a lease read by the wall clock alone | `vendor/temperd` | caught by `seed_replays_to_an_identical_trace` 1/2 |  |
| a lease read by the steady clock alone | `vendor/temperd` | caught by `seed_replays_to_an_identical_trace` 2/2 |  |
| a draining holder handles | `vendor/temperd` | **passed** | Argued, not shown: the storage side asks too, and refuses a closing actor. **still passes**, 6 seeds |
| an unrestored holder handles | `vendor/temperd` | **passed** | Argued, not shown: the storage side asks too, and an unrestored actor is not active there. **still passes**, 6 seeds |
| another's lease passes the check | `vendor/temperd` | **passed** | Argued, not shown: the owner record is read next, and it names the holder. **still passes**, 6 seeds |
| a revoked lease passes the check | `vendor/temperd` | caught by `kit_barrier_tells_adopted_or_cannot_reply` 2/2 |  |
| a holder's recheck takes any owner | `vendor/temperd` | caught by `kit_start_hook_finds_its_holder_replaced` 2/2 |  |
| the check before a reply takes any owner | `vendor/temperd` | caught by `seed_replays_to_an_identical_trace` 2/2 |  |
| an actor closes with files unstored | `vendor/temperd` | **passed** | Open. No scenario holds what a close leaves unsent. No answered write depends on it, since a reply waits for its file. **still passes**, 6 seeds |
| an actor finishes closing with its last file unstored | `vendor/temperd` | **passed** | Open, as above. **still passes**, 6 seeds |
| a local file reused after another's epoch | `vendor/temperd` | caught by `rare_steps_are_judged` 2/2 |  |
| what is durable said one file ahead | `vendor/temperd` | caught by `seed_replays_to_an_identical_trace` 2/2 |  |
| a wake before its minute | `vendor/temperd` | **passed** | Argued, not shown: a wake only loads the actor, and the kernel fires nothing before it is due. **still passes**, 6 seeds |
| wakes back off for nothing | `vendor/temperd` | **passed** | Open. It only changes how often the scan asks, and nothing holds that. **still passes**, 6 seeds |
| a scan wakes without limit | `vendor/temperd` | **passed** | Open. It only changes how many wakes a scan sends, and nothing holds that. **still passes**, 6 seeds |
| a live scanner taken from | `vendor/temperd` | **passed** | Open. Two scanners send more wakes, and nothing holds that. **still passes**, 6 seeds |
| a renewal past its time taken | `vendor/temperd` | **passed** | Argued, not shown: it falls through to the check below, which stops the process, so it fails closed. **still passes**, 6 seeds |
| the platform may propose and deploy | `temper-kernel/control.rs` | caught by `a_deploy_on_an_old_base_is_a_conflict` 6/6 |  |
| an app may propose and deploy | `temper-kernel/control.rs` | **passed** | closed, caught by `an_admission_ends_once_by_its_verdict` 6/6 |
| a repeat of a proposal is a new one | `temper-kernel/control.rs` | **passed** | closed, caught by `a_key_on_the_control_actor_answers_only_its_move` 6/6 |
| a repeat of a deploy is a new one | `temper-kernel/control.rs` | **passed** | closed, caught by `a_key_on_the_control_actor_answers_only_its_move` 6/6 |
| an admission ends again | `temper-kernel/control.rs` | **passed** | closed, caught by `an_admission_ends_once_by_its_verdict` 6/6 |
| a verdict on another bundle admits | `temper-kernel/control.rs` | **passed** | `decide_load` refuses it too, in another sentence. The outcome is the same. **still passes**, 6 seeds |
| a verdict that refuses admits | `temper-kernel/control.rs` | caught by `a_refused_admission_moves_no_pointer` 6/6 |  |
| what is no verdict admits | `temper-kernel/control.rs` | caught by `a_refused_admission_moves_no_pointer` 6/6 |  |
| a verdict of another release admits | `temper-kernel/control.rs` | **passed** | closed, caught by `an_admission_ends_once_by_its_verdict` 6/6 |
| a proposal still running deploys | `temper-kernel/control.rs` | caught by `a_deploy_on_an_old_base_is_a_conflict` 6/6 |  |
| a proposal ended unknown deploys | `temper-kernel/control.rs` | caught by `a_start_with_no_end_ends_unknown` 6/6 |  |
| a refused proposal deploys | `temper-kernel/control.rs` | caught by `a_refused_admission_moves_no_pointer` 6/6 |  |
| what is not compiled deploys | `temper-kernel/control.rs` | caught by `a_deploy_on_an_old_base_is_a_conflict` 6/6 |  |
| a node with nothing compiled deploys anything | `temper-kernel/control.rs` | **passed** | closed, caught by `a_node_with_no_bundle_serves_only_the_control_actor` 6/6 |
| an old base deploys | `temper-kernel/control.rs` | caught by `a_deploy_on_an_old_base_is_a_conflict` 6/6 |  |
| a conflict names them the other way | `temper-kernel/control.rs` | caught by `a_deploy_on_an_old_base_is_a_conflict` 6/6 |  |
| the head is the first move | `temper-kernel/control.rs` | caught by `a_deploy_on_an_old_base_is_a_conflict` 6/6 |  |
| the head's position is lost | `temper-kernel/control.rs` | caught by `the_pointer_moves_from_its_head_under_faults` 6/6 |  |
| what no deploy moved names nothing | `temper-kernel/control.rs` | caught by `a_refused_admission_moves_no_pointer` 6/6 |  |
| a start with no end stays running | `temper-kernel/control.rs` | caught by `a_start_with_no_end_ends_unknown` 6/6 |  |
| a refused end reads admitted | `temper-kernel/control.rs` | caught by `a_refused_admission_moves_no_pointer` 6/6 |  |
| proposals are not told apart | `temper-kernel/control.rs` | caught by `a_refused_admission_moves_no_pointer` 6/6 |  |
| any position is a deploy waiting | `temper-kernel/control.rs` | caught by `a_deploy_on_an_old_base_is_a_conflict` 6/6 |  |
| a deploy is answered with no barrier | `temper-kernel/control.rs` | caught by `a_deploy_on_an_old_base_is_a_conflict` 6/6 |  |
| a move's parent stored as its bundle | `temper-kernel/control.rs` | caught by `a_refused_admission_moves_no_pointer` 6/6 |  |
| a control commit takes the holder's clock alone | `temper-kernel/control.rs` | **passed** | closed, caught by `an_admission_ends_once_by_its_verdict` 6/6 |
| a control commit runs under what the node was first told | `temper-kernel/control.rs` | **passed** | closed, caught by `an_admission_ends_once_by_its_verdict` 6/6 |
| an end's key names no proposal | `temper-kernel/control.rs` | **passed** | closed, caught by `an_admission_ends_once_by_its_verdict` 6/6 |
| an end says a request caused it | `temper-kernel/control.rs` | **passed** | closed, caught by `an_admission_ends_once_by_its_verdict` 6/6 |
| the pointer says what the node was first told | `temper-kernel/control.rs` | caught by `a_refused_admission_moves_no_pointer` 6/6 |  |
| a control log with rows reads as absent | `temper-kernel/control.rs` | **passed** | closed, caught by `a_node_with_no_bundle_serves_only_the_control_actor` 6/6 |
| a control log that does not read reads as absent | `temper-kernel/control.rs` | **passed** | Open. A rotted file fails the restore before this line, and a row that does not read needs a corrupted page under a live control actor, which I did not build. **still passes**, 6 seeds |
| an actor named like the control actor is one | `temper-kernel/control.rs` | **passed** | closed, caught by `an_admission_ends_once_by_its_verdict` 6/6 |
| every actor is a control actor | `temper-kernel/control.rs` | caught by `a_refused_admission_moves_no_pointer` 6/6 |  |
| an actor with no bundle starts | `temper-kernel/served.rs` | **passed** | Alone it changes nothing, since `read_at_start` still fails it. Both together are caught by `a_node_with_no_bundle_serves_only_the_control_actor`. **still passes**, 6 seeds |
| an actor with no bundle reads as absent at its start | `temper-kernel/served.rs` | **passed** | Alone it changes nothing, since `recovered` fails it first. Both together are caught, as above. **still passes**, 6 seeds |
| an actor with no bundle starts and reads as absent | `temper-kernel/served.rs` | **passed** | closed, caught by `a_node_with_no_bundle_serves_only_the_control_actor` 6/6 |
| an actor with no bundle is run as a control actor | `temper-kernel/served.rs` | **passed** | Needs an actor with no bundle to have started, and `recovered` stops that, so it can't be reached alone. **still passes**, 6 seeds |
| a control actor needs a bundle on its node | `temper-kernel/served.rs` | **passed** | closed, caught by `a_node_with_no_bundle_serves_only_the_control_actor` 6/6 |
| a control actor on a node with nothing refuses | `temper-kernel/served.rs` | **passed** | closed, caught by `a_node_with_no_bundle_serves_only_the_control_actor` 6/6 |
| a control actor on a node with nothing names a first bundle | `temper-kernel/served.rs` | **passed** | closed, caught by `a_node_with_no_bundle_serves_only_the_control_actor` 6/6 |
| what a node serves is not compiled | `temper-kernel/served.rs` | **passed** | closed, caught by `an_admission_ends_once_by_its_verdict` 6/6 |
| what else is compiled is not read | `temper-kernel/served.rs` | caught by `a_refused_admission_moves_no_pointer` 6/6 |  |
| a timer on an actor with no bundle passes | `temper-kernel/served.rs` | **passed** | Needs an actor with no bundle to have started. It can't be reached alone. **still passes**, 6 seeds |
| a give up on an actor with no bundle passes | `temper-kernel/served.rs` | **passed** | Needs an actor with no bundle to have started. It can't be reached alone. **still passes**, 6 seeds |
| a control actor's start reads as its machine's | `temper-kernel/served.rs` | **passed** | closed, caught by `a_node_with_no_bundle_serves_only_the_control_actor` 6/6 |
| a control actor reads what it holds as its machine's | `temper-kernel/served.rs` | **passed** | closed, caught by `a_node_with_no_bundle_serves_only_the_control_actor` 6/6 |
| start fails an actor with no bundle | `temper-kernel/served.rs` | **passed** | closed, caught by `a_node_with_no_bundle_serves_only_the_control_actor` 6/6 |
| the bundle goes to the wrong serving | `temper-kernel/served.rs` | caught by `a_refused_admission_moves_no_pointer` 6/6 |  |
| a Quint move's guard is dropped | `temper-quint` | caught by `a_quint_guard_finds_a_child_by_its_id` 6/6 |  |
| a Quint guard keeps its first require | `temper-quint` | caught by `a_quint_guard_finds_a_child_by_its_id` 6/6 |  |
| a Quint move keeps its first status | `temper-quint` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| an opening Quint move is no opening | `temper-quint` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| a Quint move's effects are dropped | `temper-quint` | caught by `a_quint_move_is_what_the_step_says` 6/6 |  |
| a Quint move's last effect is dropped | `temper-quint` | caught by `a_quint_move_is_what_the_step_says` 6/6 |  |
| a Quint move's follow-ons are dropped | `temper-quint` | caught by `a_quint_timer_fires_on_its_own` 6/6 |  |
| a key from the server is taken from a caller | `temper-quint` | caught by `a_quint_shop_runs_under_faults` 6/6 |  |
| a timer waits a tenth as long | `temper-quint` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| a Quint app's rules are dropped | `temper-quint` | caught by `a_quint_move_is_what_the_step_says` 6/6 |  |
| a Quint field's initial is dropped | `temper-quint` | caught by `a_quint_shop_runs_under_faults` 6/6 |  |
| a Quint permit reads as a forbid | `temper-quint` | caught by `a_quint_shop_runs_under_faults` 6/6 |  |
| a Quint forbid reads as a permit | `temper-quint` | caught by `a_kind_on_the_list_is_read_and_no_other` 1/1 |  |
| a Quint statement's condition is dropped | `temper-quint` | caught by `a_kind_on_the_list_is_read_and_no_other` 1/1 |  |
| a statement for a person reads as for an agent | `temper-quint` | caught by `a_kind_on_the_list_is_read_and_no_other` 1/1 |  |
| a statement for an agent reads as for a person | `temper-quint` | caught by `a_kind_on_the_list_is_read_and_no_other` 1/1 |  |
| a Quint and reads as or | `temper-quint` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| a Quint or reads as and | `temper-quint` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| a Quint plus reads as minus | `temper-quint` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| a Quint minus reads as plus | `temper-quint` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| a Quint times reads as plus | `temper-quint` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| a Quint equal reads as not equal | `temper-quint` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| a fire's payload is lost at the host | `temper-host` | caught by `a_quint_timer_fires_on_its_own` 6/6 |  |
| a give up is never forgotten | `temper-host` | caught by `a_give_up_is_one_commit_of_its_arming` 1/1 |  |
| a give up is forgotten unjournaled | `temper-host` | caught by `timer_give_up_is_recorded` 1/1 |  |
| a start's read is said as nothing | `temper-host` | caught by `ready_means_recovered` 2/2 |  |
| a failed start serves anyway | `temper-host` | caught by `boot_with_a_corrupt_record_and_a_malformed_bundle` 2/2 |  |
| a machine's start error is ignored | `temper-host` | **passed** | Can't fail as the code stands: neither machine a node serves has a `start` of its own, so each is the default that answers `Ok`, and there is no error to ignore. **still passes**, 6 seeds |
| every actor is told no bundle | `temper-host` | caught by `a_quint_move_is_what_the_step_says` 6/6 |  |
| a Quint less reads as at most | `temper-quint` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| a Quint at most reads as less | `temper-quint` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| a Quint more reads as at least | `temper-quint` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| a Quint at least reads as more | `temper-quint` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| the one loader takes what its checks refuse | `temper-check/loader.rs` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| a Quint < reads as <= | `temper-quint` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| a Quint <= reads as < | `temper-quint` | caught by `fixture_readings_match_the_key` 1/1 |  |
| a Quint > reads as >= | `temper-quint` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| a Quint >= reads as > | `temper-quint` | caught by `a_quint_repeat_gets_its_first_receipt` 6/6 |  |
| a Quint + reads as - | `temper-quint` | caught by `a_quint_timer_fires_on_its_own` 6/6 |  |
| a Quint - reads as + | `temper-quint` | caught by `fixture_readings_match_the_key` 1/1 |  |
| a Quint * reads as + | `temper-quint` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| a Quint == reads as != | `temper-quint` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| a Quint != reads as == | `temper-quint` | caught by `a_quint_apps_rules_hold_on_every_commit` 6/6 |  |
| a Quint infix and reads as or | `temper-quint` | **passed** | closed, caught by `a_quint_app_does_what_its_text_says` 6/6 |
| a Quint infix or reads as and | `temper-quint` | caught by `a_quint_move_is_what_the_step_says` 6/6 |  |
| a key answers any kind of move | `temper-kernel/control.rs` | not run, this round wrote this code | What a commit wrote already differs by kind, so the fields check refuses it. **still passes**, 6 seeds |
| a key answers any caller | `temper-kernel/control.rs` | not run, this round wrote this code | caught by `a_key_on_the_control_actor_answers_only_its_move` 6/6 |
| a key answers whatever it asks | `temper-kernel/control.rs` | not run, this round wrote this code | caught by `a_key_on_the_control_actor_answers_only_its_move` 6/6 |

### What came of it

Three bugs in the code, each fixed and in Part 1 of `docs/DST-FINDINGS.md`:

- 28: a statement read an actual person as no person, so a forbid naming them stopped no one. An audit of the policy engine found this one too.
- 33: a time between two times read below zero in a condition, so a forbid on how long ago something was never fired. The audit found this one too.
- 35: a deploy under another move's key on the control actor was told it committed, though no pointer moved.

Found, and more than a small change to fix here:

- Finding 46: an outside caller's path can make a second record of one id. `POST /apps/<id>/tdata/Elsewhere('n1')/App.write`, with `Note('n1')` already made, answers `recorded` at `...-Elsewhere-n1`. S-COMMIT-04 says a record commits in the actor its id names. The route doesn't read its set against the action's record, and the machine doesn't read a move's record against its actor. Both halves were fixed after this round, as finding 46 says, and `a_path_names_the_record_it_moves` and `a_move_names_a_record_of_its_actor` now hold them.
- `ServedMachine` runs its moves under no authorizer. `work/authorization` wires one, and these wrong changes owe it a run when it lands.

The new scenarios: `acting_for_is_the_person_behind_the_move`, `a_condition_decides_what_it_says`, `a_grant_gives_only_what_it_names`, `a_request_is_weighed_before_it_is_read`, `a_fire_is_decided_under_every_fault_but_a_bad_disk`, `a_read_is_decided_for_who_asks`, `a_guard_means_what_it_says`, `a_credential_is_read_one_way`, `a_binding_keeps_what_it_was_bound_with`, `a_node_with_no_bundle_serves_only_the_control_actor`, `a_key_on_the_control_actor_answers_only_its_move`, `an_admission_ends_once_by_its_verdict` and `a_quint_app_does_what_its_text_says`. `checks/policy-typed` also asks each form of a condition on the side it must not hold.

Plants owed, since the same hand wrote these checks: S-AUTH-05 (a statement reads a person as no person), S-POLICY-02 (a time between reads as a subtraction), S-EVOLVE-03 (a key answers any move), S-READ-01 (an engine error on a read gives every field), S-AUTH-02 (any algorithm a header names).

Plants that wait on a check going green, and read as errors or stay off main until it does. On `47-determinism`: `plants/C-02/core-crate-named-as-a-kernel-crate` is on main, and `a-scenario-dials-the-real-network` (what S-DOOR-08's egress owes, under C-02 since the ledger takes it under no other), `serve-reaches-past-its-row`, `kernel-reaches-past-the-signature-crates` and `module-host-reaches-past-its-row` are on the local branch `plant-waiting-47` and land once it passes and they have run. On `81-lines-and-packages`: `plants/B-13/one-crate-past-its-line-budget`, on main.

### What passes on the two paths nobody independent had read

**What a node serves, and a non-control actor with no bundle.** Of the 15 wrong changes to `served.rs`, 13 passed before. `a_node_with_no_bundle_serves_only_the_control_actor` and `an_admission_ends_once_by_its_verdict` now catch eight of them: the two halves of the no-bundle check taken out together, what a control actor needs and does on a node with nothing, what isn't compiled, and `start` failing such an actor. Five still pass. `an actor with no bundle starts` and `an actor with no bundle reads as absent at its start` are each one of the two layers the check now has, since it moved to `recovered`, and the other layer stops it. Three more need such an actor to have started, which `recovered` stops, so they can't be reached alone: running it as a control actor, a timer on it and a give up on it.

**A Quint app reaching the step.** 19 passed all 11 scenarios of `scenarios/kernel/quint-apps/`, and every other scenario too: a move that keeps its first status, an opening that is no opening, a timer that waits a tenth as long, the one loader taking what its checks refuse, and the operators `and`, `or`, `iadd`, `isub`, `imul`, `eq`, `ilt`, `ilte`, `igt`, `igte`, `<`, `>`, `*`, `==` and infix `and` each reading as another. `a_quint_app_does_what_its_text_says` now catches all 19, from answers worked out by hand from a Quint text of its own. Ten more passed all 11 and failed elsewhere, each named in its row. One still passes and can't fail as the code stands: a machine's start error being ignored.

**A move carrying a record id that isn't its actor's.** It wasn't refused, and an outside caller could reach it. Now it is refused, as finding 46 says.

### What this round did not cover

- What others were on: unique keys, messages, outside effects, the start path and the first path. A row can still have failed there.
- The rows marked argued or open above, which are mostly the pinned runtime's own checks of a holder and its scanner's pacing.
- `PartRequest` and `part_readable`, which nothing calls yet, and the key table's shell, which doesn't exist yet. A control log's unreadable row needs a corrupted page under a live control actor, which wasn't built.
- A sealed subject is read only from outside: the same nonce under two persons' keys shares no key stream.
- A served machine with an authorizer. `work/authorization` hadn't landed by the end of this round, so no wrong change here ran against it.

## The authorizer round

The lead, 9 November: attack the authorizer that just landed, by someone who didn't write it. It landed at 16987a98. The form is the rounds' above: each row is one wrong change in a scratch copy, and one that passes is a gap in the scenarios and not a bug.

Wrong changes tried: 68, the table's first 68 rows. Its last three rows are main's own code, findings 117, 118 and 119, so the table has 71. Passed every scenario before: 20. Still passing now: 2, each with its reason in its row. Three bugs came of it, in Part 1 of `docs/DST-FINDINGS.md`: findings 117, 118 and 119. Policy first (finding 56) found 117 and 118 on the same code while this ran, and its fix is the one on main; 119 is fixed here. The round ran again on policy first, in "Again, on policy first" below.

- **Before** is the scenarios on main as they stood when the row ran, with none of this round's. Rows from `a first move asks no authorizer` to `a machine with no authorizer lets its moves through` ran at ed6e6ea9, and the rest at 29f88c24 with finding 117's fix and 3fc7cf7e's in, each main with the authorizer. A wrong change ran on two or three seeds of the eight scenarios nearest the authorizer (`no_statement_permits_no_move`, the three beside it, `a_read_is_decided_for_who_asks`, `reads_and_guards_require_authorization`, `a_request_is_weighed_before_it_is_read`, `a_fire_is_decided_under_every_fault`), then two seeds of every other, stopping at the second scenario that failed. So a row caught names the first two and not all of them, and **passed** is two seeds, on 664 to 674 runs.
- **Now** is this round's scenarios on six seeds. A row caught before was not run again.
- Every wrong change sits behind a number read at run time, in a throwaway copy. With every number off, every scenario passed on one seed at ed6e6ea9, but the one below, and this round's twelve passed on six at 53ef4702.
- `a_route_says_what_a_refusal_says` failed on the clean copy at 16987a98 and ed6e6ea9, on every seed, which 3fc7cf7e fixed while this ran. The sweeps left it out.

- This round's twelve passed 200 seeds once and 20 seeds twice at 0adde3e39, with main merged in. Main then brought drawn faults to an actor listing (R-7), so the two that call a node's request handler ask again, up to 16 times, when told there was no connection. At d92a5ecc4, with main merged in, all twelve passed three seeds twice and 20 seeds twice. Of the three that changed or whose shared file moved, `a_guard_at_ingress_says_nothing_to_a_stranger` and `a_start_checks_read_authorization` passed 200 seeds. `ingress_uses_the_nodes_policy_statements` failed 5 of 200: on four, no listing ended in 16 asks, and on one a send was told its budget was used. So it is held off main on the branch `work/request handler-ask-at`, and eleven landed.

This table is kept by hand from the runs. No check reads it.

| Wrong change | Code | Before | Now |
|---|---|---|---|
| a first move asks no authorizer | `temper-kernel/commit.rs` | caught by `a_fire_no_statement_permits_changes_nothing` 3/3, `an_app_with_no_statements_moves_nothing` 3/3 |  |
| a timer's fire asks no authorizer | `temper-kernel/commit.rs` | caught by `a_fire_is_decided_under_every_fault` 3/3, `a_fire_no_statement_permits_changes_nothing` 3/3 |  |
| an intent asks no authorizer | `temper-kernel/commit.rs` | **passed**, 2 seeds | closed, caught by `a_commit_writes_only_authorized_records` 6/6 |
| a message asks no authorizer | `temper-kernel/commit.rs` | **passed**, 2 seeds | closed, caught by `a_commit_writes_only_authorized_records` 6/6 |
| an effect's answer asks no authorizer | `temper-kernel/commit.rs` | **passed**, 2 seeds | closed, caught by `an_answer_no_statement_permits_writes_nothing` 6/6 |
| a later move asks no authorizer | `temper-kernel/commit.rs` | caught by `a_fire_is_decided_under_every_fault` 3/3, `a_fire_no_statement_permits_changes_nothing` 3/3 |  |
| a move holding grants asks no authorizer | `temper-kernel/commit.rs` | **passed**, 2 seeds | closed, caught by `a_commit_writes_only_authorized_records` 6/6 |
| a move under If-Match asks no authorizer | `temper-kernel/commit.rs` | **passed**, 2 seeds | closed, caught by `a_commit_writes_only_authorized_records` 6/6 |
| the platform's move asks no authorizer | `temper-kernel/commit.rs` | caught by `a_fire_no_statement_permits_changes_nothing` 3/3, `an_app_with_no_statements_moves_nothing` 3/3 |  |
| an anonymous caller's move asks no authorizer | `temper-kernel/commit.rs` | caught by `an_app_with_no_statements_moves_nothing` 3/3, `another_apps_statements_decide_nothing` 3/3 |  |
| an app's move asks no authorizer | `temper-kernel/commit.rs` | caught by `a_fire_no_statement_permits_changes_nothing` 3/3, `an_app_with_no_statements_moves_nothing` 3/3 |  |
| an agent's move asks no authorizer | `temper-kernel/commit.rs` | caught by `a_fire_no_statement_permits_changes_nothing` 3/3, `an_app_with_no_statements_moves_nothing` 3/3 |  |
| an engine error is a permit | `temper-kernel/commit.rs` | caught by `a_fire_is_decided_under_every_fault` 3/3, `a_request_is_weighed_before_it_is_read` 3/3 |  |
| what was permitted once stays permitted on its holder | `temper-kernel/commit.rs` | caught by `a_request_is_weighed_before_it_is_read` 3/3, `no_statement_permits_no_move` 3/3 |  |
| a machine with no authorizer lets its moves through | `temper-kernel/commit.rs` | **passed**, 2 seeds | closed, caught by `a_machine_without_an_authorizer_reads_nothing` 6/6 |
| an ask says allowed of what the authorizer refused | `temper-kernel/commit.rs` | **passed**, 2 seeds | closed, caught by `a_caller_no_statement_permits_reaches_nothing` 6/6, `an_ask_hears_what_its_move_would` 6/6 |
| a refused kernel move's row says nothing of it | `temper-kernel/commit.rs` | caught by `a_fire_is_decided_under_every_fault` 2/2, `a_fire_no_statement_permits_changes_nothing` 2/2 |  |
| a read asks no authorizer | `temper-kernel/commit.rs` | caught by `a_read_is_decided_for_who_asks` 2/2, `a_request_is_weighed_before_it_is_read` 2/2 |  |
| a page of history asks no authorizer | `temper-kernel/commit.rs` | caught by `a_page_at_the_windows_edge_says_so` 2/2, `a_page_stops_where_its_decision_was_made` 1/2 |  |
| a guard's read asks no authorizer | `temper-kernel/commit.rs` | caught by `a_read_is_decided_for_who_asks` 2/2, `reads_and_guards_require_authorization` 2/2 |  |
| a start's read asks no authorizer | `temper-kernel/commit.rs` | **passed**, 2 seeds | closed, caught by `ready_means_recovered` 6/6 now that a machine with no authorizer reads nothing: an app that lets the platform read is told it can't. `a_start_checks_read_authorization` 6/6 was what failed before that fix |
| a read no field is let through for is found | `temper-kernel/read.rs` | caught by `a_read_is_decided_for_who_asks` 2/2, `reads_and_guards_require_authorization` 2/2 |  |
| a read gives every field | `temper-kernel/read.rs` | caught by `a_read_is_decided_for_who_asks` 2/2, `reads_and_guards_require_authorization` 2/2 |  |
| the platform reads every field | `temper-kernel/read.rs` | caught by `a_read_is_decided_for_who_asks` 2/2 |  |
| a page of history gives every field | `temper-kernel/read.rs` | caught by `a_page_at_the_windows_edge_says_so` 2/2, `a_page_stops_where_its_decision_was_made` 1/2 |  |
| one field let through gives every field | `temper-policy` | caught by `a_read_is_decided_for_who_asks` 2/2, `reads_and_guards_require_authorization` 2/2 |  |
| told what it serves after its authorizer, which loses the authorizer | `temper-host` | caught by `another_apps_statements_decide_nothing` 2/2, `a_key_on_the_control_actor_answers_only_its_move` 1/2 |  |
| a node hands its machine no authorizer | `temper-host` | caught by `a_fire_no_statement_permits_changes_nothing` 2/2, `an_app_with_no_statements_moves_nothing` 2/2 |  |
| a process has one authorizer, over the first app it saw | `temper-policy` | caught by `another_apps_statements_decide_nothing` 2/2, `missing_value_reads_one_way_under_a_newer_bundle` 1/2 |  |
| every authorizer holds every app's statements | `temper-policy` | caught by `another_apps_statements_decide_nothing` 2/2 |  |
| the request handler is over what the machine was made knowing | `temper-kernel/commit.rs` | **passed**, 2 seeds | closed, caught by `ingress_uses_the_bundle_its_actor_loads` 6/6 |
| a statement is named in no scope | `temper-policy` | **passed**, 2 seeds | closed, caught by `the_same_words_in_two_apps_are_two_statements` 6/6 |
| a statement's name leaves out its condition | `temper-policy/statements.rs` | caught by `a_forbid_names_its_statement` 2/2, `erroring_statement_is_never_skipped` 1/2 |  |
| a statement is named by its place | `temper-policy` | caught by `a_forbid_names_its_statement` 2/2 |  |
| a repeated statement weighs nothing | `temper-policy` | caught by `a_request_is_weighed_before_it_is_read` 2/2 |  |
| repeats count once among the statements weighed | `temper-policy` | **passed**, 2 seeds | closed, caught by `a_repeated_statement_still_weighs` 6/6 |
| a repeated statement's condition weighs nothing | `temper-policy` | caught by `a_request_is_weighed_before_it_is_read` 2/2 |  |
| Cedar skips what errors | `temper-policy` | caught by `a_fire_is_decided_under_every_fault` 2/2, `a_read_is_decided_for_who_asks` 2/2 |  |
| anyone may change the app | `temper-kernel/control.rs` | caught by `a_deploy_on_an_old_base_is_a_conflict` 2/2, `an_admission_ends_once_by_its_verdict` 1/2 |  |
| anyone may ask a decision | `temper-kernel/refusal.rs` | caught by `no_statement_says_who_would_pass` 2/2, `an_ask_files_one_decision` 1/2 |  |
| a first move at a node's request handler answers an engine error | `temper-kernel/commit.rs` | caught by `a_read_of_nothing_claims_nothing` 2/2, `ingress_answers_under_the_apps_own_bundle` 1/2 |  |
| the `if` in `commit_journaling` out | `temper-kernel/commit.rs` | **passed**, 2 seeds | Every caller passes `log.next_position`, so this `if` can't fire and taking it out alone changes nothing a run can see. What it guards is row 63's, which is now caught. **still passes**, 6 seeds |
| the `if` in `authorize` out | `temper-step/authorized.rs` | **passed**, 2 seeds | closed, caught by `authorization_for_another_write_moves_nothing` 6/6 |
| the authorizer's value is for the next position | `temper-policy` | caught by `a_fire_is_decided_under_every_fault` 2/2, `a_fire_no_statement_permits_changes_nothing` 2/2 |  |
| asked of the next position, with the `if` in `commit_journaling` out | `temper-kernel/commit.rs` | **passed**, 2 seeds | closed, caught by `a_commit_writes_only_authorized_records` 6/6 |
| the authorizer's value is for the next position, with the `if` in `authorize` out | `temper-policy` | **passed**, 2 seeds | closed, caught by `authorization_for_another_write_moves_nothing` 6/6 |
| the authorizer's value is for another id, with the `if` in `authorize` out | `temper-policy` | caught by `a_fire_is_decided_under_every_fault` 2/2, `a_fire_no_statement_permits_changes_nothing` 2/2 |  |
| only the first record a move writes asks the authorizer | `temper-step/authorized.rs` | **passed**, 2 seeds | closed, caught by `a_commit_writes_only_authorized_records` 6/6 |
| a statement reads what the move leaves | `temper-step/authorized.rs` | caught by `a_request_is_weighed_before_it_is_read` 2/2, `a_condition_decides_what_it_says` 1/2 |  |
| a first move's resource is blank | `temper-step/authorized.rs` | caught by `a_condition_decides_what_it_says` 2/2 |  |
| a refused kernel move carries the last write, by a clone | `temper-kernel/commit.rs` | caught by `a_fire_is_decided_under_every_fault` 2/2, `a_fire_no_statement_permits_changes_nothing` 2/2 |  |
| one permit carried to a second record, by a clone | `temper-kernel/commit.rs` | caught by `every_move_is_checked_at_the_position_it_fills` 2/2, `a_fire_is_checked_at_the_position_it_fills` 1/2 |  |
| a permit carried to another record instead, by a clone | `temper-kernel/commit.rs` | caught by `a_fire_is_decided_under_every_fault` 2/2, `a_fire_no_statement_permits_changes_nothing` 2/2 |  |
| the last move's write stands in for this one's, by a clone | `temper-kernel/commit.rs` | caught by `a_read_is_decided_for_who_asks` 2/2, `a_request_is_weighed_before_it_is_read` 2/2 |  |
| a statement reads every cause as a request | `temper-kernel/policy.rs` | caught by `a_fire_is_decided_under_every_fault` 2/2, `cause_is_in_every_request` 1/2 |  |
| everyone is one of the app's owners | `temper-kernel/policy.rs` | caught by `a_grant_gives_only_what_it_names` 2/2 |  |
| a read asks as a person whoever asks | `temper-api` | **passed**, 2 seeds | closed, caught by `a_caller_no_statement_permits_reaches_nothing` 6/6 |
| a move asks as a person whoever asks | `temper-api` | caught by `a_binding_lists_its_agents_kinds` 2/2, `a_kind_comes_from_its_credential_alone` 1/2 |  |
| an ask about a move asks as a person whoever asks | `temper-api` | **passed**, 2 seeds | closed, caught by `a_caller_no_statement_permits_reaches_nothing` 6/6 |
| a Quint statement's condition reads as always | `temper-quint` | caught by `a_forged_claim_changes_nothing` 2/2, `the_cap_and_the_forbid_with_cedar` 1/2 |  |
| a message's move runs as the platform | `temper-kernel/delivery.rs` | caught by `a_fire_is_checked_at_the_position_it_fills` 2/2 |  |
| an intent runs as the platform | `temper-kernel/delivery.rs` | caught by `a_fire_is_checked_at_the_position_it_fills` 2/2 |  |
| an effect's answer runs as the platform | `temper-kernel/commit.rs` | caught by `a_query_that_does_not_settle_lets_the_resend_go` 2/2, `each_answer_takes_its_own_path` 1/2 |  |
| a message's end path runs as the platform | `temper-kernel/delivery.rs` | **passed**, 2 seeds | closed, caught by `a_commit_writes_only_authorized_records` 6/6 |
| a fire runs as a person of its armer's id | `temper-kernel/commit.rs` | caught by `armed_work_takes_what_its_commit_stored` 2/2, `wake_arrives_twice` 1/2 |  |
| an app a node holds no bundle of is served another's | `temper-kernel/served.rs` | caught by `a_node_with_no_bundle_serves_only_the_control_actor` 2/2 |  |
| a repeat is another caller's receipt too | `temper-kernel/dedup.rs` | caught by `same_key_another_write_is_a_typed_conflict` 2/2, `keys_stay_out_of_record_state` 1/2 |  |
| a second hold of an app's bundle changes nothing | `temper-kernel/served.rs` | **passed**, 2 seeds | A node's program holds one bundle per app and no path holds two, so this changes nothing a run reaches. **still passes**, 6 seeds |
| a machine with no authorizer reads every field | `temper-kernel/read.rs` | main's code, finding 119. Every scenario passed with it turned round, so no scenario read through it | closed, caught by `a_machine_without_an_authorizer_reads_nothing` 6/6 |
| a node's request handler has no authorizer | `temper-host/intercept.rs` | main's code, finding 118. Every scenario passes with the authorizer handed over too, on two seeds, 698 runs | closed, caught by `ingress_uses_the_nodes_policy_statements` 6/6 (held off main, below), `a_guard_at_ingress_says_nothing_to_a_stranger` 6/6 |
| an ask says what stopped the step | `temper-kernel/commit.rs` | main's code, finding 117 | closed, caught by `an_ask_hears_what_its_move_would` 6/6, `a_caller_no_statement_permits_reaches_nothing` 6/6 |

### Again, on policy first

Policy first (fb8c055f1, finding 56) landed while this ran, so the round ran again on main with it in, at 504f4292e. It asks the authorizer twice: `policy_first` decides the move before the step, and `ask_policy` mints a value for each record it wrote. A wrong change that skips one authorizer now skips both asks, or it changes nothing, so those rows were made again that way, and two new ones skip one ask everywhere. Rows tried: 24. Passed the near set: 17. Still passing now: 2, each with its reason.

- **Before** is what on main at 504f4292e could newly catch a row: the authorizer's eight scenarios named above, policy first's seven and `ready_means_recovered`, on two seeds. Every other scenario of main's had run against these rows before policy first, in the table above, and a full sweep of them on workspaces at a load of 95 to 170 would have taken hours: a first one timed out `crash_between_every_pair_of_writes` and `plant_faults_off_before_restart_is_caught` and read the timeouts as catches, so it was stopped. 504f4292e holds this round's `read.rs`, finding 119's fix, which is why a start's read asking no authorizer now fails `ready_means_recovered`.
- **Now** is this round's twelve on six seeds at the same commit.
- Rows caught in the table above were not run again.

| Wrong change | Code | Before | Now |
|---|---|---|---|
| the first ask asks nothing, so the step comes first | `temper-kernel/commit.rs` | caught by `a_stranger_hears_one_answer_to_a_move` 2/2, `a_stranger_hears_one_answer_to_a_read` 2/2 |  |
| the last ask asks nothing, so a move's records ask no authorizer | `temper-kernel/commit.rs` | caught by `a_forbid_of_nothing_lets_nothing_through` 2/2 |  |
| an intent asks no authorizer, at either ask | `temper-kernel/commit.rs` | **passed**, the near set on 2 seeds | closed, caught by `a_commit_writes_only_authorized_records` 6/6 |
| a message asks no authorizer, at either ask | `temper-kernel/commit.rs` | **passed**, the near set on 2 seeds | closed, caught by `a_commit_writes_only_authorized_records` 6/6 |
| an effect's answer asks no authorizer, at either ask | `temper-kernel/commit.rs` | **passed**, the near set on 2 seeds | closed, caught by `an_answer_no_statement_permits_writes_nothing` 6/6 |
| a move holding grants asks no authorizer, at either ask | `temper-kernel/commit.rs` | **passed**, the near set on 2 seeds | closed, caught by `a_commit_writes_only_authorized_records` 6/6 |
| a move under If-Match asks no authorizer, at either ask | `temper-kernel/commit.rs` | caught by `a_permit_hears_every_refusal` 2/2, `a_stranger_hears_one_answer_to_a_move` 2/2 |  |
| a machine with no authorizer lets its moves through | `temper-kernel/commit.rs` | **passed**, the near set on 2 seeds | closed, caught by `a_machine_without_an_authorizer_reads_nothing` 6/6 |
| an ask says allowed of what the authorizer refused | `temper-kernel/commit.rs` | caught by `a_stranger_hears_one_answer_to_a_move` 2/2 |  |
| a start's read asks no authorizer | `temper-kernel/commit.rs` | caught by `ready_means_recovered` 2/2 |  |
| a machine with no authorizer reads every field (finding 119, main's code) | `temper-kernel/read.rs` | **passed**, the near set on 2 seeds | closed, caught by `a_machine_without_an_authorizer_reads_nothing` 6/6 |
| the request handler is over what the machine was made knowing | `temper-kernel/commit.rs` | **passed**, the near set on 2 seeds | closed, caught by `ingress_uses_the_bundle_its_actor_loads` 6/6 |
| a statement is named in no scope | `temper-policy` | **passed**, the near set on 2 seeds | closed, caught by `the_same_words_in_two_apps_are_two_statements` 6/6 |
| repeats count once among the statements weighed | `temper-policy` | caught by `a_request_is_weighed_before_it_is_read` 2/2 |  |
| the `if` in `commit_journaling` out | `temper-kernel/commit.rs` | **passed**, the near set on 2 seeds | Every caller passes `log.next_position`, so this `if` can't fire. **still passes**, 6 seeds |
| the `if` in `authorize` out | `temper-step/authorized.rs` | **passed**, the near set on 2 seeds | closed, caught by `authorization_for_another_write_moves_nothing` 6/6 |
| asked of the next position, with the `if` in `commit_journaling` out | `temper-kernel/commit.rs` | **passed**, the near set on 2 seeds | closed, caught by `a_commit_writes_only_authorized_records` 6/6 |
| the authorizer's value is for the next position, with the `if` in `authorize` out | `temper-policy` | **passed**, the near set on 2 seeds | closed, caught by `authorization_for_another_write_moves_nothing` 6/6 |
| only the first record a move writes asks the authorizer | `temper-step/authorized.rs` | **passed**, the near set on 2 seeds | closed, caught by `a_commit_writes_only_authorized_records` 6/6 |
| a read asks as a person whoever asks | `temper-api` | **passed**, the near set on 2 seeds | closed, caught by `a_caller_no_statement_permits_reaches_nothing` 6/6 |
| an ask about a move asks as a person whoever asks | `temper-api` | **passed**, the near set on 2 seeds | closed, caught by `a_caller_no_statement_permits_reaches_nothing` 6/6 |
| a message's end path runs as the platform | `temper-kernel/delivery.rs` | **passed**, the near set on 2 seeds | closed, caught by `a_commit_writes_only_authorized_records` 6/6 |
| a second hold of an app's bundle changes nothing | `temper-kernel/served.rs` | **passed**, the near set on 2 seeds | A node's program holds one bundle per app and no path holds two. **still passes**, argued, not run |
| a node's request handler hands its machine no authorizer (finding 118, main's code before policy first) | `temper-host/intercept.rs` | caught by `ingress_checks_policy_first` 2/2 |  |

Policy first's code is what fixed findings 117 and 118 on main, so this round's own code for them came out at the merge, and the twelve were made red again on that code, with policy first's ask taken out as its own red took it out. `authorization_for_another_write_moves_nothing` and `a_commit_writes_only_authorized_records` wrap the production engine, so each now hands on policy first's `of_nothing`.

### What came of it

**1. Where no statement decides.** A first move, a later move, a fire, every kind of caller, a read, a guard's read and a page of history were each caught already. Nothing caught an authorizer skipped for an intent, a message, an effect's answer, a move holding grants, a move under If-Match, or a start's read, or a machine with no authorizer letting anything through. Each now fails, on `a_commit_writes_only_authorized_records`, `an_answer_no_statement_permits_writes_nothing`, `ready_means_recovered` or `a_machine_without_an_authorizer_reads_nothing`.

What has no authorizer, and why each is deliberate:

| What | What decides | Written down |
|---|---|---|
| An app's record or group actor | the authorizer | S-AUTH-04 |
| An app's control actor | `may_change_the_app`, `may_ask`, and the route's owner check. It commits no record of the app | `checks/49-one-authorizer`'s list, `docs/NOT-WIRED.md`'s row on who may propose, `kernel_routes.rs`'s principals |
| A platform log | the closed table in `platform.rs`, under no bundle | S-LOG-11, `who_may_do_what_is_one_closed_table`, `checks/49-one-authorizer`'s list |
| A registry actor | a claim's own rules. No move of an app reaches one (`names_a_registry`) | S-COMMIT-04, `claims.rs` |
| A bookkeeping commit in any actor: a kernel move, a claim's fact, an effect's journal, a give-up, a message's end with no path | writes no record of the app, so needs none | S-AUTH-04, S-AUTH-07 |
| What a node's request handler asks | was none, and that was finding 118. It now asks the request handler that actor would be handed | this round |
| `journal_outside` | nothing: no caller on a production path | `promises/held.txt`, S-LOG-04 |

An index actor doesn't exist yet. `Route::ProposalOf` and the app's description are reached by any caller of the tenant with no statement asked, which `kernel_routes.rs` says by route and `docs/NOT-WIRED.md` says of the description. Neither holds a record.

**2. The `if` the authorizer's builder asked about.** Taking the `if` out of `commit_journaling` passes everything, and it would on any scenario: every caller passes `log.next_position` as `position`, so it can't fire. What it guards can. Asking the authorizer about the next position, with that `if` out, passed everything too, and now fails `a_commit_writes_only_authorized_records`, which holds every commit on every view to a value the production engine gave for that record at that position. Taking the `if` out of `authorize` passed every scenario, and `checks/49-one-authorizer`'s fixture is what read it. It now fails `authorization_for_another_write_moves_nothing`, where the production engine answers for another position or another id.

A clone can carry an authorization to another record, and the check doesn't see it. `WrittenRecord`'s fields are public, so `let mut copy = first.clone(); copy.id = other;` beside a commit's records builds no such value by name. With that in and the `if` in `commit_journaling` out, `checks/49-one-authorizer` said `one-authorizer: ok`. The scenarios catch it now: `every_move_is_checked_at_the_position_it_fills` and `a_fire_is_checked_at_the_position_it_fills` did already, `a_commit_writes_only_authorized_records` does too. Any `clone` in `commit` may also build a `WrittenRecord` by hand, which no code does today. Private fields would close both, which is the check's owner's to say.

**3. S-POLICY-01.** A repeat that weighs nothing was caught, and a repeat counted once among the statements weighed was not: it now fails `a_repeated_statement_still_weighs`. Another app's statements were caught by `another_apps_statements_decide_nothing`. A statement named in no scope wasn't: `a_forbid_names_its_statement` compares names on `CedarAuthorizer::new` alone, so the request handler a node hands over was never read. `the_same_words_in_two_apps_are_two_statements` reads it. The name `a_forbid_names_what_it_says` that `scenarios/policy/authorized-request handler/RED.md` asks for is what that scenario holds. A request handler over what a machine was made knowing, and not what its actor loaded, passed, and now fails `ingress_uses_the_bundle_its_actor_loads`. The stale forbid across a deploy still waits on a node taking up the pointer, as that `RED.md` says, so it wasn't tried.

**4. An outside caller through `temper_api`.** Every route that reaches a record goes through the egress adapter, and that held under the wrong changes tried. `POST /api/authorize` was the one way round, in what it said: finding 117. A read or an ask as a person whoever asks passed, since no scenario sent the API a caller of a kind no statement names. `a_caller_no_statement_permits_reaches_nothing` does, through the production API on production nodes.

The shells in `scenarios/read/first-path/world.rs` and `scenarios/read/api-and-install/world.rs` call `sim.send`, which goes straight to the actor, so no API scenario reaches a node's request handler, and only `scenarios/kernel/start-path/` calls `sim.call`. That is how finding 118 lived. Run through `sim.call` instead, on two seeds of those two groups and `real-app-inputs`, only `two_tenants_race_for_one_pair` failed, on its own helper that looks for a holder of a log it just asked. Changing those shells needs a new red for each of their scenarios, so it is the lead's to say.

**5. Scenario permits.** Each of these gives every action, and is what its scenarios' callers need or more, counted by the production authorizer's answers on three seeds of each group. `unique-key-claims/accounts.rs`'s `everyone` gives a person alone, and only a person asks, so it isn't listed.

| File | Permits, to every action | Used | What the rest hides |
|---|---|---|---|
| `scenarios/kernel/messages-between-actors/parcels.rs` | Person, Agent, App, Platform | Agent | A follow-on run as the platform passes the authorizer. Row `a message's end path runs as the platform` passed everything behind this and the next, and `a message's move runs as the platform` failed only `a_fire_is_checked_at_the_position_it_fills`, outside this group |
| `scenarios/kernel/messages-between-actors/messages_land_in_their_senders_log_order.rs` | the same | Agent | the same |
| `scenarios/kernel/outside-effects/world.rs` | Person, Agent, App | Agent | With every answer action permitted, no scenario saw a refused answer: row `an effect's answer asks no authorizer` |
| `scenarios/kernel/quint-apps/texts/mod.rs`, `SHOP`, `permits_every_move: true` (`running.rs`) | Person and Agent, on top of the shop's own | Person, Agent | The shop's `when: WhenHolds("owner_only")` and `helper_of_the_owner` can't refuse in `a_quint_shop_runs_under_faults`. Row `a Quint statement's condition reads as always` is caught elsewhere, so it hides nothing that isn't tested |
| `scenarios/kernel/commit-core/books.rs` (and the four files beside it), `orders.rs` | Person, Agent | both | Nothing an authorizer scenario doesn't test. No scenario of the group sees a refusal by the authorizer |
| `scenarios/kernel/timers/` (two files, `books::everyone_moves`) | Person, Agent | Agent | The same |
| `scenarios/kernel/confirmed-outcomes/shipping.rs` | Person, Agent | both | The same |
| `scenarios/kernel/idempotent-retries/accounts.rs` | Person, Agent | Person | The same |

None of these was narrowed, since that needs a new red for each scenario. What they hid has a scenario of its own now.

### What this round did not cover

- The stale forbid across a deploy and an app's own budget, which wait on what isn't built.
- A forbid on a group or a role on a node. `MoveMachine::answers_through` makes `Authority::default()`, so a node's machines hold no grants, as `docs/NOT-WIRED.md` says of grants at a read, and a forbid naming a role stops no one until a grant can reach one. It wasn't run as a wrong change.
- `PartRequest` and `part_readable`, which nothing calls.
- `checks/` wasn't run for each row: a row is what the scenarios do.

Plants owed for this round's scenarios, since the same hand wrote them and the fixes: S-READ-02 (an ask says what stopped the step), S-POLICY-01 (a node's request handler has no authorizer; a statement named in no scope; a repeat counted once), S-READ-01 (a machine with no request handler reads every field), S-AUTH-04 (an intent or an answer asks no request handler; a start's read asks none; a value for another write goes through).
