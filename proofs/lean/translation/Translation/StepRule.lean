import Translation.Moves

/-!
# Step rules: valid questions mean every move on the type keeps the rule

A step rule is a Default-until-Sesh-answers line on S-IR-04, so this file follows the default as
written: it is checked on every move, with one question per move kind. A first move has no record
before it, so it answers what the rule asks of a new record.
-/

namespace Translation

/-- A step rule's questions being valid means it holds of every committed move on the type, on every
run: of the record before and after a move on it, and of the record a first move makes. -/
theorem step_rule_holds {app : App} {recordType : String} {holds : Expr BeforeAndAfter .bool}
    {ofNewRecord : Expr OneRecord .bool}
    (valid : ∀ question ∈ stepRuleQuestions app recordType holds ofNewRecord, question.Valid) :
    Rule.HoldsOnEveryRun app (.stepRule recordType holds ofNewRecord) := by
  intro run n move view attempted onType allowed
  let world := worldAt app run n
  have sameRecords : (takeFollowOn world (run n)).records = world.records :=
    taking_a_follow_on_keeps_the_records world (run n)
  rw [allowed_view_reads_only_the_records sameRecords] at allowed
  obtain ⟨before, starts, isView, guardPasses⟩ := allowed_view_is_the_moves_view allowed
  subst isView
  have isAsked : keepsStepRule holds ofNewRecord move.action ∈
      stepRuleQuestions app recordType holds ofNewRecord :=
    List.mem_map.mpr ⟨move.action, attempted_action_is_asked_about attempted onType.symm, rfl⟩
  have seen := allowed_move_meets_the_question move.action _ before blankRow move.input move.context
    starts guardPasses
  have answer := valid _ isAsked (assignmentFor before blankRow move.input move.context)
  have concluded := conclusion_of_implication answer seen.allowed
  rw [onType] at starts
  cases startsHere : move.action.start with
  | firstMove initial =>
    have storedIsNone := (first_move_needs_no_record startsHere starts).1
    simp only [startsHere] at concluded
    rw [fact_about_means_the_fact, row_after_through_the_question seen] at concluded
    rw [storedIsNone]
    exact concluded
  | fromStatuses statuses =>
    have storedIsBefore := starting_on_existing_reads_the_stored_row startsHere starts
    simp only [startsHere] at concluded
    rw [before_after_means_the_rule, moved_record_reads_the_moved_row,
      ← existing_action_starts_from_moved_record startsHere,
      row_after_through_the_question seen] at concluded
    rw [storedIsBefore]
    exact concluded

end Translation
