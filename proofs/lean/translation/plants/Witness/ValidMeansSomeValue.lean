import Witness.Tiny

/-! Wrong meaning of a question: "valid" says some assignment makes it true, not every assignment. -/

namespace Translation.Witness.ValidMeansSomeValue

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds tinyApp xIsOneRule := by
  have asked : questionsFor tinyApp xIsOneRule = some
      [keepsFact (.and (xIs 1) (.literal true)) make,
        keepsFact (.and (xIs 1) (.literal true)) wreck] := rfl
  refine refuted asked ?_ (wrecking_breaks_x_is_one _)
  simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
  exact ⟨⟨fun _ => blankRow, by decide⟩, ⟨fun _ => blankRow, by decide⟩⟩

end Translation.Witness.ValidMeansSomeValue
#print axioms Translation.Witness.ValidMeansSomeValue.plant_is_unsound
