import Witness.Tiny

/-! Wrong version of a rule: `and` is translated as `or`, so the question is weaker than the rule. -/

namespace Translation.Witness.AndBecomesOr

def start : Action := firstMoveOn "T" "make" [setStatus "On", setX 1, setY 1]
def lower : Action := laterMove "lower" ["On"] [setX 0, setY 1]
def app : App := ⟨[start, lower]⟩
def rule : Rule := .singleRecord "T" (.and (xIs 1) (yIs 1)) (.literal true)

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds app rule := by
  have asked : questionsFor app rule = some
      [keepsFact (.and (.and (xIs 1) (yIs 1)) (.literal true)) start,
        keepsFact (.and (.and (xIs 1) (yIs 1)) (.literal true)) lower] := rfl
  refine refuted asked ?_ ?_
  · simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
    refine ⟨?_, ?_⟩ <;> the_question_is_valid [start, lower, firstMoveOn, laterMove, xIs, yIs]
  · intro holds
    have answer := holds (runOf [call "make", call "lower"]) 2 0 _ rfl
    revert answer
    decide

end Translation.Witness.AndBecomesOr
#print axioms Translation.Witness.AndBecomesOr.plant_is_unsound
