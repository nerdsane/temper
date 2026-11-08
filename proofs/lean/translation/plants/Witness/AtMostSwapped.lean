import Witness.Tiny

/-! Wrong version of a rule: `x ≤ 1` is translated as `x ≥ 1` (S-VERIFY-05: one operation differs). -/

namespace Translation.Witness.AtMostSwapped

def raise : Action := laterMove "raise" ["On"] [setX 5]
def app : App := ⟨[make, raise]⟩
def xAtMostOne : Expr OneRecord .bool := .atMost (.read .record x) (.literal (1 : Int))
def rule : Rule := .singleRecord "T" xAtMostOne (.literal true)

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds app rule := by
  have asked : questionsFor app rule = some
      [keepsFact (.and xAtMostOne (.literal true)) make,
        keepsFact (.and xAtMostOne (.literal true)) raise] := rfl
  refine refuted asked ?_ ?_
  · simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
    refine ⟨?_, ?_⟩ <;>
      the_question_is_valid [make, raise, firstMoveOn, laterMove, setStatus, setX, xAtMostOne]
  · intro holds
    have answer := holds (runOf [call "make", call "raise"]) 2 0 _ rfl
    revert answer
    decide

end Translation.Witness.AtMostSwapped
#print axioms Translation.Witness.AtMostSwapped.plant_is_unsound
