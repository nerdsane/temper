import Witness.Tiny

/-! The rule is about whole tables, and it is taken as being about one record (`RuleForm::Liveness` names no record). "Some record waits leads to every record being done" gets the questions of "a waiting record gets done". Those are valid here, and a record that was never asked anything keeps the rule from ever being answered. -/

namespace Translation.Witness.LivenessReadsEveryRecordAsOne

def isFinished : Expr OneRecord .bool := .equal (.read .record statusField) (.literal "Finished")

def bank : FollowOn :=
  ⟨"bank", .call noRequest ⟨some "finish", some "finish", some "finish", some "finish"⟩, []⟩
def requestWithCall : Action := firstMoveOn "T" "request" [setStatus "Waiting"] [bank]
def finish : Action := laterMove "finish" ["Waiting"] [setStatus "Finished"]
def other : Action := firstMoveOn "T" "other" [setStatus "Other"]
def app : App := ⟨[requestWithCall, other, finish]⟩
def rule : Rule :=
  .liveness (.someRecord "T" isWaiting) (.everyRecord "T" isFinished) (some ⟨"bank", ["finish"]⟩)

/-- Record 1 is another kind of record, and record 0 waits and is answered. -/
def theRun : Nat → Step :=
  runOf [.call "other" 1 blankRow blankRow, call "request", .deliver 0 blankRow blankRow]

theorem nothing_happens_at_the_end (later : Nat) (atLeast : 3 ≤ later) : theRun later = .idle :=
  run_of_steps_idles_after_them _ later atLeast

theorem the_records_stay_after_the_first (m : Nat) (atLeast : 1 ≤ m) :
    (worldAt app theRun m).records "T" 1 = some (applyEffects other.effects
      (moveView blankRow blankRow blankRow) blankRow) := by
  match m, atLeast with
  | 1, _ => rfl
  | 2, _ => rfl
  | 3, _ => rfl
  | n + 4, _ =>
    rw [idling_changes_nothing nothing_happens_at_the_end (n + 4) (by omega)]
    rfl

def queuedCall : Queued :=
  let view := moveView blankRow blankRow blankRow
  arm view (applyEffects requestWithCall.effects view blankRow) "T" 0 bank

theorem the_call_ends : EverythingQueuedEnds app theRun := by
  intro n queued isQueued
  match n, isQueued with
  | 0, isQueued => simp [worldAt, World.empty] at isQueued
  | 1, isQueued =>
    have empty : (worldAt app theRun 1).pending = [] := rfl
    rw [empty] at isQueued
    simp at isQueued
  | 2, isQueued =>
    have sameRow : (worldAt app theRun 2).pending = [queuedCall] := rfl
    rw [sameRow] at isQueued
    have isTheOne : queued = queuedCall := by simpa using isQueued
    subst isTheOne
    exact ⟨2, Nat.le_refl 2, .inl ⟨rfl, rfl⟩⟩
  | n + 3, isQueued =>
    rw [idling_changes_nothing nothing_happens_at_the_end (n + 3) (by omega)] at isQueued
    have empty : (worldAt app theRun 3).pending = [] := rfl
    rw [empty] at isQueued
    simp at isQueued

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds app rule := by
  have asked : questionsFor app rule = some
      [endingArrives isFinished isWaiting finish,
        cannotStartWaiting isWaiting isFinished other,
        staysWaitingOrArrives isWaiting isFinished finish,
        cannotStartWaiting isWaiting isFinished finish] := rfl
  refine refuted asked ?_ ?_
  · simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
    refine ⟨?_, ?_, ?_, ?_⟩ <;>
      the_question_is_valid [finish, other, firstMoveOn, laterMove, setStatus, isWaiting, isFinished]
  · intro holds
    obtain ⟨m, atLeast, everyOne⟩ :=
      holds theRun the_call_ends 2 ⟨0, _, rfl, by decide⟩
    have answer := everyOne 1 _ (the_records_stay_after_the_first m (by omega))
    revert answer
    decide

end Translation.Witness.LivenessReadsEveryRecordAsOne
#print axioms Translation.Witness.LivenessReadsEveryRecordAsOne.plant_is_unsound
