import Witness.Tiny

/-! Weaker question: the step over terms leaves the record as it was, so no action can ever break a rule. -/

namespace Translation.Witness.IgnoresEffects

def rule : Rule := .singleRecord "T" (xIs 0) (.literal true)

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds tinyApp rule := by
  have asked : questionsFor tinyApp rule = some
      [keepsFact (.and (xIs 0) (.literal true)) make,
        keepsFact (.and (xIs 0) (.literal true)) wreck] := rfl
  refine refuted asked ?_ ?_
  · simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
    refine ⟨?_, ?_⟩ <;> the_question_is_valid [make, wreck, firstMoveOn, laterMove, xIs]
  · intro holds
    have answer := holds (runOf [call "make"]) 1 0 _ rfl
    revert answer
    decide

end Translation.Witness.IgnoresEffects
#print axioms Translation.Witness.IgnoresEffects.plant_is_unsound
