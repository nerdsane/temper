import Witness.Tiny

/-! Before and after swapped in the question: it asks of the record after what the rule says before. -/

namespace Translation.Witness.StepSwapsBeforeAndAfter

/-- Only says something when read the right way round: `wreck` writes 0 onto a record that held 1. -/
def xWasZero : Expr BeforeAndAfter .bool := .equal (.read .before x) (.literal (0 : Int))
def rule : Rule := .stepRule "T" xWasZero (.literal true)

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds tinyApp rule := by
  have asked : questionsFor tinyApp rule = some
      [keepsStepRule xWasZero (.literal true) make, keepsStepRule xWasZero (.literal true) wreck] := rfl
  refine refuted asked ?_ ?_
  · simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
    refine ⟨?_, ?_⟩ <;>
      the_question_is_valid [make, wreck, firstMoveOn, laterMove, setStatus, setX, xWasZero]
  · intro holds
    have answer := holds (runOf [call "make", call "wreck"]) 1 ⟨wreck, 0, blankRow, blankRow⟩
      (moveView (applyEffects make.effects (moveView blankRow blankRow blankRow) blankRow) blankRow
        blankRow) rfl rfl rfl
    revert answer
    decide

end Translation.Witness.StepSwapsBeforeAndAfter
#print axioms Translation.Witness.StepSwapsBeforeAndAfter.plant_is_unsound
