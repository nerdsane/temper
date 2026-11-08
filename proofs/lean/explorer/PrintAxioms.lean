import Explorer

/-! `check.sh` runs this file and keeps what it prints in `AXIOMS.txt`. -/

-- The search
#print axioms Explorer.search_report_is_true
#print axioms Explorer.every_reported_violation_is_a_real_run
#print axioms Explorer.search_finds_a_violation_within_its_bounds
#print axioms Explorer.search_visits_every_state_within_its_bounds
#print axioms Explorer.search_decides_a_finite_system
#print axioms Explorer.search_keeps_to_budget
#print axioms Explorer.never_enabled_is_exact

-- State hashing
#print axioms Explorer.hashTable_is_lawful
#print axioms Explorer.fingerprints_need_no_collision

-- Treating renamed records as one state
#print axioms Explorer.search_up_to_renaming_is_true
#print axioms Explorer.search_up_to_renaming_finds_a_violation

-- Trying one order
#print axioms Explorer.one_order_keeps_a_violation
#print axioms Explorer.one_order_finds_a_violation
#print axioms Explorer.clean_of_one_order_clean
#print axioms Explorer.search_trying_one_order_is_true
#print axioms Explorer.one_order_exhausted_means_clean
#print axioms Explorer.independent_of_may_try_one_order
#print axioms Explorer.independent_runs_of_may_try_one_order

-- All three at once
#print axioms Explorer.harmless_trying_only
#print axioms Explorer.all_shortcuts_find_a_violation
#print axioms Explorer.all_shortcuts_report_truly

-- Every assumption can be met
#print axioms Explorer.Examples.flags_renamings_are_harmless
#print axioms Explorer.Examples.flags_safe_to_defer
#print axioms Explorer.Examples.all_shortcuts_are_justified_here
#print axioms Explorer.Examples.records_keep_to_footprint
#print axioms Explorer.Examples.record_moves_are_independent
#print axioms Explorer.Examples.shortcuts_save_states
#print axioms Explorer.Examples.all_shortcuts_find_this_violation

-- Depth under one order, and dropping an assumption
#print axioms Explorer.Examples.one_order_moves_a_violation_deeper
#print axioms Explorer.Examples.fingerprints_can_lose_a_violation
#print axioms Explorer.Examples.rule_that_singles_out_a_record_loses_a_violation
#print axioms Explorer.Examples.step_that_singles_out_a_record_makes_up_a_violation
#print axioms Explorer.Examples.both_writing_what_the_rule_reads_loses_a_violation
#print axioms Explorer.Examples.reading_what_the_other_writes_loses_a_violation
#print axioms Explorer.Examples.deferring_for_ever_loses_a_violation
