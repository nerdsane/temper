import Witness.Tiny

/-! The step differs from the question: the source statuses are asked about in the question and not checked in the step. -/

namespace Translation.Witness.StepSkipsSourceStatuses

def fromOff : Action := laterMove "fromOff" ["Off"] [setStatus "Off"]
def app : App := ⟨[make, fromOff]⟩
def isOn : Expr OneRecord .bool := .equal (.read .record statusField) (.literal "On")
def rule : Rule := .singleRecord "T" isOn (.literal true)

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds app rule := by
  have asked : questionsFor app rule = some
      [keepsFact (.and isOn (.literal true)) make,
        keepsFact (.and isOn (.literal true)) fromOff] := rfl
  refine refuted asked ?_ ?_
  · simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
    refine ⟨?_, ?_⟩ <;>
      the_question_is_valid [make, fromOff, firstMoveOn, laterMove, setStatus, setX, isOn]
  · intro holds
    have answer := holds (runOf [call "make", call "fromOff"]) 2 0 _ rfl
    revert answer
    decide

end Translation.Witness.StepSkipsSourceStatuses
#print axioms Translation.Witness.StepSkipsSourceStatuses.plant_is_unsound
