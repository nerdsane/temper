import Witness.Tiny

/-! Dropped case: the translation forgets the last action on a type, and that action breaks the rule. -/

namespace Translation.Witness.DropAnAction

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds tinyApp (xIsOneRule) := by
  have asked : questionsFor tinyApp xIsOneRule = some [keepsFact (.and (xIs 1) (.literal true)) make] := rfl
  refine refuted asked ?_ (wrecking_breaks_x_is_one _)
  simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq]
  the_question_is_valid [make, firstMoveOn, setStatus, setX, xIs]

end Translation.Witness.DropAnAction
#print axioms Translation.Witness.DropAnAction.plant_is_unsound
