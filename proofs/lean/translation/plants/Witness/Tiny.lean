import Translation.Concrete

/-!
# A tiny app for the planted bugs' witnesses

Each witness builds under one planted bug's patch and refutes the main claim there: the translation
asks its questions, they are all valid, and a concrete run still breaks the rule. That shows no
proof of the claim can exist under that bug, not only that today's proof script breaks.

Witnesses import only definitions, never the proofs that the patch breaks.
-/

namespace Translation.Witness

abbrev x : Field := ⟨"x", .int⟩
abbrev y : Field := ⟨"y", .int⟩

def setStatus (status : String) : Effect := ⟨statusField, .literal status⟩
def setX (value : Int) : Effect := ⟨x, .literal value⟩
def setY (value : Int) : Effect := ⟨y, .literal value⟩

/-- A first move on a record type. -/
def firstMoveOn (recordType name : String) (effects : List Effect)
    (followOns : List FollowOn := []) : Action :=
  ⟨name, recordType, .firstMove blankRow, .literal true, effects, followOns⟩

/-- A later move on the record type `T`. -/
def laterMove (name : String) (statuses : List String) (effects : List Effect)
    (guard : Expr MoveSlot .bool := .literal true) : Action :=
  ⟨name, "T", .fromStatuses statuses, guard, effects, []⟩

def xIs (value : Int) : Expr OneRecord .bool := .equal (.read .record x) (.literal value)
def yIs (value : Int) : Expr OneRecord .bool := .equal (.read .record y) (.literal value)

/-- Nothing but `make`, which starts a record with `x = 1`. -/
def make : Action := firstMoveOn "T" "make" [setStatus "On", setX 1]

/-- Sets `x` to 0, which breaks the rule `x = 1`. -/
def wreck : Action := laterMove "wreck" ["On"] [setX 0]

/-- The two together. -/
def tinyApp : App := ⟨[make, wreck]⟩

/-- What a call sends when nothing rests on it. -/
def noRequest : RequestExpr := ⟨.text, .literal "ask"⟩

/-- A step that calls an action on record 0. -/
def call (action : String) : Step := .call action 0 blankRow blankRow

/-- The rule `x = 1` with no helper fact. -/
def xIsOneRule (helper : Expr OneRecord .bool := .literal true) : Rule :=
  .singleRecord "T" (xIs 1) helper

/-- `make` then `wreck` breaks `x = 1`, whatever helper the rule carries. -/
theorem wrecking_breaks_x_is_one (helper : Expr OneRecord .bool) :
    ¬ (xIsOneRule helper).HoldsOnEveryRun tinyApp := by
  intro holds
  have answer := holds (runOf [call "make", call "wreck"]) 2 0 _ rfl
  revert answer
  decide

/-- The shape of every witness: the questions are asked and valid, and the rule still breaks. -/
theorem refuted {app : App} {rule : Rule} {questions : List Question}
    (translated : questionsFor app rule = some questions)
    (valid : ∀ question ∈ questions, question.Valid)
    (broken : ¬ rule.HoldsOnEveryRun app) :
    ¬ ValidQuestionsMeanTheRuleHolds app rule :=
  fun claim => broken (claim questions translated valid)

/-! ## An approval that waits on a person, with nothing owed by the kernel -/

def request : Action := firstMoveOn "T" "request" [setStatus "Waiting"]
def approve : Action := laterMove "approve" ["Waiting"] [setStatus "Approved"]
def approvalApp : App := ⟨[request, approve]⟩
def isWaiting : Expr OneRecord .bool := .equal (.read .record statusField) (.literal "Waiting")
def isDone : Expr OneRecord .bool := .not isWaiting

/-- Someone asks for approval and no one ever acts. -/
def requestAndNoOneActs : Nat → Step := runOf [call "request"]

theorem no_one_acts_after_the_request (later : Nat) (atLeast : 1 ≤ later) :
    requestAndNoOneActs later = .idle :=
  run_of_steps_idles_after_them [call "request"] later atLeast

/-- Nothing is queued on that run, so the liveness assumption holds: it never asks a person to act. -/
theorem no_one_acting_leaves_nothing_queued : EverythingQueuedEnds approvalApp requestAndNoOneActs := by
  refine everything_ends_if_nothing_is_ever_queued fun n => ?_
  match n with
  | 0 => rfl
  | n + 1 =>
    rw [idling_changes_nothing no_one_acts_after_the_request (n + 1) (by omega)]
    rfl

/-- On that run the request waits forever. -/
theorem no_one_acting_never_arrives {m id : Nat} {later : Row} (atLeast : 1 ≤ m)
    (stored : (worldAt approvalApp requestAndNoOneActs m).records "T" id = some later) :
    isDone.eval (oneRecordView later) = false := by
  rw [idling_changes_nothing no_one_acts_after_the_request m atLeast] at stored
  by_cases isZero : id = 0
  · subst isZero
    have sameRow : some (applyEffects request.effects (moveView blankRow blankRow blankRow) blankRow) =
        some later := stored
    cases sameRow
    decide
  · rw [one_call_makes_one_record "T" rfl isZero] at stored
    simp at stored

/-- "A waiting record leads to a done one", the rule these witnesses ask about. -/
def waitingLeadsToDone (outline : Option LeadsToOutline) : Rule :=
  .liveness (.someRecord "T" isWaiting) (.someRecord "T" isDone) outline

/-- A rule that needs the request to end breaks on that run, whatever its outline says. -/
theorem an_approval_with_no_timer_breaks (outline : Option LeadsToOutline) :
    ¬ (waitingLeadsToDone outline).HoldsOnEveryRun approvalApp := by
  intro holds
  obtain ⟨m, atLeast, id, later, stored, arrived⟩ :=
    holds requestAndNoOneActs no_one_acting_leaves_nothing_queued 1 ⟨0, _, rfl, by decide⟩
  rw [no_one_acting_never_arrives atLeast stored] at arrived
  simp at arrived

end Translation.Witness
