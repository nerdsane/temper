import Witness.Tiny

/-! Dropped case: no question about first moves, so a first move can make a record the rule forbids. -/

namespace Translation.Witness.StepSkipsFirstMoves

def makeNegative : Action := firstMoveOn "T" "make" [setStatus "On", setX (-1)]
def app : App := ⟨[makeNegative]⟩
def xIsPositive : Expr OneRecord .bool := .lessThan (.literal (0 : Int)) (.read .record x)
def rule : Rule := .stepRule "T" (.literal true) xIsPositive

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds app rule := by
  have asked : questionsFor app rule = some [] := rfl
  refine refuted asked (by simp) ?_
  intro holds
  have answer := holds (runOf [call "make"]) 0 ⟨makeNegative, 0, blankRow, blankRow⟩
    (moveView blankRow blankRow blankRow) rfl rfl rfl
  revert answer
  decide

end Translation.Witness.StepSkipsFirstMoves
#print axioms Translation.Witness.StepSkipsFirstMoves.plant_is_unsound
