# How strong the DST scenarios are

Sesh, 9 November: fix the weakness in the DST scenarios, where wrong code passes them. So this table holds what happens when the code is wrong on purpose. Each row is one wrong change, made in a scratch copy of the code at origin/main, with the scenarios that claim that code run against it. A wrong change that passes is a gap in the scenarios and not a bug. A gap is closed by a new scenario or a stronger check inside the nodes, with its own real red in its `RED.md`.

Wrong changes tried: 271. Passed every scenario before: 105. Still passing now: 3, not counting 5 that change nothing a caller or a log can see and 6 on code nothing runs yet, each said in its row.

- **Before** is the scenarios on main as they stood at 619eeb13: the scenarios of that code on six seeds, and those it passed again on 20 or 40. The older audit's three bugs and the fault list's attacks ran against every scenario. `5/6` is how many of the seeds tried failed. "not tried before" is a wrong change first made on a later main.
- **Now** is what catches it with this table's new scenarios in, on six seeds. A row caught before was not run again.
- The scenarios a row names are the ones that failed first, up to two of them. Many rows failed more.

This table is kept by hand from the runs. No gate reads it.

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
| journal outside wrong position | `temper-kernel/commit.rs` | **passed**, 20 seeds | `journal_outside` has no caller on a real path, as `promises/held.txt` says of S-LOG-04. Caught by `checks/49-one-log-schema`. **still passes**, 6 seeds |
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
| host header kept | `temper-egress` | caught by `door_drops_a_supplied_host_header` 6/6 |  |
| host header case sensitive | `temper-egress` | caught by `door_drops_a_supplied_host_header` 6/6 |  |
| cluster api only first hop | `temper-egress` | **passed**, 40 seeds | closed, caught by `door_reads_a_path_as_its_far_side_would` 6/6 |
| cluster api names case kept | `temper-egress` | **passed**, 40 seeds | closed, caught by `door_reads_a_path_as_its_far_side_would` 6/6 |
| port may change | `temper-egress` | caught by `door_checks_every_redirect_hop` 6/6 |  |
| scheme may change | `temper-egress` | **passed**, 40 seeds | closed, caught by `door_reads_a_path_as_its_far_side_would` 6/6 |
| host may change | `temper-egress` | caught by `door_refusal_goes_to_the_next_move` 6/6, `door_checks_every_redirect_hop` 5/6 |  |
| prefix not whole segments | `temper-egress` | caught by `door_checks_every_redirect_hop` 6/6 |  |
| prefix not read decoded | `temper-egress` | **passed**, 40 seeds | closed, caught by `door_reads_a_path_as_its_far_side_would` 6/6 |
| decoded only once | `temper-egress` | **passed**, 40 seeds | closed, caught by `door_reads_a_path_as_its_far_side_would` 6/6 |
| no prefix check on a redirect | `temper-egress` | caught by `door_checks_every_redirect_hop` 6/6 |  |
| redirects never end | `temper-egress` | caught by `door_checks_every_redirect_hop` 6/6 |  |
| 303 keeps the method | `temper-egress` | **passed**, 40 seeds | closed, caught by `door_a_redirect_asks_what_its_status_says` 6/6 |
| 302 keeps a post | `temper-egress` | **passed**, 40 seeds | closed, caught by `door_a_redirect_asks_what_its_status_says` 6/6 |
| 307 becomes a get | `temper-egress` | **passed**, 40 seeds | closed, caught by `door_a_redirect_asks_what_its_status_says` 6/6 |
| a get after redirect keeps a body | `temper-egress` | **passed**, 40 seeds | closed, caught by `door_a_redirect_asks_what_its_status_says` 6/6 |
| hop said one short | `temper-egress` | caught by `door_checks_every_redirect_hop` 6/6 |  |
| lost said failed | `temper-egress` | **passed**, 40 seeds | closed, caught by `door_says_failed_only_when_nothing_left` 6/6 |
| not connected said unknown | `temper-egress` | **passed**, 40 seeds | closed, caught by `door_says_failed_only_when_nothing_left` 6/6 |
| next move loses the hop | `temper-egress` | caught by `door_checks_every_redirect_hop` 6/6, `door_checks_the_address_it_reached` 6/6 |  |
| two causes one word | `temper-egress` | caught by `door_refusal_goes_to_the_next_move` 6/6 |  |
| route door reaches | `temper-egress` | caught by `door_parses_a_destination_once` 6/6, `door_refusal_goes_to_the_next_move` 6/6 |  |
| undotted path kept | `temper-egress` | caught by `door_parses_a_destination_once` 6/6, `door_checks_every_redirect_hop` 3/6 |  |
| query counts as path | `temper-egress` | caught by `door_parses_a_destination_once` 5/6 |  |
| connection service reached as endpoint | `temper-egress` | **passed**, 40 seeds | closed, caught by `door_reads_a_path_as_its_far_side_would` 6/6 |
| lookup first address only | `temper-egress` | passed 6 seeds, caught only further on, by `door_refuses_private_addresses_in_any_form` 1/40 |  |
| reached elsewhere not noticed | `temper-egress` | caught by `door_checks_the_address_it_reached` 6/6, `door_refusal_goes_to_the_next_move` 6/6 |  |
| mapped v4 not private | `temper-egress` | caught by `door_refuses_private_addresses_in_any_form` 6/6 |  |
| cgnat not private | `temper-egress` | **passed**, 40 seeds | closed, caught by `door_refuses_every_address_a_name_gives` 6/6 |
| ula not private | `temper-egress` | caught by `door_refuses_private_addresses_in_any_form` 1/6 |  |
| 6to4 not read | `temper-egress` | **passed**, 40 seeds | closed, caught by `door_refuses_every_address_a_name_gives` 6/6 |
| credentials taken | `temper-egress` | **passed**, 40 seeds | closed, caught by `door_says_why_the_one_parse_refused` 6/6 |
| backslash taken | `temper-egress` | caught by `door_parses_a_destination_once` 5/6 |  |
| number host taken | `temper-egress` | caught by `door_refusal_goes_to_the_next_move` 6/6 |  |
| host keeps its case | `temper-egress` | caught by `door_refuses_private_addresses_in_any_form` 4/6 |  |
| port zero taken | `temper-egress` | **passed**, 40 seeds | closed, caught by `door_says_why_the_one_parse_refused` 6/6 |
| multicast reached | `temper-egress` | **passed**, 40 seeds | closed, caught by `door_refuses_every_address_a_name_gives` 6/6 |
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
| a full disk refuses nothing of plain files after boot | `temper-sim` | **passed**, 6 seeds | Only the count a scenario reads goes up, on a disk that really refused. Nothing the code does changes. |
| plain files ignore a full disk | `temper-sim` | not tried before | closed, caught by `full_disk_stays_full_through_a_restart` 6/6, `platform_names_stay_out_of_tenant_reach` 6/6 |

## Load

Sesh, 9 November: an audit saw only 1 to 29 answered requests per run under faults in commit-core, with logs of 1 to 18 rows, and FoundationDB's simulator runs real workloads through faults.

### Before

What each group of scenarios asked of the system under faults, on main at b05400d8, with S-COMMIT-03 in. Counted inside `Sim` by a patch that never landed, on 8 seeds of every scenario, for every `Sim` under faults that took more than 200 scheduled steps. Each cell is median / most, per `Sim` run. CPU is per scenario and seed, at the gate's opt-level 3, on a busy machine. The whole suite cost 62.5 CPU-seconds per seed.

"Answered" counts calls a caller heard a reply to. "Commits" counts runs whose transaction went in, and a repeat answered from its receipt is one. "Longest log" is the most rows one actor's log held on any view. "Killed in recovery" counts nodes that died in their own recovery, as the harness saw it. "Timers run" counts runs of a timer begun.

| Group | Runs | Answered | Commits | Longest log | Killed in recovery | Timers run | Sim. seconds | Steps | CPU s per seed |
|---|---|---|---|---|---|---|---|---|---|
| door/declared-destinations | 48 | 19 / 32 | 25.5 / 43 | 2 / 2 | 2.5 / 22 | 0 / 0 | 153 / 626 | 1543 / 4954 | 0.12 / 0.30 |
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
| door/declared-destinations | 1634 | 60% | 12% | 17% | 9% | 2% | 0% | 41 | 10.2 | 41% |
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

- **A workload driver**, `temper_sim::clients`: many clients over many records, each asking one thing at a time through the real path, on whichever node the seed picks, and asking again under the same key when an attempt fails, when its node dies, or when it has waited too long. It is generic over an app's moves (`Asks`).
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
| Rows in real logs |  | 304 (176 to 630) |  | 360 (216 to 674) |
| Longest real log | 7 (most 20), of any view | 26 (8 to 55) | 9.5 (most 24), of any view | 19 (5 to 61) |
| Timers run | 0 (most 13) | 0 | 5 (most 25) | 130 (75 to 189) |
| Armings fired, in real logs |  | 0 |  | 70 (47 to 110) |
| Armings given up on, in real logs |  | 0 |  | 5 (1 to 10) |
| Armings ended with nothing asking, in real logs |  | 0 |  | 14 (5 to 38) |
| Restores holding a receipt |  | 175 (117 to 224) |  | 284 (227 to 384) |
| Repeats told their first receipt |  | 210 (148 to 302) |  | 136 (92 to 210) |
| Simulated seconds | 247 | 720 | 2,050 | 1,846 |
| Steps | 3,456 | 26,630 | 8,695 | 38,539 |
| CPU-seconds per seed | 0.20 (most 0.28) | 3.38 (p90 4.31, most 8.99) | 0.21 (most 0.56) | 5.00 (p90 6.84, most 13.48) |

A seed takes one run, and takes another only if that run is under a floor, so the most is what a second or third run costs: 11 of 200 seeds of the first took more than one, and 17 of 200 of the second. Together they add about 8 CPU-seconds per seed to the suite's 62.5. The timers' before spends its simulated time waiting with no asks, and its seconds include that.

### What the scenarios read

A view is a node's database as it stands, and it can hold a tail no one was told of, which is then lost with its node. So in both scenarios a view only ever breaks a rule that holds of any log: a key in it twice, a fire before its time or twice, a row out of place, a commit not naming its next due time, or a receipt its epoch owes that isn't there. A view never says that something happened.

What a run did, and what must hold at its end, comes from each actor's real log: when the clients have stopped, each actor is asked by a move no app declares. It is refused and writes nothing, and its reply passes the same check as any other. What that move read, once a check that found its holder still the owner has let it go, is that actor's real log, and every receipt must be in it. The counts of fires and give-ups the floors stand on are read from those logs.

When the faults end the clocks come back to agreeing. A skew is the machine's and no fault's end ends it, so a skew wider than a lease of 3 seconds went on stopping nodes through the last look.

### The floor

Each heavy scenario's `enough` runs seeds until they have shown what it looks for, at least one and at most three, and fails on an assertion if the count per run is under its floor. They sit a little under what the worst three seeds in a row reach, so a seed that falls short takes another, and a fall that lasts fails.

| Per run | `answers_hold_under_heavy_load` | `timers_fire_once_under_heavy_load` |
|---|---|---|
| Answered under faults | 190 | 280 |
| A caller told of a commit | 170 | 150 |
| Killed in recovery | 11 | 9 |
| Repeats told their first receipt | 145 | |
| Restores holding a receipt | 115 | |
| Armings fired, in the real logs | | 47 |
| Armings given up on, in the real logs | | 1 |
| Armings ended with nothing asking, in the real logs | | 4 |
| Runs in which a host's chosen delivery ran | | 1 |

### Wrong changes these scenarios must fail on

`timers_fire_once_under_heavy_load` passed 12 seeds with a fire's checks, the give-up record and the wake's way out together, since it asked and read in ways that hid all three. A client's ask woke what the wake's way should have, no delivery was ever early or spent, and no ticket ever ran out of retries. So it now has doomed tickets whose every delivery fails, a host that chooses deliveries between rounds as `a_delivery_fires_only_a_live_due_arming` does, 20 minutes with nothing asking, and real logs in which nothing may be newer than the asking.

Each row is one wrong change in a scratch tree. "Before" is the scenario as it first landed. "Now" is the scenario as it stands, on 12 seeds, for the first five rows. The rest ran on 8 seeds, against the scenarios as they first landed, whose checks of them have not changed. A number under 12 means the rest of those seeds passed, and a gate of 200 seeds is red on any one that fails.

| Wrong change | Code | Before | Now |
|---|---|---|---|
| A fire's checks out: a delivery fires what it is given, live or not, due or not | `temper-kernel/commit.rs` | **passed**, 12 seeds | caught, 10/12: a fire before its arming's due time, or one naming no arming |
| The give-up record out: a timer out of retries is dropped with nothing written | `vendor/temperd/crates/execution/src/run.rs` | **passed**, 12 seeds | caught, 12/12: its real log leaves the arming live |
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
