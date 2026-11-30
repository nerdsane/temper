import Translation.Questions

/-!
# Working with one concrete app and one concrete run

A tactic that reads a question about a concrete app, and a few facts about runs that end. The worked
app and the planted bugs' witnesses use these. The main theorem does not depend on this file.
-/

namespace Translation

/-- Prove one concrete question valid: unfold it into plain integers, strings and Booleans and
solve that. It stands in for a solver on small examples, and being a Lean proof it needs no trust
in one. Name the app's actions and facts in the brackets. -/
macro "the_question_is_valid" "[" facts:Lean.Parser.Tactic.simpLemma,* "]" : tactic => `(tactic| (
  intro values
  simp [keepsFact, keepsPairOnLeft, keepsPairOnRight, keepsStepRule, staysWaitingOrArrives,
    rearmingArrives, cannotStartWaiting, endingArrives, waiting, factAbout, assumingBefore, moveAllowed,
    moveGoesThrough, moveStops, effectsStopTerm, FollowOn.stopsTerm, anyHolds, Expr.stopsTerm,
    recordBefore, termsAfter, effectOn, moveReads, pairReads, beforeAndAfterReads, movedRecord,
    otherRecord, initialRecord, blankRow, blankValue, statusIsOneOf, nothingMore, Expr.toTerm,
    Term.eval, $facts,*]
  try grind))

/-- A run of these steps, then nothing. -/
def runOf (steps : List Step) : Nat → Step := fun n => steps.getD n .idle

/-- A run of these steps does nothing after them. -/
theorem run_of_steps_idles_after_them (steps : List Step) (later : Nat)
    (atLeast : steps.length ≤ later) : runOf steps later = .idle := by
  simp [runOf, List.getD, List.getElem?_eq_none atLeast]

/-- From the point a run only idles, its world does not change. -/
theorem idling_changes_nothing {app : App} {run : Nat → Step} {start : Nat}
    (idles : ∀ later, start ≤ later → run later = .idle) (n : Nat) (atLeast : start ≤ n) :
    worldAt app run n = worldAt app run start := by
  induction atLeast with
  | refl => rfl
  | @step n atLeast ih =>
    simp only [worldAt, idles n atLeast, step, takeFollowOn, attemptOf]
    exact ih

/-- A call moves at most the record it names. -/
theorem a_call_leaves_other_records {app : App} {world : World} {name : String}
    {target id : Nat} {input context : Row} (recordType : String) (different : id ≠ target) :
    (step app world (.call name target input context)).records recordType id =
      world.records recordType id := by
  cases named : app.actionNamed name with
  | none => simp only [step, takeFollowOn, attemptOf, named]
  | some action =>
    simp only [step, takeFollowOn, attemptOf, named, tryMove]
    split
    · rfl
    · simp [putRow, different]

/-- After a first step that calls an action, the only record that can exist is the one it named. -/
theorem one_call_makes_one_record {app : App} {run : Nat → Step} {name : String}
    {target id : Nat} {input context : Row} (recordType : String)
    (first : run 0 = .call name target input context) (different : id ≠ target) :
    (worldAt app run 1).records recordType id = none := by
  simp only [worldAt, first]
  rw [a_call_leaves_other_records recordType different]
  rfl

/-- A run that never queues anything has nothing left to end. -/
theorem everything_ends_if_nothing_is_ever_queued {app : App} {run : Nat → Step}
    (nothing : ∀ n, (worldAt app run n).pending = []) : EverythingQueuedEnds app run := by
  intro n queued isQueued
  rw [nothing n] at isQueued
  simp at isQueued

/-- A run whose second step ends the one follow-on its first step queued, then idles, leaves nothing
queued. -/
theorem everything_ends_if_the_one_follow_on_ends {app : App} {run : Nat → Step} {queued : Queued}
    (idles : ∀ later, 2 ≤ later → run later = .idle)
    (armed : (worldAt app run 1).pending = [queued])
    (ended : Ends (worldAt app run 1) (run 1) queued)
    (emptied : (worldAt app run 2).pending = []) : EverythingQueuedEnds app run := by
  intro n other isQueued
  match n, isQueued with
  | 0, isQueued => simp [worldAt, World.empty] at isQueued
  | 1, isQueued =>
    rw [armed] at isQueued
    have isTheOne : other = queued := by simpa using isQueued
    subst isTheOne
    exact ⟨1, Nat.le_refl 1, .inl ended⟩
  | n + 2, isQueued =>
    rw [idling_changes_nothing idles (n + 2) (by omega), emptied] at isQueued
    simp at isQueued

end Translation
