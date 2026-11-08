import Translation.Moves

/-!
# Step rules: valid questions mean every move on the type keeps the rule

A step rule is a Default-until-Sesh-answers line on S-IR-04, so this file follows the default as
written. It says nothing of a first move, which has no record before it: that is this model's
reading.
-/

namespace Translation

/-- A step rule's questions being valid means it holds of the record before and after every move
on the type, on every run. -/
theorem step_rule_holds {app : App} {recordType : String} {holds : Expr BeforeAndAfter .bool}
    (valid : ∀ question ∈ stepRuleQuestions app recordType holds, question.Valid) :
    Rule.HoldsOnEveryRun app (.stepRule recordType holds) := by
  intro run n move view attempted onType storedRow allowed
  let world := worldAt app run n
  have sameRecords : (takeFollowOn world (run n)).records = world.records :=
    taking_a_follow_on_keeps_the_records world (run n)
  rw [allowed_view_reads_only_the_records sameRecords] at allowed
  obtain ⟨before, starts, isView, guardPasses⟩ := allowed_view_is_the_moves_view allowed
  subst isView
  rw [onType] at starts
  rw [storedRow] at starts
  have onExisting : move.action.startsOnExisting = true := by
    unfold Action.startsOnExisting
    unfold startingRow at starts
    split
    · rename_i startsHere
      rw [startsHere] at starts
      simp at starts
    · rfl
  have isAsked : keepsStepRule holds move.action ∈ stepRuleQuestions app recordType holds := by
    refine List.mem_map.mpr ⟨move.action, ?_, rfl⟩
    exact List.mem_filter.mpr
      ⟨attempted_action_is_asked_about attempted onType.symm, onExisting⟩
  have seen := allowed_move_meets_the_question move.action _ before blankRow move.input move.context
    starts guardPasses
  have recordBeforeIsMoved : recordBefore move.action = movedRecord := by
    unfold recordBefore
    unfold Action.startsOnExisting at onExisting
    split
    · rename_i startsHere
      rw [startsHere] at onExisting
      simp at onExisting
    · rfl
  have answer := valid _ isAsked (assignmentFor before blankRow move.input move.context)
  have concluded := conclusion_of_implication answer seen.allowed
  rw [before_after_means_the_rule, moved_record_reads_the_moved_row, ← recordBeforeIsMoved,
    row_after_through_the_question seen] at concluded
  exact concluded

end Translation
