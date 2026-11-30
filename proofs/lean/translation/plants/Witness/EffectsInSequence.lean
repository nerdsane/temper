import Witness.Tiny

/-! v1's bug (S-IR-04's plant): the question reads effects in order, so a swap asks about `y := y` while the step does `y := x`. -/

namespace Translation.Witness.EffectsInSequence

def start : Action := firstMoveOn "T" "make" [setStatus "On", setX 0, setY 1]
def swap : Action :=
  laterMove "swap" ["On"] [⟨x, .read .record y⟩, ⟨y, .read .record x⟩]
def app : App := ⟨[start, swap]⟩
def rule : Rule := .singleRecord "T" (yIs 1) (.literal true)

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds app rule := by
  have asked : questionsFor app rule = some
      [keepsFact (.and (yIs 1) (.literal true)) start,
        keepsFact (.and (yIs 1) (.literal true)) swap] := rfl
  refine refuted asked ?_ ?_
  · simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
    refine ⟨?_, ?_⟩ <;>
      the_question_is_valid [start, swap, firstMoveOn, laterMove, setStatus, setX, setY, yIs]
  · intro holds
    have answer := holds (runOf [call "make", call "swap"]) 2 0 _ rfl
    revert answer
    decide

end Translation.Witness.EffectsInSequence
#print axioms Translation.Witness.EffectsInSequence.plant_is_unsound
