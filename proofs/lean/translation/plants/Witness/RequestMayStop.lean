import Witness.Tiny

/-! Dropped case: a question that a move arrives no longer asks that a call it makes can't stop it. The move that arrives makes a call whose request takes 100 from a count of milliseconds, which holds 0, so the Rust step refuses it (`Refusal::EffectCannotApply`), the call that was waited on is over and the record waits forever. -/

namespace Translation.Witness.RequestMayStop

abbrev left : Field := ⟨"left", .int⟩

def bank : FollowOn := ⟨"bank", .call noRequest ⟨some "finish", some "finish", some "finish", some "finish"⟩, []⟩
def receipt : FollowOn :=
  ⟨"receipt", .call ⟨.int, .minusCount (.read .record left) (.literal (100 : Int))⟩ ⟨none, none, none, none⟩, []⟩
def requestWithCall : Action := firstMoveOn "T" "request" [setStatus "Waiting"] [bank]
def finish : Action := { laterMove "finish" ["Waiting"] [setStatus "Finished"] with followOns := [receipt] }
def app : App := ⟨[requestWithCall, finish]⟩
def rule : Rule := waitingLeadsToDone (some ⟨"bank", ["finish"]⟩)

def callIsAnswered : Nat → Step := runOf [call "request", .deliver 0 blankRow blankRow]

theorem nothing_happens_after_the_answer (later : Nat) (atLeast : 2 ≤ later) :
    callIsAnswered later = .idle :=
  run_of_steps_idles_after_them _ later atLeast

def armed : Queued :=
  let view := moveView blankRow blankRow blankRow
  arm view (applyEffects requestWithCall.effects view blankRow) "T" 0 bank

theorem the_answer_ends_everything : EverythingQueuedEnds app callIsAnswered :=
  everything_ends_if_the_one_follow_on_ends nothing_happens_after_the_answer (queued := armed) rfl
    ⟨rfl, by decide⟩ rfl

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds app rule := by
  have asked : questionsFor app rule = some
      [endingArrives isDone isWaiting finish,
        staysWaitingOrArrives isWaiting isDone finish,
        cannotStartWaiting isWaiting isDone finish] := rfl
  refine refuted asked ?_ ?_
  · simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
    refine ⟨?_, ?_, ?_⟩ <;>
      the_question_is_valid [finish, laterMove, setStatus, isWaiting, isDone, receipt]
  · intro holds
    obtain ⟨m, atLeast, id, later, stored, arrived⟩ :=
      holds callIsAnswered the_answer_ends_everything 1 ⟨0, _, rfl, by decide⟩
    have atOneOrAfter : (worldAt app callIsAnswered m).records = (worldAt app callIsAnswered 1).records := by
      match m, atLeast with
      | 1, _ => rfl
      | n + 2, _ =>
        rw [idling_changes_nothing nothing_happens_after_the_answer (n + 2) (by omega)]
        rfl
    rw [atOneOrAfter] at stored
    by_cases isZero : id = 0
    · subst isZero
      have sameRow : some (applyEffects requestWithCall.effects (moveView blankRow blankRow blankRow)
          blankRow) = some later := stored
      cases sameRow
      revert arrived
      decide
    · rw [one_call_makes_one_record "T" rfl isZero] at stored
      simp at stored

end Translation.Witness.RequestMayStop
#print axioms Translation.Witness.RequestMayStop.plant_is_unsound
