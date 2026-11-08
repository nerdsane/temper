import Witness.Tiny

/-! Dropped case: the give-up path is not asked about (S-VERIFY-03: a rule must hold on each path). The timer gives up, its give-up action changes nothing, and the record waits forever. -/

namespace Translation.Witness.LivenessDropsGiveUp

def timer : FollowOn :=
  ⟨"timer", "expire", some "shrug", .ownRecord, .literal (0 : Int), [], false⟩
def requestWithTimer : Action := firstMoveOn "T" "request" [setStatus "Waiting"] [timer]
def expire : Action := laterMove "expire" ["Waiting"] [setStatus "Expired"]
def shrug : Action := laterMove "shrug" ["Waiting"] []
def app : App := ⟨[requestWithTimer, expire, shrug]⟩
def rule : Rule := .liveness "T" isWaiting isDone (some ⟨"timer", "expire", "shrug"⟩)

def timerGivesUp : Nat → Step := runOf [call "request", .giveUp 0 blankRow blankRow]

theorem nothing_happens_after_the_give_up (later : Nat) (atLeast : 2 ≤ later) :
    timerGivesUp later = .idle :=
  run_of_steps_idles_after_them [call "request", .giveUp 0 blankRow blankRow] later atLeast

theorem giving_up_ends_everything : EverythingQueuedEnds app timerGivesUp :=
  everything_ends_if_the_one_follow_on_ends nothing_happens_after_the_give_up
    (queued := arm (moveView blankRow blankRow blankRow) 0 timer) rfl rfl rfl

theorem plant_is_unsound : ¬ ValidQuestionsMeanTheRuleHolds app rule := by
  have asked : questionsFor app rule = some
      [endingArrives isDone isWaiting expire,
        staysWaitingOrArrives isWaiting isDone expire,
        cannotStartWaiting isWaiting isDone expire,
        staysWaitingOrArrives isWaiting isDone shrug,
        cannotStartWaiting isWaiting isDone shrug] := rfl
  refine refuted asked ?_ ?_
  · simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
    refine ⟨?_, ?_, ?_, ?_, ?_⟩ <;>
      the_question_is_valid [expire, shrug, laterMove, setStatus, isWaiting, isDone]
  · intro holds
    obtain ⟨m, _, later, stored, arrived⟩ :=
      holds timerGivesUp giving_up_ends_everything 1 0 _ rfl (by decide)
    match m, stored with
    | 0, stored => simp [worldAt, World.empty] at stored
    | 1, stored =>
      have sameRow : some (applyEffects requestWithTimer.effects
          (moveView blankRow blankRow blankRow) blankRow) = some later := stored
      cases sameRow
      revert arrived
      decide
    | n + 2, stored =>
      rw [idling_changes_nothing nothing_happens_after_the_give_up (n + 2) (by omega)] at stored
      have sameRow : some (applyEffects shrug.effects (moveView
          (applyEffects requestWithTimer.effects (moveView blankRow blankRow blankRow) blankRow)
          blankRow blankRow)
          (applyEffects requestWithTimer.effects (moveView blankRow blankRow blankRow) blankRow)) =
          some later := stored
      cases sameRow
      revert arrived
      decide

end Translation.Witness.LivenessDropsGiveUp
#print axioms Translation.Witness.LivenessDropsGiveUp.plant_is_unsound
