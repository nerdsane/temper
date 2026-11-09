# How strong the DST scenarios are

Sesh, 9 November: fix the weakness in the DST scenarios, where wrong code passes them. So this table holds what happens when the code is wrong on purpose. Each row is one wrong change, made in a scratch copy of the code at origin/main, with the scenarios that claim that code run against it. A wrong change that passes is a gap in the scenarios and not a bug. A gap is closed by a new scenario or a stronger check inside the nodes, with its own real red in its `RED.md`.

Wrong changes tried so far: 238. Passed every scenario before: 105. Still passing now: 70, not counting 3 that change nothing a caller or a log can see and 4 on code nothing runs yet, each said in its row.

- **Before** is the scenarios on main as they stood at 619eeb13: the scenarios of that code on six seeds, and those it passed again on 20 or 40. `5/6` is how many of the seeds tried failed.
- **Now** is what catches it with this table's new scenarios in, on six seeds. A row caught before was not run again unless it says so.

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
| due read on bare clock | `temper-kernel/commit.rs` | **passed**, 20 seeds | Not closed, and no gap of the scenarios: SPEC S-WORK-02 and the model's G-DUE read the holder's clock, and the code reads commit time. This wrong change is the model's reading. Which is right is Sesh's. **still passes**, 6 seeds |
| early fire rearms no retries | `temper-kernel/commit.rs` | **passed**, 20 seeds | closed, caught by `an_early_delivery_keeps_the_timers_retries` 6/6 |
| early delivery drops the timer | `temper-kernel/commit.rs` | caught by `a_delivery_fires_only_a_live_due_arming` 6/6 |  |
| fire acts as the platform | `temper-kernel/commit.rs` | caught by `a_fire_is_one_append_of_the_whole_move` 6/6, `armed_work_takes_what_its_commit_stored` 6/6 |  |
| fire loses trace context | `temper-kernel/commit.rs` | **passed**, 20 seeds | closed, caught by `a_fire_takes_what_its_arming_stored` 6/6, `a_give_up_is_one_commit_of_its_arming` 6/6 |
| fire loses its input | `temper-kernel/commit.rs` | caught by `armed_work_takes_what_its_commit_stored` 6/6, `replay_folds_what_was_stored_under_a_newer_bundle` 6/6 |  |
| no retries for a fire | `temper-kernel/commit.rs` | caught by `a_fire_is_one_append_of_the_whole_move` 1/6 |  |
| give up leaves arming in next due | `temper-kernel/commit.rs` | caught by `log_with_a_live_arming_has_its_timer` 6/6, `timer_out_of_retries_ends_in_a_journaled_give_up` 6/6 |  |
| give up key names no timer | `temper-kernel/commit.rs` | **passed**, 20 seeds | open |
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
| journal outside wrong position | `temper-kernel/commit.rs` | **passed**, 20 seeds | `journal_outside` has no caller on a real path, as `promises/held.txt` says of S-LOG-04. **still passes**, 6 seeds |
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
| foreign id read as user | `temper-kernel/log.rs` | **passed**, 20 seeds | open |
| bool inverted on read | `temper-kernel/log.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `a_rotated_key_stays_rotated` 6/6 |  |
| intent target lost on read | `temper-kernel/log.rs` | **passed**, 20 seeds | closed, caught by `a_commit_holds_each_follow_on_as_declared` 6/6 |
| message input lost on read | `temper-kernel/log.rs` | **passed**, 20 seeds | open |
| timer input lost on read | `temper-kernel/log.rs` | **passed**, 20 seeds | closed, caught by `a_commit_holds_each_follow_on_as_declared` 6/6, `a_fire_takes_what_its_arming_stored` 6/6 |
| cancel read as arm named | `temper-kernel/log.rs` | **passed**, 20 seeds | open |
| outside call request dropped | `temper-kernel/log.rs` | **passed**, 20 seeds | closed, caught by `a_row_reads_back_as_it_was_written` 6/6 |
| receipt for any principal | `temper-kernel/platform.rs` | **passed**, 20 seeds | open |
| receipt for any action | `temper-kernel/platform.rs` | **passed**, 20 seeds | **still passes**, 6 seeds |
| retry loses what it made | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `caller_text_moves_no_key` 1/6 |  |
| every delivery decides again | `temper-kernel/platform.rs` | **passed**, 20 seeds | open |
| retry says the next position | `temper-kernel/platform.rs` | caught by `a_deleted_tenant_is_gone_for_good` 6/6, `caller_text_moves_no_key` 3/6 |  |
| retry loses what it read | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `one_request_delivered_twice_is_one_move` 6/6 |
| anyone reads a binding | `temper-kernel/platform.rs` | **passed**, 20 seeds | open |
| a person reads the vault | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `every_row_of_the_table_is_held` 6/6 |
| a person records an import | `temper-kernel/platform.rs` | **passed**, 20 seeds | open |
| an agent erases its person | `temper-kernel/platform.rs` | caught by `who_may_do_what_is_one_closed_table` 6/6 |  |
| anyone erases anyone | `temper-kernel/platform.rs` | caught by `who_may_do_what_is_one_closed_table` 6/6 |  |
| anyone renames | `temper-kernel/platform.rs` | caught by `readable_names_are_per_owner` 6/6 |  |
| anyone deletes an app | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6 |  |
| the platform renames | `temper-kernel/platform.rs` | **passed**, 20 seeds | The table refuses the platform before this line reads, so nothing changes. **still passes**, 6 seeds |
| people need no mark | `temper-kernel/platform.rs` | caught by `a_deleted_tenant_is_gone_for_good` 6/6, `only_a_person_makes_an_app` 6/6 |  |
| agents need no mark | `temper-kernel/platform.rs` | caught by `a_decision_names_the_positions_it_read` 6/6, `a_deleted_app_is_gone_for_good` 6/6 |  |
| marks swapped | `temper-kernel/platform.rs` | caught by `a_decision_names_the_positions_it_read` 6/6, `a_deleted_app_is_gone_for_good` 6/6 |  |
| platform may claim a binding | `temper-kernel/platform.rs` | **passed**, 20 seeds | open |
| delete tenant leaves the log open | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| name taken across owners | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `readable_names_are_per_owner` 6/6 |  |
| retired name comes free | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6 |  |
| delete app destroys no key | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6 |  |
| delete app not retired | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| delete tenant keeps identity key | `temper-kernel/platform.rs` | caught by `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| delete tenant keeps app keys | `temper-kernel/platform.rs` | caught by `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| delete tenant keeps user keys | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `a_delete_destroys_each_key_once` 6/6 |
| delete tenant destroys retired again | `temper-kernel/platform.rs` | **passed**, 20 seeds | open |
| erase destroys no key | `temper-kernel/platform.rs` | caught by `who_may_do_what_is_one_closed_table` 6/6 |  |
| erased identity still reads | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `a_platform_move_takes_only_what_it_says` 6/6 |
| erase twice allowed | `temper-kernel/platform.rs` | **passed**, 20 seeds | open |
| id ignores epoch | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `two_holders_of_one_position_draw_two_ids` 6/6 |
| id ignores position | `temper-kernel/platform.rs` | caught by `a_decision_names_the_positions_it_read` 6/6, `a_deleted_app_is_gone_for_good` 6/6 |  |
| id ignores log | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `a_rotated_key_stays_rotated` 3/6 |  |
| claim for an unknown tenant | `temper-kernel/platform.rs` | caught by `platform_facts_live_in_their_logs` 6/6 |  |
| claim taken twice | `temper-kernel/platform.rs` | caught by `platform_facts_live_in_their_logs` 6/6 |  |
| bind twice | `temper-kernel/platform.rs` | **passed**, 20 seeds | open |
| rotate loses its marks | `temper-kernel/platform.rs` | caught by `a_rotated_key_stays_rotated` 6/6 |  |
| decision reads one short | `temper-kernel/platform.rs` | caught by `a_decision_names_the_positions_it_read` 6/6 |  |
| claim position not named | `temper-kernel/platform.rs` | caught by `a_decision_names_the_positions_it_read` 6/6 |  |
| import forgets earlier edges | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `a_platform_move_takes_only_what_it_says` 6/6 |
| import from a dead app | `temper-kernel/platform.rs` | **passed**, 20 seeds | open |
| extra input taken | `temper-kernel/platform.rs` | caught by `only_a_person_makes_an_app` 6/6 |  |
| retired app still live | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| vault read always found | `temper-kernel/platform.rs` | caught by `a_deleted_tenant_is_gone_for_good` 6/6, `platform_facts_live_in_their_logs` 6/6 |  |
| first fact written wins | `temper-kernel/platform.rs` | caught by `a_decision_names_the_positions_it_read` 6/6, `a_deleted_app_is_gone_for_good` 6/6 |  |
| platform clock only | `temper-kernel/platform.rs` | **passed**, 20 seeds | closed, caught by `a_platform_log_keeps_its_commit_time` 6/6 |
| tenant log takes cluster moves | `temper-kernel/platform.rs` | **passed**, 20 seeds | open |
| cluster log takes tenant reads | `temper-kernel/platform.rs` | **passed**, 20 seeds | open |
| negative claim position taken | `temper-kernel/platform.rs` | **passed**, 20 seeds | open |
| empty key set taken | `temper-kernel/platform.rs` | **passed**, 20 seeds | open |
| blank text taken | `temper-kernel/platform.rs` | **passed**, 20 seeds | open |
| tenant makes no keys | `temper-kernel/platform.rs` | caught by `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| app makes no key | `temper-kernel/platform.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| app owner from the agent | `temper-kernel/platform.rs` | caught by `only_a_person_makes_an_app` 6/6 |  |
| rename may take own name back | `temper-kernel/platform.rs` | caught by `readable_names_are_per_owner` 6/6 |  |
| app keys map forgets after rename | `temper-kernel/platform.rs` | **passed**, 20 seeds | open |
| vault entry recorded under wrong kind | `temper-kernel/platform.rs` | caught by `a_deleted_tenant_is_gone_for_good` 6/6, `platform_facts_live_in_their_logs` 6/6 |  |
| identity recorded twice | `temper-kernel/platform.rs` | **passed**, 20 seeds | open |
| issuer recorded twice | `temper-kernel/platform.rs` | caught by `platform_facts_live_in_their_logs` 6/6 |  |
| node joined twice | `temper-kernel/platform.rs` | **passed**, 20 seeds | open |
| destroy deletes before listing | `temper-kernel/keys.rs` | **passed**, 20 seeds | open |
| wrap not bound to the id | `temper-kernel/keys.rs` | **passed**, 20 seeds | open |
| parse takes any spelling | `temper-kernel/keys.rs` | **passed**, 20 seeds | open |
| parse takes any scope | `temper-kernel/keys.rs` | **passed**, 20 seeds | open |
| user key written raw | `temper-kernel/keys.rs` | caught by `a_deleted_tenant_is_gone_for_good` 6/6, `who_may_do_what_is_one_closed_table` 6/6 |  |
| make takes a destroy | `temper-kernel/keys.rs` | **passed**, 20 seeds | open |
| destroy takes a make | `temper-kernel/keys.rs` | **passed**, 20 seeds | open |
| listed entry deletes the entry | `temper-kernel/keys.rs` | **passed**, 20 seeds | open |
| destroy recorded as made | `temper-kernel/outside.rs` | caught by `a_deleted_app_is_gone_for_good` 6/6, `a_deleted_tenant_is_gone_for_good` 6/6 |  |
| change holds more than it names | `temper-kernel/outside.rs` | **passed**, 20 seeds | open |
| journal skips other changes | `temper-kernel/outside.rs` | **passed**, 20 seeds | open |
| blob hash not checked | `temper-kernel/outside.rs` | **passed**, 20 seeds | open |
| mint takes a loose id | `temper-kernel/scope.rs` | **passed**, 20 seeds | open |
| guard not read | `temper-step` | **passed**, 20 seeds | open |
| status not read | `temper-step` | caught by `a_fire_is_one_append_of_the_whole_move` 6/6, `commit_holds_the_whole_move` 6/6 |  |
| opening on existing ignores status | `temper-step` | **passed**, 20 seeds | open |
| create over existing | `temper-step` | caught by `answers_name_their_actor_and_position` 6/6, `every_move_is_checked_at_the_position_it_fills` 6/6 |  |
| rule checks skipped | `temper-step` | **passed**, 20 seeds | open |
| only first rule checked | `temper-step` | **passed**, 20 seeds | open |
| effect failure refused as could not run | `temper-step` | caught by `effect_that_cannot_apply_is_refused_by_name` 6/6 |  |
| off calendar blamed on the effect | `temper-step` | **passed**, 20 seeds | open |
| stamp updated not set | `temper-step` | **passed**, 20 seeds | open |
| set field no stamp | `temper-step` | caught by `spawned_children_land_in_their_parents_commit` 6/6 |  |
| spawn over a child | `temper-step` | caught by `spawned_children_land_in_their_parents_commit` 6/6 |  |
| set on a missing child | `temper-step` | **passed**, 20 seeds | open |
| written lists each write | `temper-step` | **passed**, 20 seeds | open |
| written forgets the child | `temper-step` | caught by `answers_name_their_actor_and_position` 6/6, `commit_holds_the_whole_move` 6/6 |  |
| timer due is now | `temper-step` | caught by `a_delivery_fires_only_a_live_due_arming` 6/6, `a_fire_is_one_append_of_the_whole_move` 6/6 |  |
| follow ons skip cancel | `temper-step` | caught by `timer_lands_in_the_commit_that_arms_it` 6/6 |  |
| blank record ignores initial | `temper-step` | caught by `every_move_is_checked_at_the_position_it_fills` 6/6 |  |
| message input dropped | `temper-step` | **passed**, 20 seeds | open |
| message paths dropped | `temper-step` | **passed**, 20 seeds | open |
| arm input dropped | `temper-step` | caught by `armed_work_takes_what_its_commit_stored` 6/6, `replay_folds_what_was_stored_under_a_newer_bundle` 6/6 |  |
| guard reads next not before | `temper-step` | **passed**, 20 seeds | open |
| undeclared key taken | `temper-ir` schema | **passed**, 6 seeds | open |
| server key taken from a caller | `temper-ir` schema | **passed**, 6 seeds | open |
| wrong type taken | `temper-ir` schema | **passed**, 6 seeds | open |
| repeated key taken | `temper-ir` schema | **passed**, 6 seeds | open |
| acting for is the caller | `temper-ir` schema | **passed**, 6 seeds | open |
| host header kept | `temper-egress` | caught by `door_drops_a_supplied_host_header` 6/6 |  |
| host header case sensitive | `temper-egress` | caught by `door_drops_a_supplied_host_header` 6/6 |  |
| cluster api only first hop | `temper-egress` | **passed**, 40 seeds | open |
| cluster api names case kept | `temper-egress` | **passed**, 40 seeds | open |
| port may change | `temper-egress` | caught by `door_checks_every_redirect_hop` 6/6 |  |
| scheme may change | `temper-egress` | **passed**, 40 seeds | open |
| host may change | `temper-egress` | caught by `door_refusal_goes_to_the_next_move` 6/6, `door_checks_every_redirect_hop` 5/6 |  |
| prefix not whole segments | `temper-egress` | caught by `door_checks_every_redirect_hop` 6/6 |  |
| prefix not read decoded | `temper-egress` | **passed**, 40 seeds | open |
| decoded only once | `temper-egress` | **passed**, 40 seeds | open |
| no prefix check on a redirect | `temper-egress` | caught by `door_checks_every_redirect_hop` 6/6 |  |
| redirects never end | `temper-egress` | caught by `door_checks_every_redirect_hop` 6/6 |  |
| 303 keeps the method | `temper-egress` | **passed**, 40 seeds | open |
| 302 keeps a post | `temper-egress` | **passed**, 40 seeds | open |
| 307 becomes a get | `temper-egress` | **passed**, 40 seeds | open |
| a get after redirect keeps a body | `temper-egress` | **passed**, 40 seeds | open |
| hop said one short | `temper-egress` | caught by `door_checks_every_redirect_hop` 6/6 |  |
| lost said failed | `temper-egress` | **passed**, 40 seeds | open |
| not connected said unknown | `temper-egress` | **passed**, 40 seeds | open |
| next move loses the hop | `temper-egress` | caught by `door_checks_every_redirect_hop` 6/6, `door_checks_the_address_it_reached` 6/6 |  |
| two causes one word | `temper-egress` | caught by `door_refusal_goes_to_the_next_move` 6/6 |  |
| route door reaches | `temper-egress` | caught by `door_parses_a_destination_once` 6/6, `door_refusal_goes_to_the_next_move` 6/6 |  |
| undotted path kept | `temper-egress` | caught by `door_parses_a_destination_once` 6/6, `door_checks_every_redirect_hop` 3/6 |  |
| query counts as path | `temper-egress` | caught by `door_parses_a_destination_once` 5/6 |  |
| connection service reached as endpoint | `temper-egress` | **passed**, 40 seeds | open |
| lookup first address only | `temper-egress` | passed 6 seeds, caught only further on, by `door_refuses_private_addresses_in_any_form` 1/40 |  |
| reached elsewhere not noticed | `temper-egress` | caught by `door_checks_the_address_it_reached` 6/6, `door_refusal_goes_to_the_next_move` 6/6 |  |
| mapped v4 not private | `temper-egress` | caught by `door_refuses_private_addresses_in_any_form` 6/6 |  |
| cgnat not private | `temper-egress` | **passed**, 40 seeds | open |
| ula not private | `temper-egress` | caught by `door_refuses_private_addresses_in_any_form` 1/6 |  |
| 6to4 not read | `temper-egress` | **passed**, 40 seeds | open |
| credentials taken | `temper-egress` | **passed**, 40 seeds | open |
| backslash taken | `temper-egress` | caught by `door_parses_a_destination_once` 5/6 |  |
| number host taken | `temper-egress` | caught by `door_refusal_goes_to_the_next_move` 6/6 |  |
| host keeps its case | `temper-egress` | caught by `door_refuses_private_addresses_in_any_form` 4/6 |  |
| port zero taken | `temper-egress` | **passed**, 40 seeds | open |
| multicast reached | `temper-egress` | **passed**, 40 seeds | open |
| txn now is monotonic | `temper-host` | caught by `commit_time_never_goes_back` 6/6, `log_with_a_live_arming_has_its_timer` 2/6 |  |
| send under no scope | `temper-host` | passed 6 seeds, caught only further on, by `corrupted_upload_never_lands` 8/8, `every_protocol_step_is_judged` 8/8 |  |
| give up never forgotten | `temper-host` | **passed**, 8 seeds | open |
| give up always forgotten | `temper-host` | passed 6 seeds, caught only further on, by `timer_give_up_is_recorded` 8/8 |  |
| scope refusal ignored | `temper-host` | **passed**, 8 seeds | open |
| start hook error ignored | `temper-host` | **passed**, 8 seeds | No machine's start fails yet. |
| timer retries ignored | `temper-host` | caught by `a_fire_is_one_append_of_the_whole_move` 1/6 |  |
| timer attempt reset | `temper-host` | **passed**, 8 seeds | No machine reads a timer's attempt yet. |
| timer deadline now | `temper-host` | **passed**, 8 seeds | No machine reads a timer's deadline yet: it reads its arming's due time. |
| handler error is empty reply | `temper-host` | caught by `failed_read_is_never_absent_or_a_create` 6/6, `failures_hold_a_code_and_a_fixed_sentence` 6/6 |  |
| timer run error swallowed | `temper-host` | caught by `log_with_a_live_arming_has_its_timer` 6/6, `timer_out_of_retries_ends_in_a_journaled_give_up` 6/6 |  |
| platform log sends under app shape | `temper-host` | **passed**, 8 seeds | A platform log sends nothing yet. |
| list ignores the limit | `temper-host` | passed 6 seeds, caught only further on, by `list_takes_a_start_and_a_limit` 8/8 |  |
| list ignores the start | `temper-host` | passed 6 seeds, caught only further on, by `list_takes_a_start_and_a_limit` 8/8 |  |
| cancel is not passed on | `temper-host` | caught by `a_fire_is_one_append_of_the_whole_move` 2/6 |  |
| sends ride on another tickets check | `vendor/temperd` | caught by `corrupted_upload_never_lands` 6/6, `every_protocol_step_is_judged` 6/6 |  |
| check reads a far sibling | `vendor/temperd` | caught by `corrupted_upload_never_lands` 6/6, `rare_steps_are_judged` 6/6 |  |
| router answers reads early | `vendor/temperd` | caught by `a_log_replays_as_the_run_did` 6/6, `answered_writes_are_in_every_later_restore` 6/6 |  |
| reply bound one file early | `vendor/temperd` | caught by `a_decision_names_the_positions_it_read` 6/6, `a_deleted_app_is_gone_for_good` 6/6 |  |
| fence ignores the epoch | `vendor/temperd` | **passed**, 8 seeds | open |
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
| a full disk refuses nothing of plain files after boot | `temper-sim` | **passed**, 6 seeds | open |
