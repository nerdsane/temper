import Witness.Tiny

/-! Dropped case: a cross-record rule asks nothing about first moves, so two new records can break it at once. -/

namespace Translation.Witness.CrossDropsFirstMoves

def makeLeft : Action := firstMoveOn "L" "makeLeft" [setX 1]
def makeRight : Action := firstMoveOn "R" "makeRight" [setX 0]
def app : App := ⟨[makeLeft, makeRight]⟩
def leftAtMostRight : Expr TwoRecords .bool := .atMost (.read .left x) (.read .right x)
def rule : Rule := .crossRecord "L" "R" leftAtMostRight (.literal true) (.literal true)

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds app rule := by
  have asked : questionsFor app rule = some
      [keepsFact (.and (.literal true) nothingMore) makeLeft,
        keepsFact (.and (.literal true) nothingMore) makeRight] := rfl
  refine refuted asked ?_ ?_
  · simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
    refine ⟨?_, ?_⟩ <;> the_question_is_valid [makeLeft, makeRight, firstMoveOn]
  · intro holds
    have answer := holds (runOf [call "makeLeft", call "makeRight"]) 2 0 0 _ _ rfl rfl (by simp)
    revert answer
    decide

end Translation.Witness.CrossDropsFirstMoves
#print axioms Translation.Witness.CrossDropsFirstMoves.plant_is_unsound
