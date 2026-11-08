import Witness.Tiny

/-! Dropped case: a follow-on's ends other than its delivery are not asked about (S-VERIFY-03: a rule must hold on each path). The timer gives up, which writes no record, and the record waits forever. -/

namespace Translation.Witness.LivenessDropsGiveUp

def timer : FollowOn := ⟨"timer", .timer "expire" (.literal (0 : Int)), []⟩
def requestWithTimer : Action := firstMoveOn "T" "request" [setStatus "Waiting"] [timer]
def expire : Action := laterMove "expire" ["Waiting"] [setStatus "Expired"]
def app : App := ⟨[requestWithTimer, expire]⟩
def rule : Rule := waitingLeadsToDone (some ⟨"timer", ["expire"]⟩)

def timerGivesUp : Nat → Step := runOf [call "request", .giveUp 0 .unknown blankRow blankRow]

theorem nothing_happens_after_the_give_up (later : Nat) (atLeast : 2 ≤ later) :
    timerGivesUp later = .idle :=
  run_of_steps_idles_after_them _ later atLeast

def armed : Queued :=
  let view := moveView blankRow blankRow blankRow
  arm view (applyEffects requestWithTimer.effects view blankRow) "T" 0 timer

theorem giving_up_ends_everything : EverythingQueuedEnds app timerGivesUp :=
  everything_ends_if_the_one_follow_on_ends nothing_happens_after_the_give_up (queued := armed) rfl
    ⟨rfl, by decide⟩ rfl

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds app rule := by
  have asked : questionsFor app rule = some
      [endingArrives isDone isWaiting expire,
        staysWaitingOrArrives isWaiting isDone expire,
        cannotStartWaiting isWaiting isDone expire] := rfl
  refine refuted asked ?_ ?_
  · simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
    refine ⟨?_, ?_, ?_⟩ <;>
      the_question_is_valid [expire, laterMove, setStatus, isWaiting, isDone]
  · intro holds
    obtain ⟨m, atLeast, id, later, stored, arrived⟩ :=
      holds timerGivesUp giving_up_ends_everything 1 ⟨0, _, rfl, by decide⟩
    have atOneOrAfter : (worldAt app timerGivesUp m).records = (worldAt app timerGivesUp 1).records := by
      match m, atLeast with
      | 1, _ => rfl
      | n + 2, _ =>
        rw [idling_changes_nothing nothing_happens_after_the_give_up (n + 2) (by omega)]
        rfl
    rw [atOneOrAfter] at stored
    by_cases isZero : id = 0
    · subst isZero
      have sameRow : some (applyEffects requestWithTimer.effects (moveView blankRow blankRow blankRow)
          blankRow) = some later := stored
      cases sameRow
      revert arrived
      decide
    · rw [one_call_makes_one_record "T" rfl isZero] at stored
      simp at stored

end Translation.Witness.LivenessDropsGiveUp
#print axioms Translation.Witness.LivenessDropsGiveUp.plant_is_unsound
