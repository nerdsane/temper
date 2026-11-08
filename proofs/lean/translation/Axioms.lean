import Translation

/-! Every main theorem's axioms. `check.sh` compares this output with `AXIOMS.txt` and refuses
anything beyond Lean's three standard axioms. -/

#print axioms Translation.valid_questions_mean_the_rule_holds
#print axioms Translation.a_liveness_rule_with_no_outline_gets_no_questions
#print axioms Translation.single_record_rule_holds
#print axioms Translation.cross_record_rule_holds
#print axioms Translation.step_rule_holds
#print axioms Translation.liveness_rule_holds
#print axioms Translation.left_side_questions_are_enough
#print axioms Translation.term_of_expression_means_the_expression
#print axioms Translation.terms_after_mean_the_row_after
#print axioms Translation.Example.paid_is_never_negative
#print axioms Translation.Example.without_its_helper_the_rule_has_an_invalid_question
#print axioms Translation.Example.amount_never_changes
#print axioms Translation.Example.every_amount_is_within_every_ceiling
#print axioms Translation.Example.every_open_invoice_settles
#print axioms Translation.Example.the_invoice_opens_and_expires
#print axioms Translation.Example.a_fair_run_exists
#print axioms Translation.Example.runs_make_any_number_of_records
#print axioms Translation.Example.at_most_one_open_is_false
#print axioms Translation.Example.at_most_one_open_has_an_invalid_question
