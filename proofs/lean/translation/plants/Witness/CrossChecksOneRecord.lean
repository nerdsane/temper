import Witness.Tiny

/-! A cross-record rule checked on one record: the question compares the moved record with itself, so it can never fail, and two records break the rule. -/

namespace Translation.Witness.CrossChecksOneRecord

def makeFromInput : Action := firstMoveOn "T" "make" [⟨x, .read .input x⟩]
def app : App := ⟨[makeFromInput]⟩
def allTheSame : Expr TwoRecords .bool := .equal (.read .left x) (.read .right x)
def rule : Rule := .crossRecord "T" "T" allTheSame (.literal true) (.literal true)

def inputWithX (value : Int) : Row := fun field =>
  if same : x = field then same ▸ value else blankRow field

def twoDifferentRecords : Nat → Step :=
  runOf [.call "make" 0 (inputWithX 1) blankRow, .call "make" 1 (inputWithX 2) blankRow]

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds app rule := by
  have asked : questionsFor app rule = some
      [keepsFact (.and (.literal true) nothingMore) makeFromInput,
        keepsFact (.and (.literal true) nothingMore) makeFromInput,
        keepsPairOnLeft allTheSame (.literal true) makeFromInput,
        keepsPairOnRight allTheSame (.literal true) makeFromInput] := rfl
  refine refuted asked ?_ ?_
  · simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
    refine ⟨?_, ?_, ?_, ?_⟩ <;> the_question_is_valid [makeFromInput, firstMoveOn, allTheSame]
  · intro holds
    have answer := holds twoDifferentRecords 2 0 1 _ _ rfl rfl (by simp)
    revert answer
    decide

end Translation.Witness.CrossChecksOneRecord
#print axioms Translation.Witness.CrossChecksOneRecord.plant_is_unsound
