import Witness.Tiny

/-! The question starts a first move from blank values and the step from the declared initial ones, so a
question is about a different record than the run makes. -/

namespace Translation.Witness.QuestionIgnoresInitialValues

/-- The type declares that `x` starts at 7. -/
def xStartsAtSeven : Row := fun field => if same : x = field then same ▸ (7 : Int) else blankRow field

/-- A first move that leaves `x` unset. -/
def makeAtSeven : Action := ⟨"make", "T", .firstMove xStartsAtSeven, .literal true, [setStatus "On"], []⟩
def app : App := ⟨[makeAtSeven]⟩
def rule : Rule := .singleRecord "T" (xIs 0) (.literal true)

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds app rule := by
  have asked : questionsFor app rule = some [keepsFact (.and (xIs 0) (.literal true)) makeAtSeven] := rfl
  refine refuted asked ?_ ?_
  · simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq]
    the_question_is_valid [makeAtSeven, setStatus, xIs]
  · intro holds
    have answer := holds (runOf [call "make"]) 1 0 _ rfl
    revert answer
    decide

end Translation.Witness.QuestionIgnoresInitialValues
#print axioms Translation.Witness.QuestionIgnoresInitialValues.plant_is_unsound
