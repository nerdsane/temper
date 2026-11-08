import Translation.Billing
import Translation.Concrete

/-!
# None of this is empty: real runs

If no move ever committed, or no run ever met the liveness assumption, every rule would hold of nothing
and the main theorem would say nothing. These theorems rule that out, and they do not depend on the
theorem or on any proof about rules, so a bug of that kind can't hide behind a proof that breaks first.

The second half pins `Meaning` on small runs. A proof about rules can't notice a meaning that is wrong
in a way the translation shares or that only makes a claim smaller, since the claim is then about that
meaning. Each theorem there has a planted bug that breaks it. These are one author's reading of SPEC on
a few runs. They are not the comparison with the Rust step that C-12 asks for.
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

/-- On this run everything queued ends, so the liveness theorem's assumption can be met and that
theorem is not empty. -/
theorem a_run_where_everything_ends_exists : EverythingQueuedEnds billing openThenExpire := by
  have idles : ∀ later, 2 ≤ later → openThenExpire later = .idle := by
    intro later atLeast
    match later, atLeast with
    | n + 2, _ => rfl
  refine everything_ends_if_the_one_follow_on_ends idles (queued := arm
    (moveView blankRow (rowWith amount (5 : Int)) (rowWith nowField (0 : Int))) 0 expiryTimer)
    rfl ⟨rfl, ?_⟩ rfl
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
  have isQueued : arm (moveView blankRow (rowWith amount (5 : Int)) (rowWith nowField (0 : Int))) 0
      expiryTimer ∈ (worldAt billing openThenNothing 1).pending := by
    show _ ∈ [_]
    exact List.mem_singleton.mpr rfl
  obtain ⟨m, atLeast, ended⟩ := everythingEnds 1 _ isQueued
  have idles : ∀ later, 1 ≤ later → openThenNothing later = .idle :=
    fun later atLeast => run_of_steps_idles_after_them _ later atLeast
  rw [idles m atLeast] at ended
  exact ended

/-! ## A small app for what a follow-on does -/

abbrev note : Field := ⟨"note", .int⟩

/-- A timer due at time 10, armed with `note = 7`, for this record. -/
def reminder : FollowOn where
  name := "remind"
  action := "land"
  giveUpAction := some "abandon"
  target := .ownRecord
  dueAt := .literal (10 : Int)
  input := [⟨note, .literal (7 : Int)⟩]
  answeredOutside := false

/-- An outside call, for this record. Its armed input is 7, and its answer is whatever comes back. -/
def outsideCall : FollowOn :=
  { reminder with name := "ask", dueAt := .literal (0 : Int), answeredOutside := true }

/-- The same timer for record 5. -/
def reminderForFive : FollowOn := { reminder with target := .recordAt (.literal (5 : Nat)) }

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

def jobs : App := ⟨[firstMoveWith "start" [reminder], firstMoveWith "ask" [outsideCall],
  firstMoveWith "startFive" [reminderForFive],
  firstMoveWith "startStamp" [{ reminder with name := "stampLater", action := "stamp" }],
  firstMoveWith "quiet" [], land, abandon, stamp, neverAllowed]⟩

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

/-- A give-up takes its declared action, which reads the answer it is given, due or not. -/
theorem a_give_up_reads_the_answer_it_is_given :
    afterSteps [callJob "start", .giveUp 0 (rowWith note (1 : Int)) (atTime 0)] =
      (some 1, some "Abandoned", 0) ∧
    afterSteps [callJob "start", .giveUp 0 (rowWith note (2 : Int)) (atTime 0)] =
      (some 2, some "Abandoned", 0) := by
  decide

/-- A follow-on moves the record it names, not the one that armed it, and so does its give-up. -/
theorem a_follow_on_moves_the_record_it_names :
    let armed := [.call "startFive" 0 blankRow (atTime 0), .call "startFive" 5 blankRow (atTime 0)]
    let delivered := worldAt jobs (runOf (armed ++ [.deliver 0 blankRow (atTime 10)])) 3
    let gaveUp := worldAt jobs (runOf (armed ++ [.giveUp 0 blankRow (atTime 0)])) 3
    (delivered.records "Job" 0).map (· statusField) = some "On" ∧
      (delivered.records "Job" 5).map (· statusField) = some "Landed" ∧
      (gaveUp.records "Job" 0).map (· statusField) = some "On" ∧
      (gaveUp.records "Job" 5).map (· statusField) = some "Abandoned" := by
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
    ¬ (Rule.liveness "Job" (.equal (.read .record statusField) (.literal "On"))
        (.equal (.read .record statusField) (.literal "Landed")) none).HoldsOnEveryRun jobs := by
  intro holds
  have nothingQueued : EverythingQueuedEnds jobs startQuietly := by
    refine everything_ends_if_nothing_is_ever_queued fun n => ?_
    match n with
    | 0 => rfl
    | n + 1 =>
      rw [idling_changes_nothing starting_quietly_then_idles (n + 1) (by omega)]
      rfl
  obtain ⟨m, atLeast, later, stored, arrived⟩ := holds startQuietly nothingQueued 1 0 _ rfl (by decide)
  rw [idling_changes_nothing starting_quietly_then_idles m atLeast] at stored
  have sameRow : some (applyEffects (firstMoveWith "quiet" []).effects
      (moveView noteStartsAtThree blankRow (atTime 0)) noteStartsAtThree) = some later := stored
  cases sameRow
  revert arrived
  decide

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
