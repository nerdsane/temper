import Translation.SingleRecord

/-!
# Cross-record rules: valid questions mean the rule holds of any two records

The other record in a question is free variables, so a valid question covers every other record at
once. That is what "for any number of records" comes to. A move writes one record, so two
different records never change together. Entity groups, where one move does change several, are
not in this model yet.
-/

namespace Translation

/-- The moved record is the left one: the rule holds after the move for this right record. -/
theorem move_on_the_left_keeps_the_rule {holds : Expr TwoRecords .bool}
    {rightHelper : Expr OneRecord .bool} {action : Action}
    (valid : (keepsPairOnLeft holds rightHelper action).Valid)
    {stored : Option Row} {before right : Row} (input context : Row)
    (starts : startingRow action stored = some before)
    (guardPasses : action.guard.eval (moveView before input context) = true)
    (helperHolds : rightHelper.eval (oneRecordView right) = true)
    (heldBefore : stored = some before → holds.eval (twoRecordsView before right) = true) :
    holds.eval (twoRecordsView
      (applyEffects action.effects (moveView before input context) before) right) = true := by
  have seen := allowed_move_meets_the_question action stored before right input context starts
    guardPasses
  have answer := valid (assignmentFor before right input context)
  have assumed :
      (assumingBefore action (holds.toTerm (pairReads movedRecord otherRecord))).eval
        (assignmentFor before right input context) = true :=
    assumption_is_met starts fun storedIsBefore => by
      rw [pair_means_the_rule, moved_record_reads_the_moved_row, other_record_reads_the_other_row]
      exact heldBefore storedIsBefore
  have helperOverTerms :
      (factAbout otherRecord rightHelper).eval (assignmentFor before right input context) = true := by
    rw [fact_about_means_the_fact, other_record_reads_the_other_row]
    exact helperHolds
  have concluded := conclusion_of_implication answer
    (both_parts_of_conjunction (both_parts_of_conjunction assumed helperOverTerms) seen.allowed)
  rw [pair_means_the_rule, row_after_through_the_question seen,
    other_record_reads_the_other_row] at concluded
  exact concluded

/-- The moved record is the right one: the rule holds after the move for this left record. -/
theorem move_on_the_right_keeps_the_rule {holds : Expr TwoRecords .bool}
    {leftHelper : Expr OneRecord .bool} {action : Action}
    (valid : (keepsPairOnRight holds leftHelper action).Valid)
    {stored : Option Row} {before left : Row} (input context : Row)
    (starts : startingRow action stored = some before)
    (guardPasses : action.guard.eval (moveView before input context) = true)
    (helperHolds : leftHelper.eval (oneRecordView left) = true)
    (heldBefore : stored = some before → holds.eval (twoRecordsView left before) = true) :
    holds.eval (twoRecordsView left
      (applyEffects action.effects (moveView before input context) before)) = true := by
  have seen := allowed_move_meets_the_question action stored before left input context starts
    guardPasses
  have answer := valid (assignmentFor before left input context)
  have assumed :
      (assumingBefore action (holds.toTerm (pairReads otherRecord movedRecord))).eval
        (assignmentFor before left input context) = true :=
    assumption_is_met starts fun storedIsBefore => by
      rw [pair_means_the_rule, moved_record_reads_the_moved_row, other_record_reads_the_other_row]
      exact heldBefore storedIsBefore
  have helperOverTerms :
      (factAbout otherRecord leftHelper).eval (assignmentFor before left input context) = true := by
    rw [fact_about_means_the_fact, other_record_reads_the_other_row]
    exact helperHolds
  have concluded := conclusion_of_implication answer
    (both_parts_of_conjunction (both_parts_of_conjunction assumed helperOverTerms) seen.allowed)
  rw [pair_means_the_rule, row_after_through_the_question seen,
    other_record_reads_the_other_row] at concluded
  exact concluded

/-- A helper fact's questions being valid means the helper holds on every run. -/
theorem helper_holds_on_every_run {app : App} {recordType : String}
    {helper : Expr OneRecord .bool}
    (valid : ∀ question ∈ singleRecordQuestions app recordType helper nothingMore, question.Valid)
    (run : Nat → Step) (n id : Nat) (row : Row)
    (stored : (worldAt app run n).records recordType id = some row) :
    helper.eval (oneRecordView row) = true :=
  single_record_rule_holds valid run n id row stored

/-- A cross-record rule's questions being valid means it holds of every two different records at
every point of every run, however many records the run makes. -/
theorem cross_record_rule_holds {app : App} {leftType rightType : String}
    {holds : Expr TwoRecords .bool} {leftHelper rightHelper : Expr OneRecord .bool}
    (valid : ∀ question ∈ crossRecordQuestions app leftType rightType holds leftHelper rightHelper,
      question.Valid) :
    Rule.HoldsOnEveryRun app (.crossRecord leftType rightType holds leftHelper rightHelper) := by
  have leftHelperValid : ∀ question ∈ singleRecordQuestions app leftType leftHelper nothingMore,
      question.Valid := fun question isAsked => valid question (by
    simp only [crossRecordQuestions, List.mem_append]
    exact Or.inl (Or.inl (Or.inl isAsked)))
  have rightHelperValid : ∀ question ∈ singleRecordQuestions app rightType rightHelper nothingMore,
      question.Valid := fun question isAsked => valid question (by
    simp only [crossRecordQuestions, List.mem_append]
    exact Or.inl (Or.inl (Or.inr isAsked)))
  have leftValid : ∀ action ∈ actionsOn app leftType,
      (keepsPairOnLeft holds rightHelper action).Valid := fun action isAsked => valid _ (by
    simp only [crossRecordQuestions, List.mem_append]
    exact Or.inl (Or.inr (List.mem_map.mpr ⟨action, isAsked, rfl⟩)))
  have rightValid : ∀ action ∈ actionsOn app rightType,
      (keepsPairOnRight holds leftHelper action).Valid := fun action isAsked => valid _ (by
    simp only [crossRecordQuestions, List.mem_append]
    exact Or.inr (List.mem_map.mpr ⟨action, isAsked, rfl⟩))
  intro run n
  induction n with
  | zero =>
    intro leftId rightId left right storedLeft
    simp [worldAt, World.empty] at storedLeft
  | succ n ih =>
    intro leftId rightId left right storedLeft storedRight different
    simp only [worldAt] at storedLeft storedRight
    rcases step_writes_at_most_one_row app (worldAt app run n) (run n) with
      same | ⟨move, view, attempted, allowed, written⟩
    · rw [same] at storedLeft storedRight
      exact ih leftId rightId left right storedLeft storedRight different
    · rw [written] at storedLeft storedRight
      obtain ⟨before, starts, isView, guardPasses⟩ := allowed_view_is_the_moves_view allowed
      subst isView
      by_cases onLeft : leftType = move.action.recordType ∧ leftId = move.target
      · have notOnRight : ¬(rightType = move.action.recordType ∧ rightId = move.target) := by
          rintro ⟨sameType, sameId⟩
          exact different ⟨onLeft.1.trans sameType.symm, onLeft.2.trans sameId.symm⟩
        rw [writing_a_row_leaves_the_others _ _ _ _ _ _ notOnRight] at storedRight
        obtain ⟨sameType, sameId⟩ := onLeft
        subst sameId
        rw [sameType, writing_a_row_reads_back] at storedLeft
        simp only [Option.some.injEq] at storedLeft
        subst storedLeft
        exact move_on_the_left_keeps_the_rule
          (leftValid _ (attempted_action_is_asked_about attempted sameType))
          move.input move.context starts guardPasses
          (helper_holds_on_every_run rightHelperValid run n rightId right storedRight)
          fun storedIsBefore =>
            ih move.target rightId before right (by rw [sameType]; exact storedIsBefore) storedRight
              different
      · rw [writing_a_row_leaves_the_others _ _ _ _ _ _ onLeft] at storedLeft
        by_cases onRight : rightType = move.action.recordType ∧ rightId = move.target
        · obtain ⟨sameType, sameId⟩ := onRight
          subst sameId
          rw [sameType, writing_a_row_reads_back] at storedRight
          simp only [Option.some.injEq] at storedRight
          subst storedRight
          exact move_on_the_right_keeps_the_rule
            (rightValid _ (attempted_action_is_asked_about attempted sameType))
            move.input move.context starts guardPasses
            (helper_holds_on_every_run leftHelperValid run n leftId left storedLeft)
            fun storedIsBefore =>
              ih leftId move.target left before storedLeft (by rw [sameType]; exact storedIsBefore)
                different
        · rw [writing_a_row_leaves_the_others _ _ _ _ _ _ onRight] at storedRight
          exact ih leftId rightId left right storedLeft storedRight different

/-- A finding, not part of the main theorem: since no actor reads another, the questions for one
side are already enough, given the other side's helper fact. The moved record's first move must
suit every other record that meets the helper, whichever comes first. So a translation that asked
only about the left side would still be sound. `crossRecordQuestions` asks both, as "every move
kind preserves the rule" says, and because entity groups will need both. -/
theorem left_side_questions_are_enough {app : App} {leftType : String}
    {holds : Expr TwoRecords .bool} {rightHelper : Expr OneRecord .bool}
    (leftValid : ∀ action ∈ actionsOn app leftType,
      (keepsPairOnLeft holds rightHelper action).Valid)
    (right : Row) (helperHolds : rightHelper.eval (oneRecordView right) = true)
    (run : Nat → Step) (n leftId : Nat) (left : Row)
    (stored : (worldAt app run n).records leftType leftId = some left) :
    holds.eval (twoRecordsView left right) = true := by
  induction n generalizing leftId left with
  | zero => simp [worldAt, World.empty] at stored
  | succ n ih =>
    simp only [worldAt] at stored
    rcases step_writes_at_most_one_row app (worldAt app run n) (run n) with
      same | ⟨move, view, attempted, allowed, written⟩
    · rw [same] at stored
      exact ih leftId left stored
    · rw [written] at stored
      by_cases here : leftType = move.action.recordType ∧ leftId = move.target
      · obtain ⟨sameType, sameId⟩ := here
        subst sameId
        rw [sameType, writing_a_row_reads_back] at stored
        obtain ⟨before, starts, isView, guardPasses⟩ := allowed_view_is_the_moves_view allowed
        subst isView
        simp only [Option.some.injEq] at stored
        subst stored
        exact move_on_the_left_keeps_the_rule
          (leftValid _ (attempted_action_is_asked_about attempted sameType))
          move.input move.context starts guardPasses helperHolds
          fun storedIsBefore => ih move.target before (by rw [sameType]; exact storedIsBefore)
      · rw [writing_a_row_leaves_the_others _ _ _ _ _ _ here] at stored
        exact ih leftId left stored

end Translation
