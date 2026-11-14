import Explorer

/-! `check.sh` runs this file and keeps what it prints in `AXIOMS.txt`. -/

-- The search
#print axioms Explorer.search_report_is_true
#print axioms Explorer.every_reported_violation_is_a_real_run
#print axioms Explorer.every_stored_state_has_a_real_run
#print axioms Explorer.search_finds_a_violation_within_its_bounds
#print axioms Explorer.search_visits_every_state_within_its_bounds
#print axioms Explorer.search_decides_a_finite_system
#print axioms Explorer.search_keeps_to_budget
#print axioms Explorer.search_keeps_to_bytes_budget
#print axioms Explorer.never_enabled_is_exact

-- State hashing
#print axioms Explorer.hashTable_is_lawful
#print axioms Explorer.fingerprints_need_no_collision

-- Treating renamed records as one state
#print axioms Explorer.search_up_to_renaming_is_true
#print axioms Explorer.search_up_to_renaming_finds_a_violation
#print axioms Explorer.never_enabled_is_exact_up_to_renaming

-- What admission runs: the actual run, replayed
#print axioms Explorer.every_violation_explore_reports_is_a_real_run
#print axioms Explorer.a_run_that_does_not_stand_is_a_defect
#print axioms Explorer.undoRenamings_replays
#print axioms Explorer.brokenRun_stands
#print axioms Explorer.explore_report_is_true
#print axioms Explorer.explore_has_no_defect
#print axioms Explorer.explore_finds_a_violation_within_its_bounds
#print axioms Explorer.explore_never_enabled_is_exact

-- What the line the Rust prints reads
#print axioms Explorer.search_expanded
#print axioms Explorer.this_line_says_less
#print axioms Explorer.the_lines_agree_when_exhausted
#print axioms Explorer.never_enabled_expanded_is_exact
#print axioms Explorer.never_enabled_expanded_is_exact_up_to_renaming
#print axioms Explorer.explore_never_enabled_expanded_is_exact

-- Trying one order
#print axioms Explorer.one_order_keeps_a_violation
#print axioms Explorer.one_order_finds_a_violation
#print axioms Explorer.clean_of_one_order_clean
#print axioms Explorer.search_trying_one_order_is_true
#print axioms Explorer.one_order_exhausted_means_clean
#print axioms Explorer.one_order_keeps_what_can_run
#print axioms Explorer.one_order_never_enabled_is_true
#print axioms Explorer.one_order_never_enabled_is_exact_when_exhausted
#print axioms Explorer.independent_of_may_try_one_order
#print axioms Explorer.independent_runs_of_may_try_one_order

-- All three at once
#print axioms Explorer.harmless_trying_only
#print axioms Explorer.twins_are_tried_together
#print axioms Explorer.all_shortcuts_find_a_violation
#print axioms Explorer.all_shortcuts_report_truly
#print axioms Explorer.all_shortcuts_report_real_runs
#print axioms Explorer.all_shortcuts_never_enabled_is_true
#print axioms Explorer.all_shortcuts_never_enabled_is_exact_when_exhausted

-- Every assumption can be met
#print axioms Explorer.Examples.flags_renamings_are_harmless
#print axioms Explorer.Examples.swaps_undo
#print axioms Explorer.Examples.flags_safe_to_defer
#print axioms Explorer.Examples.records_keep_to_footprint
#print axioms Explorer.Examples.record_moves_are_independent
#print axioms Explorer.Examples.records_safe_to_defer
#print axioms Explorer.Examples.search_finds_this_violation
#print axioms Explorer.Examples.search_decides_this_system
#print axioms Explorer.Examples.explore_is_justified_here
#print axioms Explorer.Examples.explore_finds_this_violation
#print axioms Explorer.Examples.explore_with_renaming_off_is_justified
#print axioms Explorer.Examples.explore_prints_a_run_the_real_step_takes
#print axioms Explorer.Examples.explore_prints_this_line
#print axioms Explorer.Examples.all_shortcuts_are_justified_here
#print axioms Explorer.Examples.all_shortcuts_find_this_violation_by_theorem
#print axioms Explorer.Examples.shortcuts_save_states
#print axioms Explorer.Examples.all_shortcuts_find_this_violation
#print axioms Explorer.Examples.one_order_prints_this_line

-- Depth under one order
#print axioms Explorer.Examples.one_order_moves_a_violation_deeper
#print axioms Explorer.Examples.one_order_moves_a_violation_one_level_deeper

-- Dropping an assumption, and claims that would be false
#print axioms Explorer.Examples.fingerprints_can_lose_a_violation
#print axioms Explorer.Examples.rule_that_singles_out_a_record_loses_a_violation
#print axioms Explorer.Examples.step_that_singles_out_a_record_makes_up_a_violation
#print axioms Explorer.Examples.both_writing_what_the_rule_reads_loses_a_violation
#print axioms Explorer.Examples.reading_what_the_other_writes_loses_a_violation
#print axioms Explorer.Examples.deferring_for_ever_loses_a_violation
#print axioms Explorer.Examples.move_by_move_line_would_be_false_under_renaming
#print axioms Explorer.Examples.action_line_is_true_under_renaming
#print axioms Explorer.Examples.action_line_is_exact_by_theorem
#print axioms Explorer.Examples.stored_trail_does_not_replay
#print axioms Explorer.Examples.wrong_undoing_is_refused_as_a_defect
#print axioms Explorer.Examples.bytes_budget_stops_with_states_to_spare
#print axioms Explorer.Examples.bytes_budget_can_hide_a_violation
#print axioms Explorer.Examples.search_finds_this_violation_with_bytes_counted
#print axioms Explorer.Examples.states_budget_names_itself
#print axioms Explorer.Examples.start_over_budget_with_nothing_new_is_exhausted
#print axioms Explorer.Examples.one_before_two_meets_no_all_shortcuts_theorem
#print axioms Explorer.Examples.shortcuts_safe_alone_lose_a_violation_together
