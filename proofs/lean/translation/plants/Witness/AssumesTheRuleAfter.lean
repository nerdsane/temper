import Witness.Tiny

/-! An added assumption (S-VERIFY-03): the question assumes what it should conclude, so it is always valid. -/

namespace Translation.Witness.AssumesTheRuleAfter

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds tinyApp xIsOneRule := by
  have asked : questionsFor tinyApp xIsOneRule = some
      [keepsFact (.and (xIs 1) (.literal true)) make,
        keepsFact (.and (xIs 1) (.literal true)) wreck] := rfl
  refine refuted asked ?_ (wrecking_breaks_x_is_one _)
  simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
  refine ⟨?_, ?_⟩ <;> (intro values; simp [keepsFact, Term.eval]; grind)

end Translation.Witness.AssumesTheRuleAfter
#print axioms Translation.Witness.AssumesTheRuleAfter.plant_is_unsound
