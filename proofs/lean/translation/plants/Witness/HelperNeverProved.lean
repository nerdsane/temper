import Witness.Tiny

/-! An added assumption (S-VERIFY-03): a helper fact is assumed and never proved, so a false helper proves anything. -/

namespace Translation.Witness.HelperNeverProved

def falseHelper : Expr OneRecord .bool := .literal false

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds tinyApp (xIsOneRule falseHelper) := by
  have asked : questionsFor tinyApp (xIsOneRule falseHelper) = some
      (singleRecordQuestions tinyApp "T" (xIs 1) falseHelper) := rfl
  refine refuted asked ?_ (wrecking_breaks_x_is_one _)
  have listed : actionsOn tinyApp "T" = [make, wreck] := rfl
  simp only [singleRecordQuestions, listed, List.map_cons, List.map_nil, List.mem_cons,
    List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
  refine ⟨?_, ?_⟩ <;> the_question_is_valid [make, wreck, firstMoveOn, laterMove, setStatus, setX,
    xIs, falseHelper]

end Translation.Witness.HelperNeverProved
#print axioms Translation.Witness.HelperNeverProved.plant_is_unsound
