import Witness.Tiny

/-! Dropped case: no question about first moves, so a first move can start a record that breaks the rule. -/

namespace Translation.Witness.DropFirstMoves

def makeWrong : Action := firstMoveOn "T" "make" [setStatus "On", setX 0]
def app : App := ⟨[makeWrong]⟩

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds app xIsOneRule := by
  have asked : questionsFor app xIsOneRule = some [] := rfl
  refine refuted asked (by simp) ?_
  intro holds
  have answer := holds (runOf [call "make"]) 1 0 _ rfl
  revert answer
  decide

end Translation.Witness.DropFirstMoves
#print axioms Translation.Witness.DropFirstMoves.plant_is_unsound
