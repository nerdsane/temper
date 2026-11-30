import Translation.Billing
import Translation.Concrete

/-!
# None of this is empty: concrete runs

If no move ever committed, or no run ever met the liveness assumption, every rule would hold of nothing
and the main theorem would say nothing. These theorems rule that out, and they do not depend on the
theorem or on any proof about rules, so a bug of that kind can't hide behind a proof that breaks first.

The second half pins `Meaning` on small runs. A proof about rules can't notice a meaning that is wrong
in a way the translation shares or that only makes a claim smaller, since the claim is then about that
meaning. Each theorem there has a planted bug that breaks it. These are one author's reading of SPEC on
a few runs. They are not the comparison with the Rust step that C-12 asks for, which is
`checks/49-lean-meaning`.
-/

namespace Translation.Example

/-- Open invoice 0 for 5, then deliver its timer once it is due, then nothing. -/
def openThenExpire : Nat → Step
  | 0 => .call "open" 0 (rowWith amount (5 : Int)) (rowWith nowField (0 : Int))
  | 1 => .deliver 0 blankRow (rowWith nowField (86400000 : Int))
  | _ => .idle

/-- The step Lean computes commits: the invoice opens, its timer is armed, and it expires. -/
theorem the_invoice_opens_and_expires :
    ((worldAt billing openThenExpire 1).records "Invoice" 0).map (· statusField) = some "Open" ∧
    (worldAt billing openThenExpire 1).pending.length = 1 ∧
    ((worldAt billing openThenExpire 2).records "Invoice" 0).map (· statusField) = some "Expired" ∧
    (worldAt billing openThenExpire 2).pending.length = 0 := by
  decide

/-- The expiry timer as the commit that opens invoice 0 for 5 at time 0 arms it. -/
def openedAtZero : Queued :=
  let view := moveView blankRow (rowWith amount (5 : Int)) (rowWith nowField (0 : Int))
  arm view (applyEffects openInvoice.effects view blankRow) "Invoice" 0 expiryTimer

/-- On this run everything queued ends, so the liveness theorem's assumption can be met and that
theorem is not empty. -/
theorem a_run_where_everything_ends_exists : EverythingQueuedEnds billing openThenExpire := by
  have idles : ∀ later, 2 ≤ later → openThenExpire later = .idle := by
    intro later atLeast
    match later, atLeast with
    | n + 2, _ => rfl
  refine everything_ends_if_the_one_follow_on_ends idles (queued := openedAtZero) rfl ⟨rfl, ?_⟩ rfl
  decide

/-- A move on a new id commits, so a run can always make one more invoice. -/
def openInvoices : Nat → Step := fun id =>
  .call "open" id (rowWith amount (5 : Int)) blankRow

/-- There is no limit on the number of records a run makes: after `n` steps there are `n`. -/
theorem runs_make_any_number_of_records (n : Nat) :
    (∀ id, id < n → ((worldAt billing openInvoices n).records "Invoice" id).isSome = true) ∧
    (∀ id, n ≤ id → (worldAt billing openInvoices n).records "Invoice" id = none) := by
  induction n with
  | zero =>
    exact ⟨fun id below => absurd below (Nat.not_lt_zero id), fun id _ => rfl⟩
  | succ n ih =>
    obtain ⟨madeSoFar, restNone⟩ := ih
    have startsNew : allowedView (worldAt billing openInvoices n)
        ⟨openInvoice, n, rowWith amount (5 : Int), blankRow⟩ =
        some (moveView blankRow (rowWith amount (5 : Int)) blankRow) := by
      have isNone := restNone n (Nat.le_refl n)
      have openIsOnInvoices : openInvoice.recordType = "Invoice" := rfl
      simp only [allowedView, openIsOnInvoices, isNone]
      rfl
    have written : (worldAt billing openInvoices (n + 1)).records = putRow
        (worldAt billing openInvoices n).records "Invoice" n
        (applyEffects openInvoice.effects (moveView blankRow (rowWith amount (5 : Int)) blankRow)
          blankRow) := by
      simp only [worldAt]
      have attempted : attemptOf billing (worldAt billing openInvoices n) (openInvoices n) =
          some ⟨openInvoice, n, rowWith amount (5 : Int), blankRow⟩ := rfl
      simp only [step, attempted]
      have taken : takeFollowOn (worldAt billing openInvoices n) (openInvoices n) =
          worldAt billing openInvoices n := rfl
      simp only [taken, tryMove, startsNew]
      rfl
    constructor
    · intro id below
      rw [written]
      by_cases same : id = n
      · subst same
        simp [putRow]
      · simpa [putRow, same] using madeSoFar id (by omega)
    · intro id atLeast
      have notThisOne : id ≠ n := by omega
      rw [written]
      simpa [putRow, notThisOne] using restNone id (by omega)

/-! ## A run that stops with something queued -/

/-- Open an invoice and then do nothing, so its timer is never delivered or given up. -/
def openThenNothing : Nat → Step :=
  runOf [.call "open" 0 (rowWith amount (5 : Int)) (rowWith nowField (0 : Int))]

/-- A run that leaves a row queued for ever is outside the liveness assumption. `run_is_fair` in Rust
calls such a run fair when that row is held, so here is the difference between the two, as a theorem. -/
theorem a_run_that_stops_with_a_row_queued_does_not_count :
    ¬ EverythingQueuedEnds billing openThenNothing := by
  intro everythingEnds
  have isQueued : openedAtZero ∈ (worldAt billing openThenNothing 1).pending := by
    show _ ∈ [_]
    exact List.mem_singleton.mpr rfl
  obtain ⟨m, atLeast, ended⟩ := everythingEnds 1 _ isQueued
  have idles : ∀ later, 1 ≤ later → openThenNothing later = .idle :=
    fun later atLeast => run_of_steps_idles_after_them _ later atLeast
  rw [idles m atLeast] at ended
  rcases ended with ended | replaced
  · exact ended
  · simp [Replaces, attemptOf] at replaced

/-! ## A small app for what a follow-on does -/

abbrev note : Field := ⟨"note", .int⟩

def armedWithSeven : List Effect := [⟨note, .literal (7 : Int)⟩]

/-- A timer due 10 after its commit, armed with `note = 7`. -/
def reminder : FollowOn := ⟨"remind", .timer "land" (.literal (10 : Int)), armedWithSeven⟩

/-- A timer whose wait is the note its record holds. -/
def waitsForItsNote : FollowOn := ⟨"late", .timer "land" (.read .record note), armedWithSeven⟩

/-- An answer takes `land`, and any other outcome `abandon`. -/
def bothPaths : OutcomePaths := ⟨some "land", some "abandon", some "abandon", some "abandon"⟩

/-- An outside call. Its armed input is 7, and its answer is whatever comes back. -/
def outsideCall : FollowOn := ⟨"ask", .call ⟨.text, .literal "ask"⟩ bothPaths, armedWithSeven⟩

/-- A message that runs `land` on record 5, with its outcome paths on the record that sent it. -/
def messageToFive : FollowOn := ⟨"send", .message "land" (.literal (5 : Nat)) bothPaths, armedWithSeven⟩

/-- A record type whose `note` declares the initial value 3. -/
def noteStartsAtThree : Row := rowWith note (3 : Int)

def firstMoveWith (name : String) (followOns : List FollowOn) : Action where
  name := name
  recordType := "Job"
  start := .firstMove noteStartsAtThree
  guard := .literal true
  effects := [⟨statusField, .literal "On"⟩]
  followOns := followOns

/-- Takes `note` from its input, so a run shows which input a move got. -/
def land : Action where
  name := "land"
  recordType := "Job"
  start := .fromStatuses ["On"]
  guard := .literal true
  effects := [⟨statusField, .literal "Landed"⟩, ⟨note, .read .input note⟩]
  followOns := []

def abandon : Action := { land with name := "abandon", effects :=
  [⟨statusField, .literal "Abandoned"⟩, ⟨note, .read .input note⟩] }

/-- Writes the time it runs at into `note`, so a run shows which time a move got. -/
def stamp : Action := { land with name := "stamp", effects :=
  [⟨statusField, .literal "Stamped"⟩, ⟨note, .read .context nowField⟩] }

/-- A move that is always refused, and arms a timer if it ever commits. -/
def neverAllowed : Action where
  name := "neverAllowed"
  recordType := "Job"
  start := .fromStatuses ["On"]
  guard := .literal false
  effects := [⟨note, .literal (100 : Int)⟩]
  followOns := [reminder]

/-- A first move that sets `note` to 100, and arms a timer that waits that long. -/
def startLate : Action := { firstMoveWith "startLate" [waitsForItsNote] with
  effects := [⟨statusField, .literal "On"⟩, ⟨note, .literal (100 : Int)⟩] }

/-- `note` less 100, as a count of milliseconds. A record starts with a note of 3, so this stops. -/
def noteLessAHundred : Expr MoveSlot .int := .minusCount (.read .record note) (.literal (100 : Int))

/-- Marks the record, and writes this into `note`. -/
def writesNote (name : String) (value : Expr MoveSlot .int) : Action :=
  { land with name := name, effects := [⟨statusField, .literal "Spent"⟩, ⟨note, value⟩] }

/-- A move whose effect stops. -/
def spendTooMuch : Action := writesNote "spendTooMuch" noteLessAHundred

/-- The same subtraction, leaving exactly zero, so it does not stop. -/
def spendAll : Action := writesNote "spendAll" (.minusCount (.read .record note) (.literal (3 : Int)))

/-- A plain integer may go below zero: the same numbers, by `minus`. -/
def goBelowZero : Action := writesNote "goBelowZero" (.minus (.read .record note) (.literal (100 : Int)))

/-- Only the branch an `if` picks can stop. -/
def stopsOnlyIfPicked (name : String) (picked : Bool) : Action :=
  writesNote name (.ifThenElse (.literal picked) noteLessAHundred (.literal (1 : Int)))

/-- A guard that would stop reading its second side. -/
def stopping : Expr MoveSlot .bool := .lessThan noteLessAHundred (.literal (0 : Int))

/-- A guard whose stop an `and` or an `or` settles before it runs, or does not. -/
def withGuard (name : String) (guard : Expr MoveSlot .bool) : Action :=
  { writesNote name (.literal (1 : Int)) with guard := guard }

/-- A move that would stop only in the value of a follow-on it arms: a timer's wait, read as the move leaves
the record, or an input. -/
def stopsArming (name : String) (followOn : FollowOn) : Action :=
  { writesNote name (.literal (1 : Int)) with followOns := [followOn] }

/-- A call whose request is what it takes from the note, as a count. -/
def callAsking (request : Expr MoveSlot .int) : FollowOn :=
  ⟨"ask", .call ⟨.int, request⟩ ⟨none, none, none, none⟩, []⟩

/-- Arms the reminder again and writes nothing. -/
def remindAgain : Action := { land with name := "remindAgain", effects := [], followOns := [reminder] }

/-- The timer the reminder is, armed for 20. -/
def laterReminder : FollowOn := { reminder with kind := .timer "land" (.literal (20 : Int)) }

/-- The reminder's timer, whose fire arms it again. -/
def ticking : FollowOn := { reminder with kind := .timer "tick" (.literal (10 : Int)) }

/-- Takes `note` from its input, stays on and arms its own timer again. -/
def tick : Action :=
  { land with name := "tick", effects := [⟨note, .read .input note⟩], followOns := [ticking] }

def jobs : App := ⟨[firstMoveWith "start" [reminder], firstMoveWith "ask" [outsideCall],
  firstMoveWith "armTwice" [reminder, laterReminder], firstMoveWith "startTicking" [ticking],
  { firstMoveWith "startOther" [reminder] with recordType := "Other" },
  remindAgain, tick, { remindAgain with name := "armAnother", followOns := [{ reminder with name := "another" }] },
  { land with name := "askAgain", effects := [], followOns := [outsideCall] },
  firstMoveWith "startFive" [messageToFive],
  firstMoveWith "startStamp" [{ reminder with kind := .timer "stamp" (.literal (10 : Int)) }],
  firstMoveWith "quiet" [], startLate, land, abandon, stamp, neverAllowed,
  spendTooMuch, spendAll, goBelowZero, stopsOnlyIfPicked "ifPicked" true,
  stopsOnlyIfPicked "ifNotPicked" false, withGuard "stopInGuard" stopping,
  writesNote "andSettles" (.ifThenElse (.and (.literal false) stopping) (.literal (1 : Int)) (.literal (2 : Int))),
  withGuard "orSettles" (.or (.literal true) stopping),
  withGuard "andRuns" (.and (.literal true) stopping),
  withGuard "orRuns" (.or (.literal false) stopping),
  stopsArming "waitStops" ⟨"w", .timer "land" (.minusCount (.read .record note) (.literal (2 : Int))), []⟩,
  stopsArming "inputStops" ⟨"i", .intent "land", [⟨note, noteLessAHundred⟩]⟩,
  stopsArming "toStops" ⟨"t", .message "land" (.ifThenElse stopping (.literal (0 : Nat)) (.literal (0 : Nat)))
    ⟨none, none, none, none⟩, []⟩,
  stopsArming "requestStops" (callAsking noteLessAHundred),
  stopsArming "requestReadsBefore" (callAsking (.minusCount (.read .record note) (.literal (3 : Int))))]⟩

/-- The time as a context. -/
def atTime (now : Int) : Row := rowWith nowField now

/-- The note and the status of record 0 after `steps`, and how many follow-ons wait. -/
def afterSteps (steps : List Step) : Option Int × Option String × Nat :=
  let world := worldAt jobs (runOf steps) steps.length
  ((world.records "Job" 0).map (· note), (world.records "Job" 0).map (· statusField),
    world.pending.length)

def callJob (name : String) : Step := .call name 0 blankRow (atTime 0)

/-! ## What a first move starts from -/

/-- A first move that leaves a field unset gets the value its type declares (S-VERIFY-05 names this
divergence in a planted defect). -/
theorem a_first_move_keeps_the_declared_initial_value :
    afterSteps [callJob "start"] = (some 3, some "On", 1) := by
  decide

/-! ## What a follow-on does -/

/-- A timer not yet due does not fire: nothing moves and it stays queued. -/
theorem a_timer_does_not_fire_before_it_is_due :
    afterSteps [callJob "start", .deliver 0 blankRow (atTime 9)] = (some 3, some "On", 1) := by
  decide

/-- A timer that is due fires, and its move reads the input it was armed with. -/
theorem a_timer_fires_when_due_with_the_input_it_was_armed_with :
    afterSteps [callJob "start", .deliver 0 blankRow (atTime 10)] = (some 7, some "Landed", 0) := by
  decide

/-- An outside call's answer can be any value: the move reads what came back, not what was armed. -/
theorem an_outside_answer_is_what_came_back :
    afterSteps [callJob "ask", .deliver 0 (rowWith note (1 : Int)) (atTime 0)] =
      (some 1, some "Landed", 0) ∧
    afterSteps [callJob "ask", .deliver 0 (rowWith note (2 : Int)) (atTime 0)] =
      (some 2, some "Landed", 0) := by
  decide

/-- An outcome other than an answer takes its declared path, which reads what it is given. -/
theorem a_path_reads_the_answer_it_is_given :
    afterSteps [callJob "ask", .giveUp 0 .unknown (rowWith note (1 : Int)) (atTime 0)] =
      (some 1, some "Abandoned", 0) ∧
    afterSteps [callJob "ask", .giveUp 0 .failed (rowWith note (2 : Int)) (atTime 0)] =
      (some 2, some "Abandoned", 0) := by
  decide

/-- A timer declares no path, so its give-up ends it and writes no record: S-WORK-03's default, and what
makes a rule resting on a timer alone false on that run. -/
theorem a_timer_give_up_writes_no_record :
    afterSteps [callJob "start", .giveUp 0 .unknown (rowWith note (1 : Int)) (atTime 10)] =
      (some 3, some "On", 0) := by
  decide

/-- A give-up is valid like a fire, so a timer not yet due can't give up. -/
theorem a_timer_does_not_give_up_before_it_is_due :
    afterSteps [callJob "start", .giveUp 0 .unknown blankRow (atTime 9)] =
      (some 3, some "On", 1) := by
  decide

/-- A timer's wait is read on the record as the move leaves it, and it comes due that long after the commit.
`startLate` starts from a note of 3 and leaves 100, and the fire comes at 150 and not at 53. -/
theorem a_timer_comes_due_by_the_record_its_move_leaves :
    afterSteps [.call "startLate" 0 blankRow (atTime 50), .deliver 0 blankRow (atTime 149)] =
      (some 100, some "On", 1) ∧
    afterSteps [.call "startLate" 0 blankRow (atTime 50), .deliver 0 blankRow (atTime 150)] =
      (some 7, some "Landed", 0) := by
  decide

/-- A message moves the record it names, and its end by another outcome takes the path on the record that
sent it, not on the record it went to (S-WORK-05). -/
theorem a_message_moves_the_record_it_names_and_ends_on_its_sender :
    let armed := [.call "startFive" 0 blankRow (atTime 0), .call "startFive" 5 blankRow (atTime 0)]
    let delivered := worldAt jobs (runOf (armed ++ [.deliver 0 blankRow (atTime 0)])) 3
    let gaveUp := worldAt jobs (runOf (armed ++ [.giveUp 0 .refused blankRow (atTime 0)])) 3
    let otherGaveUp := worldAt jobs (runOf (armed ++ [.giveUp 1 .refused blankRow (atTime 0)])) 3
    (delivered.records "Job" 0).map (· statusField) = some "On" ∧
      (delivered.records "Job" 5).map (· statusField) = some "Landed" ∧
      (gaveUp.records "Job" 0).map (· statusField) = some "Abandoned" ∧
      (gaveUp.records "Job" 5).map (· statusField) = some "On" ∧
      (otherGaveUp.records "Job" 0).map (· statusField) = some "On" ∧
      (otherGaveUp.records "Job" 5).map (· statusField) = some "Abandoned" := by
  decide

/-- A message's outcome comes back to the sender as a later move, by the path declared for it: a message its
receiver takes on the applied path, and one it refuses, here for having no record 5, on the rejection path. -/
theorem a_delivered_message_returns_to_its_sender_on_its_path :
    let armed := [.call "startFive" 0 blankRow (atTime 0), .call "startFive" 5 blankRow (atTime 0)]
    afterSteps [callJob "startFive", .deliver 0 blankRow (atTime 0)] = (some 3, some "On", 1) ∧
    afterSteps [callJob "startFive", .deliver 0 blankRow (atTime 0), .deliver 0 blankRow (atTime 0)] =
      (some 0, some "Abandoned", 0) ∧
    afterSteps (armed ++ [.deliver 0 blankRow (atTime 0), .deliver 1 blankRow (atTime 0)]) =
      (some 0, some "Landed", 1) := by
  decide

/-- A fire's move reads the time of the step that delivers it. -/
theorem a_fire_reads_the_time_it_fires_at :
    afterSteps [callJob "startStamp", .deliver 0 blankRow (atTime 25)] =
      (some 25, some "Stamped", 0) := by
  decide

/-- A later commit adds to the queue and keeps what already waits. -/
theorem a_later_commit_keeps_what_is_queued :
    afterSteps [callJob "start", .call "start" 1 blankRow (atTime 0)] = (some 3, some "On", 2) := by
  decide

/-! ## What a refused move leaves (S-COMMIT-02) -/

/-- A guard that fails commits nothing and queues nothing. -/
theorem a_refused_move_leaves_everything_as_it_was :
    afterSteps [callJob "start", callJob "neverAllowed"] = (some 3, some "On", 1) := by
  decide

/-- A first move on a record that exists is refused, and its follow-on is not queued. -/
theorem a_second_first_move_is_refused :
    afterSteps [callJob "start", callJob "start"] = (some 3, some "On", 1) := by
  decide

/-- A follow-on whose move is refused is still over: S-WORK-09's refusal, with no path modeled. -/
theorem a_refused_follow_on_is_over :
    afterSteps [callJob "start", callJob "land", .deliver 0 blankRow (atTime 10)] =
      (some 0, some "Landed", 0) := by
  decide

/-! ## A count of milliseconds never goes below zero -/

/-- A count that would go below zero refuses the move, so the record stays as it was, the note is not
written and nothing is armed (`StepError::NegativeMilliseconds`, `Refusal::EffectCannotApply`). -/
theorem a_count_below_zero_refuses_the_move :
    afterSteps [callJob "quiet", callJob "spendTooMuch"] = (some 3, some "On", 0) := by
  decide

/-- A count may reach zero, and a plain integer may go below it. -/
theorem a_count_may_reach_zero_and_an_integer_may_pass_it :
    afterSteps [callJob "quiet", callJob "spendAll"] = (some 0, some "Spent", 0) ∧
    afterSteps [callJob "quiet", callJob "goBelowZero"] = (some (-97), some "Spent", 0) := by
  decide

/-- Only what runs can stop: `if` runs the branch it picks. -/
theorem only_the_branch_an_if_picks_can_stop :
    afterSteps [callJob "quiet", callJob "ifPicked"] = (some 3, some "On", 0) ∧
    afterSteps [callJob "quiet", callJob "ifNotPicked"] = (some 1, some "Spent", 0) := by
  decide

/-- A guard can stop too, unless `and` or `or` settles it first. A stop is not a guard that is false: a guard
reading `not (note - 100 < 0)` would stop just the same. -/
theorem what_and_and_or_settle_does_not_run :
    afterSteps [callJob "quiet", callJob "stopInGuard"] = (some 3, some "On", 0) ∧
    afterSteps [callJob "quiet", callJob "orSettles"] = (some 1, some "Spent", 0) ∧
    afterSteps [callJob "quiet", callJob "andSettles"] = (some 2, some "Spent", 0) ∧
    afterSteps [callJob "quiet", callJob "andRuns"] = (some 3, some "On", 0) ∧
    afterSteps [callJob "quiet", callJob "orRuns"] = (some 3, some "On", 0) := by
  decide

/-- Fixing a follow-on's values can stop the move as well: an input or a message's address, read on the record
before the move, and a timer's wait, read on the record it leaves. That move leaves a note of 1, and its wait
takes 2 from it, where the record before the move held 3. -/
theorem a_follow_on_that_stops_refuses_the_move :
    afterSteps [callJob "quiet", callJob "waitStops"] = (some 3, some "On", 0) ∧
    afterSteps [callJob "quiet", callJob "inputStops"] = (some 3, some "On", 0) ∧
    afterSteps [callJob "quiet", callJob "toStops"] = (some 3, some "On", 0) := by
  decide

/-- A call's request is evaluated with the move, so one that stops refuses it, as `plan` in `interpret.rs` does.
It reads the record before the move: that move leaves a note of 1 and its request takes 3, from the 3 it found. -/
theorem a_call_whose_request_stops_refuses_the_move :
    afterSteps [callJob "quiet", callJob "requestStops"] = (some 3, some "On", 0) ∧
    afterSteps [callJob "quiet", callJob "requestReadsBefore"] = (some 1, some "Spent", 1) := by
  decide

/-! ## A timer armed again -/

/-- A record holds one arming per timer, so arming it again at 5 leaves one row, due at 15. The arming it replaced
does not fire at 10 (S-WORK-02). -/
theorem a_timer_armed_again_replaces_its_arming :
    let armedAgain := [callJob "start", .call "remindAgain" 0 blankRow (atTime 5)]
    afterSteps armedAgain = (some 3, some "On", 1) ∧
    afterSteps (armedAgain ++ [.deliver 0 blankRow (atTime 10)]) = (some 3, some "On", 1) ∧
    afterSteps (armedAgain ++ [.deliver 0 blankRow (atTime 15)]) = (some 7, some "Landed", 0) := by
  decide

/-- A move that leaves the timer alone does not change when it fires, and a refused move leaves it alone. -/
theorem a_refused_move_leaves_the_arming_as_it_was :
    afterSteps [callJob "start", .call "neverAllowed" 0 blankRow (atTime 5), .deliver 0 blankRow (atTime 10)] =
      (some 7, some "Landed", 0) := by
  decide

/-- Only the same timer on the same record is replaced: not on another record, nor another type's record with the
same id, nor another timer on this record, nor a call by the same name. -/
theorem only_the_same_timer_on_the_same_record_is_replaced :
    afterSteps [callJob "start", .call "start" 1 blankRow (atTime 0)] = (some 3, some "On", 2) ∧
    afterSteps [callJob "start", callJob "startOther"] = (some 3, some "On", 2) ∧
    afterSteps [callJob "start", callJob "armAnother"] = (some 3, some "On", 2) ∧
    afterSteps [callJob "ask", callJob "askAgain"] = (some 3, some "On", 2) := by
  decide

/-- One move that arms one timer twice leaves its later arming, as `follow_timers` does. -/
theorem of_two_armings_in_one_move_the_later_stands :
    afterSteps [callJob "armTwice"] = (some 3, some "On", 1) ∧
    afterSteps [callJob "armTwice", .deliver 0 blankRow (atTime 10)] = (some 3, some "On", 1) ∧
    afterSteps [callJob "armTwice", .deliver 0 blankRow (atTime 20)] = (some 7, some "Landed", 0) := by
  decide

/-- A fire spends its arming before its move arms that timer again, so one row stays, with its new time. -/
theorem a_fire_may_arm_its_own_timer_again :
    afterSteps [callJob "startTicking", .deliver 0 blankRow (atTime 10)] = (some 7, some "On", 1) ∧
    afterSteps [callJob "startTicking", .deliver 0 blankRow (atTime 10),
      .deliver 0 (rowWith note (1 : Int)) (atTime 19)] = (some 7, some "On", 1) := by
  decide

/-! ## A timer armed again for ever -/

/-- A timer with nothing armed in it. -/
def putOffTimer : FollowOn := ⟨"putOffTimer", .timer "land" (.literal (10 : Int)), []⟩

/-- Arms the timer again and leaves the record waiting, as someone who keeps putting something off would. -/
def putOff : Action := { land with name := "putOff", effects := [], followOns := [putOffTimer] }

def puttingOff : App := ⟨[firstMoveWith "startPutOff" [putOffTimer], putOff, land]⟩

def jobIsOn : Expr OneRecord .bool := .equal (.read .record statusField) (.literal "On")
def jobIsLanded : Expr OneRecord .bool := .equal (.read .record statusField) (.literal "Landed")

/-- "A job that is on lands", leaning on the timer. -/
def putOffRule : Rule :=
  .liveness (.someRecord "Job" jobIsOn) (.someRecord "Job" jobIsLanded) (some ⟨"putOffTimer", ["land"]⟩)

/-- Start a job, and then put it off on every later step. -/
def putOffForEver : Nat → Step
  | 0 => .call "startPutOff" 0 blankRow (atTime 0)
  | _ + 1 => .call "putOff" 0 blankRow (atTime 0)

/-- Putting it off changes nothing: the same row is stored and one arming waits, due at the same time. -/
theorem putting_off_changes_nothing (n : Nat) :
    worldAt puttingOff putOffForEver (n + 1) = worldAt puttingOff putOffForEver 1 := by
  induction n with
  | zero => rfl
  | succ n ih =>
    show step puttingOff (worldAt puttingOff putOffForEver (n + 1)) (.call "putOff" 0 blankRow (atTime 0)) = _
    rw [ih]
    show (⟨_, _⟩ : World) = ⟨_, _⟩
    congr 1
    funext recordType id
    by_cases here : recordType = "Job" ∧ id = 0
    · obtain ⟨rfl, rfl⟩ := here
      rfl
    · show putRow _ "Job" 0 _ recordType id = _
      simp only [putRow, here, ↓reduceIte]
      rfl

/-- The arming that waits on that run. -/
def theArming : Queued :=
  arm (moveView noteStartsAtThree blankRow (atTime 0))
    (applyEffects (firstMoveWith "startPutOff" [putOffTimer]).effects
      (moveView noteStartsAtThree blankRow (atTime 0)) noteStartsAtThree) "Job" 0 putOffTimer

/-- Each row of that run is replaced and none is owed a fire, so this run meets the liveness assumption: a replaced
arming is over, as it is for `run_is_fair` in Rust. -/
theorem a_replaced_arming_owes_nothing : EverythingQueuedEnds puttingOff putOffForEver := by
  intro n queued isQueued
  match n, isQueued with
  | 0, isQueued => simp [worldAt, World.empty] at isQueued
  | n + 1, isQueued =>
    rw [putting_off_changes_nothing n] at isQueued
    have armed : (worldAt puttingOff putOffForEver 1).pending = [theArming] := rfl
    rw [armed] at isQueued
    have isTheOne : queued = theArming := by simpa using isQueued
    subst isTheOne
    refine ⟨n + 1, Nat.le_refl _, .inr ?_⟩
    rw [putting_off_changes_nothing n]
    exact ⟨⟨putOff, 0, blankRow, atTime 0⟩, _, rfl, rfl, _, List.mem_singleton.mpr rfl, by decide⟩

/-- A job put off for ever never lands, on a run where nothing gives up. So a rule resting on a timer that a move
can arm again and leave the record waiting is false, which is why `rearmingArrives` asks what it does. -/
theorem a_timer_armed_again_for_ever_leaves_the_rule_false :
    ¬ putOffRule.HoldsWhileNothingGivesUp puttingOff := by
  intro holds
  have nothingGivesUp : NothingGivesUp putOffForEver := by
    intro n position outcome answer context
    match n with
    | 0 => simp [putOffForEver]
    | n + 1 => simp [putOffForEver]
  obtain ⟨m, atLeast, id, later, stored, arrived⟩ :=
    holds putOffForEver a_replaced_arming_owes_nothing nothingGivesUp 1 ⟨0, _, rfl, by decide⟩
  match m, atLeast with
  | n + 1, _ =>
    rw [putting_off_changes_nothing n] at stored
    by_cases isZero : id = 0
    · subst isZero
      have sameRow : some (applyEffects (firstMoveWith "startPutOff" [putOffTimer]).effects
          (moveView noteStartsAtThree blankRow (atTime 0)) noteStartsAtThree) = some later := stored
      cases sameRow
      revert arrived
      decide
    · rw [one_call_makes_one_record "Job" rfl isZero] at stored
      simp at stored

/-! ## Two record types keep their own tables -/

/-- An invoice and an account may share an id and stay two records. -/
theorem each_record_type_keeps_its_own_table :
    let steps := [.call "open" 0 (rowWith amount (5 : Int)) blankRow,
      .call "createAccount" 0 (rowWith ceiling (1000 : Int)) blankRow]
    let world := worldAt billing (runOf steps) 2
    (world.records "Invoice" 0).map (· statusField) = some "Open" ∧
      (world.records "Account" 0).map (· statusField) = some "Active" := by
  decide

/-! ## Every rule kind can be false

A claim narrowed until it says nothing would still be proven, so each of these runs past the first step
and reads a record that is not number 0. -/

/-- `land` writes a new note on record 1, on the second step of a run. -/
theorem a_single_record_rule_can_be_false :
    ¬ (Rule.singleRecord "Job" (.equal (.read .record note) (.literal (3 : Int)))
        (.literal true)).HoldsOnEveryRun jobs := by
  intro holds
  have answer := holds
    (runOf [.call "start" 1 blankRow (atTime 0), .call "land" 1 blankRow (atTime 0)]) 2 1 _ rfl
  revert answer
  decide

/-- An invoice for 5 and an account whose ceiling is 1000 are records of two types. -/
theorem a_cross_record_rule_can_be_false :
    ¬ (Rule.crossRecord "Invoice" "Account" (.lessThan (.read .right ceiling) (.read .left amount))
        (.literal true) (.literal true)).HoldsOnEveryRun billing := by
  intro holds
  have answer := holds
    (runOf [.call "open" 0 (rowWith amount (5 : Int)) blankRow,
      .call "createAccount" 0 (rowWith ceiling (1000 : Int)) blankRow])
    2 0 0 _ _ rfl rfl (by simp)
  revert answer
  decide

/-- A record made with nothing queued, and then nothing else ever happens. -/
def startQuietly : Nat → Step := runOf [.call "quiet" 0 blankRow (atTime 0)]

theorem starting_quietly_then_idles (later : Nat) (atLeast : 1 ≤ later) :
    startQuietly later = .idle :=
  run_of_steps_idles_after_them _ later atLeast

/-- Nothing is queued, so everything queued ends, and the record never lands. -/
theorem a_liveness_rule_can_be_false :
    ¬ (Rule.liveness (.someRecord "Job" (.equal (.read .record statusField) (.literal "On")))
        (.someRecord "Job" (.equal (.read .record statusField) (.literal "Landed"))) none).HoldsOnEveryRun
        jobs := by
  intro holds
  have nothingQueued : EverythingQueuedEnds jobs startQuietly := by
    refine everything_ends_if_nothing_is_ever_queued fun n => ?_
    match n with
    | 0 => rfl
    | n + 1 =>
      rw [idling_changes_nothing starting_quietly_then_idles (n + 1) (by omega)]
      rfl
  obtain ⟨m, atLeast, id, later, stored, arrived⟩ :=
    holds startQuietly nothingQueued 1 ⟨0, _, rfl, by decide⟩
  rw [idling_changes_nothing starting_quietly_then_idles m atLeast] at stored
  by_cases isZero : id = 0
  · subst isZero
    have sameRow : some (applyEffects (firstMoveWith "quiet" []).effects
        (moveView noteStartsAtThree blankRow (atTime 0)) noteStartsAtThree) = some later := stored
    cases sameRow
    revert arrived
    decide
  · rw [one_call_makes_one_record "Job" rfl isZero] at stored
    simp at stored

/-! ## A timer's give-up on a concrete run -/

def invoiceStillOpen : Expr OneRecord .bool := .equal (.read .record statusField) (.literal "Open")

/-- Open invoice 0 at time 0, and the runtime gives up on its timer when it is due. -/
def openThenTimerGivesUp : Nat → Step :=
  runOf [.call "open" 0 (rowWith amount (5 : Int)) (rowWith nowField (0 : Int)),
    .giveUp 0 .unknown blankRow (rowWith nowField (86400000 : Int))]

theorem the_give_up_ends_the_run (later : Nat) (atLeast : 2 ≤ later) :
    openThenTimerGivesUp later = .idle :=
  run_of_steps_idles_after_them _ later atLeast

/-- "An open invoice settles", leaning on the expiry timer, is false on the run where the runtime gives up
on it, since everything queued ended and the invoice is still open. S-VERIFY-03 says the rule must hold on
that path, which is why a timer alone proves it only on runs where nothing gives up. -/
theorem a_timer_that_gives_up_leaves_the_rule_false :
    ¬ (Rule.liveness (.someRecord "Invoice" invoiceStillOpen)
        (.someRecord "Invoice" (.not invoiceStillOpen)) (some ⟨"expiry", ["expire"]⟩)).HoldsOnEveryRun
        billing := by
  intro holds
  have ends : EverythingQueuedEnds billing openThenTimerGivesUp :=
    everything_ends_if_the_one_follow_on_ends the_give_up_ends_the_run (queued := openedAtZero) rfl
      ⟨rfl, by decide⟩ rfl
  obtain ⟨m, atLeast, id, later, stored, arrived⟩ := holds openThenTimerGivesUp ends 1 ⟨0, _, rfl, by decide⟩
  have onlyOpen : ∀ row, some row = some (applyEffects openInvoice.effects
      (moveView blankRow (rowWith amount (5 : Int)) (rowWith nowField (0 : Int))) blankRow) →
      (Expr.not invoiceStillOpen).eval (oneRecordView row) = false := by
    intro row same
    cases same
    decide
  have atOneOrAfter : (worldAt billing openThenTimerGivesUp m).records =
      (worldAt billing openThenTimerGivesUp 1).records := by
    match m, atLeast with
    | 1, _ => rfl
    | n + 2, _ =>
      rw [idling_changes_nothing the_give_up_ends_the_run (n + 2) (by omega)]
      rfl
  rw [atOneOrAfter] at stored
  by_cases isZero : id = 0
  · subst isZero
    rw [onlyOpen later stored.symm] at arrived
    simp at arrived
  · rw [one_call_makes_one_record "Invoice" rfl isZero] at stored
    simp at stored

/-! ## A step rule can be false, on a later move and on a first move -/

def noteStays : Expr BeforeAndAfter .bool := .equal (.read .before note) (.read .after note)

/-- `land` writes a new note, so "the note never changes" is false, on the second step of a run. A claim
narrowed to the first step of a run does not get this far. -/
theorem a_step_rule_can_be_false_on_a_later_move :
    ¬ (Rule.stepRule "Job" noteStays (.literal true)).HoldsOnEveryRun jobs := by
  intro holds
  have answer := holds (runOf [callJob "start", callJob "land"]) 1
    ⟨land, 0, blankRow, atTime 0⟩
    (moveView (applyEffects (firstMoveWith "start" [reminder]).effects
      (moveView noteStartsAtThree blankRow (atTime 0)) noteStartsAtThree) blankRow (atTime 0))
    rfl rfl rfl
  revert answer
  decide

/-- A first move that writes no note leaves 3, so "a new record's note is above 3" is false, on a first
move. A claim that skipped first moves would call this rule holding. -/
theorem a_step_rule_can_be_false_on_a_first_move :
    ¬ (Rule.stepRule "Job" (.literal true)
        (.lessThan (.literal (3 : Int)) (.read .record note))).HoldsOnEveryRun jobs := by
  intro holds
  have answer := holds (runOf [callJob "start"]) 0
    ⟨firstMoveWith "start" [reminder], 0, blankRow, atTime 0⟩
    (moveView noteStartsAtThree blankRow (atTime 0))
    rfl rfl rfl
  revert answer
  decide

/-! ## What `Question.Valid` asks that a closed status type would not -/

/-- A status field holds any string here, so "the status is A or B" is not valid. The small checker's
terms (`crates/temper-step/src/terms.rs`) have closed datatypes, so on a type whose statuses are A and B
it could accept this. Then the main theorem would not apply, since it needs `Question.Valid`. No theorem
here links an accepted proof to `Question.Valid`, and this is one reason it can't yet be a plain one. -/
theorem a_question_about_declared_statuses_is_not_valid :
    ¬ (statusIsOneOf ["A", "B"]).Valid := by
  intro valid
  have answer := valid fun _ => blankRow
  revert answer
  decide

end Translation.Example
