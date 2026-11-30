import Witness.Tiny

/-! Dropped case: of a call's outcomes, only one is asked about (S-VERIFY-03: a rule must hold on each path). This call declares a path for `failed` and none for the rest, so an unknown end moves nothing and the record waits forever. -/

namespace Translation.Witness.LivenessAsksOnePath

def bank : FollowOn := ⟨"bank", .call noRequest ⟨some "finish", some "finish", none, none⟩, []⟩
def requestWithCall : Action := firstMoveOn "T" "request" [setStatus "Waiting"] [bank]
def finish : Action := laterMove "finish" ["Waiting"] [setStatus "Finished"]
def app : App := ⟨[requestWithCall, finish]⟩
def rule : Rule := waitingLeadsToDone (some ⟨"bank", ["finish"]⟩)

def callEndsUnknown : Nat → Step := runOf [call "request", .giveUp 0 .unknown blankRow blankRow]

theorem nothing_happens_after_the_end (later : Nat) (atLeast : 2 ≤ later) :
    callEndsUnknown later = .idle :=
  run_of_steps_idles_after_them _ later atLeast

def armed : Queued :=
  let view := moveView blankRow blankRow blankRow
  arm view (applyEffects requestWithCall.effects view blankRow) "T" 0 bank

theorem the_end_ends_everything : EverythingQueuedEnds app callEndsUnknown :=
  everything_ends_if_the_one_follow_on_ends nothing_happens_after_the_end (queued := armed) rfl
    ⟨rfl, by decide⟩ rfl

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds app rule := by
  have asked : questionsFor app rule = some
      [endingArrives isDone isWaiting finish,
        staysWaitingOrArrives isWaiting isDone finish,
        cannotStartWaiting isWaiting isDone finish] := rfl
  refine refuted asked ?_ ?_
  · simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
    refine ⟨?_, ?_, ?_⟩ <;>
      the_question_is_valid [finish, laterMove, setStatus, isWaiting, isDone]
  · intro holds
    obtain ⟨m, atLeast, id, later, stored, arrived⟩ :=
      holds callEndsUnknown the_end_ends_everything 1 ⟨0, _, rfl, by decide⟩
    have atOneOrAfter : (worldAt app callEndsUnknown m).records = (worldAt app callEndsUnknown 1).records := by
      match m, atLeast with
      | 1, _ => rfl
      | n + 2, _ =>
        rw [idling_changes_nothing nothing_happens_after_the_end (n + 2) (by omega)]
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

end Translation.Witness.LivenessAsksOnePath
#print axioms Translation.Witness.LivenessAsksOnePath.plant_is_unsound
