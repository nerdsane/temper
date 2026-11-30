import Witness.Tiny

/-! The step differs from the question: the guard is asked about in the question and not checked in the step. -/

namespace Translation.Witness.StepSkipsTheGuard

def forbidden : Action := laterMove "forbidden" ["On"] [setX 0] (.literal false)
def app : App := ⟨[make, forbidden]⟩

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds app xIsOneRule := by
  have asked : questionsFor app xIsOneRule = some
      [keepsFact (.and (xIs 1) (.literal true)) make,
        keepsFact (.and (xIs 1) (.literal true)) forbidden] := rfl
  refine refuted asked ?_ ?_
  · simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
    refine ⟨?_, ?_⟩ <;>
      the_question_is_valid [make, forbidden, firstMoveOn, laterMove, setStatus, setX, xIs]
  · intro holds
    have answer := holds (runOf [call "make", call "forbidden"]) 2 0 _ rfl
    revert answer
    decide

end Translation.Witness.StepSkipsTheGuard
#print axioms Translation.Witness.StepSkipsTheGuard.plant_is_unsound
