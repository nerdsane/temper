import Translation.Moves

/-!
# Single-record rules: valid questions mean the rule holds, for any number of records
-/

namespace Translation

/-- One move keeps a fact, if the question about its action is valid. -/
theorem move_keeps_the_fact {fact : Expr OneRecord .bool} {action : Action}
    (valid : (keepsFact fact action).Valid) {stored : Option Row} {before : Row} (input context : Row)
    (starts : startingRow action stored = some before)
    (guardPasses : action.guard.eval (moveView before input context) = true)
    (heldBefore : stored = some before → fact.eval (oneRecordView before) = true) :
    fact.eval (oneRecordView (applyEffects action.effects (moveView before input context) before)) =
      true := by
  have seen := allowed_move_meets_the_question action stored before blankRow input context starts
    guardPasses
  have answer := valid (assignmentFor before blankRow input context)
  have assumed :
      (assumingBefore action (factAbout movedRecord fact)).eval
        (assignmentFor before blankRow input context) = true :=
    assumption_is_met starts fun storedIsBefore => by
      rw [fact_about_means_the_fact, moved_record_reads_the_moved_row]
      exact heldBefore storedIsBefore
  have concluded := conclusion_of_implication answer (both_parts_of_conjunction assumed seen.allowed)
  rw [fact_about_means_the_fact, row_after_through_the_question seen] at concluded
  exact concluded

/-- If every action on a record type keeps a fact, the fact holds of every record of that type at
every point of every run, however many records the run makes. -/
theorem fact_holds_on_every_run {app : App} {recordType : String} {fact : Expr OneRecord .bool}
    (valid : ∀ action ∈ actionsOn app recordType, (keepsFact fact action).Valid)
    (run : Nat → Step) (n id : Nat) (row : Row)
    (stored : (worldAt app run n).records recordType id = some row) :
    fact.eval (oneRecordView row) = true := by
  induction n generalizing id row with
  | zero => simp [worldAt, World.empty] at stored
  | succ n ih =>
    simp only [worldAt] at stored
    rcases step_writes_at_most_one_row app (worldAt app run n) (run n) with
      same | ⟨move, view, attempted, allowed, written⟩
    · rw [same] at stored
      exact ih id row stored
    · rw [written] at stored
      by_cases here : recordType = move.action.recordType ∧ id = move.target
      · obtain ⟨sameType, sameId⟩ := here
        subst sameId
        rw [sameType, writing_a_row_reads_back] at stored
        obtain ⟨before, starts, isView, guardPasses⟩ := allowed_view_is_the_moves_view allowed
        subst isView
        simp only [Option.some.injEq] at stored
        subst stored
        exact move_keeps_the_fact (valid _ (attempted_action_is_asked_about attempted sameType))
          move.input move.context starts guardPasses fun storedIsBefore =>
            ih move.target before (by rw [sameType]; exact storedIsBefore)
      · rw [writing_a_row_leaves_the_others _ _ _ _ _ _ here] at stored
        exact ih id row stored

/-- Questions about each action, as a list, are the same as each action's question. -/
theorem every_action_is_asked {app : App} {recordType : String} {holds helper : Expr OneRecord .bool}
    (valid : ∀ question ∈ singleRecordQuestions app recordType holds helper, question.Valid) :
    ∀ action ∈ actionsOn app recordType, (keepsFact (.and holds helper) action).Valid :=
  fun action isAsked => valid _ (List.mem_map.mpr ⟨action, isAsked, rfl⟩)

/-- A single-record rule's questions being valid means the rule holds on every run. The helper
fact is proved along with the rule, so the rule's claim carries no assumption. -/
theorem single_record_rule_holds {app : App} {recordType : String}
    {holds helper : Expr OneRecord .bool}
    (valid : ∀ question ∈ singleRecordQuestions app recordType holds helper, question.Valid) :
    Rule.HoldsOnEveryRun app (.singleRecord recordType holds helper) := by
  intro run n id row stored
  have both := fact_holds_on_every_run (every_action_is_asked valid) run n id row stored
  simp only [Expr.eval, Bool.and_eq_true] at both
  exact both.1

end Translation
