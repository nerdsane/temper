import Explorer.AllTogether
import Explorer.Footprints

/-!
# Examples: the assumptions can be met, and dropping one loses a violation

An assumption nothing can meet would make a theorem say nothing, so the first part meets all of them
at once on a small system and counts the states each shortcut saves. The second part takes the
assumptions one at a time and shows a real violation lost, or made up, without it.

Everything here is computed by Lean's kernel (`decide`, with no compiled code): it runs the same
`search` the theorems are about.
-/

namespace Explorer.Examples

/-- Two records of one type and a third record of another type, each done or not. -/
abbrev Flags := Bool × Bool × Bool

/-- Each move finishes one record. -/
inductive Flag
  | one | two | third
  deriving DecidableEq

def setFlag : Flags → Flag → Option Flags
  | (a, b, c), .one => if a then none else some (true, b, c)
  | (a, b, c), .two => if b then none else some (a, true, c)
  | (a, b, c), .third => if c then none else some (a, b, true)

def nothingDone : Flags := (false, false, false)

def flags : System Flags Flag where
  initial := [nothingDone]
  moves _ := [.one, .two, .third]
  step := setFlag

theorem step_flags {before after : Flags} {move : Flag} :
    Step flags before move after ↔ setFlag before move = some after := by
  cases move <;> simp [Step, flags]

/-- The rule: the two records of one type are not both done. -/
def bothDone (state : Flags) : Bool := state.1 && state.2.1

/-- A rule nothing breaks, to count every state a search stores. -/
def nothingBad (_ : Flags) : Bool := false

/-- A hash table where every state collides: the worst hash function there is. -/
def worstTable : Store Flags (Nat → List Flags) := hashTable id fun _ => 0

theorem worstTable_is_lawful : worstTable.Lawful := hashTable_is_lawful _ fun _ _ same => same

/-- Swaps the two records of one type, or doesn't. -/
def swapRecords (swap : Bool) (state : Flags) : Flags :=
  if swap then (state.2.1, state.1, state.2.2) else state

def swapFlag (swap : Bool) : Flag → Flag
  | .one => if swap then .two else .one
  | .two => if swap then .one else .two
  | .third => .third

/-- The canonical form: a done record comes second. -/
def sorted (state : Flags) : Flags :=
  if state.1 && !state.2.1 then (state.2.1, state.1, state.2.2) else state

/-- One order: finish the third record, then the other two in either order. -/
def thirdFirst (state : Flags) (move : Flag) : Bool := state.2.2 || move == .third

def thirdRank (state : Flags) : Nat := if state.2.2 then 0 else 1

/-! ## Every assumption can be met -/

theorem flags_renamings_are_harmless :
    RenamingsAreHarmless flags bothDone sorted swapRecords swapFlag where
  renamed_initial := by
    intro swap state member
    simp only [flags, nothingDone, List.mem_singleton] at member ⊢
    subst member
    cases swap <;> rfl
  renamed_step := by
    rintro swap ⟨a, b, c⟩ move after step
    rw [step_flags] at step ⊢
    cases swap <;> cases move <;> cases a <;> cases b <;> cases c <;> simp [setFlag] at step <;>
      subst step <;> rfl
  rule_ignores_renaming := by
    rintro swap ⟨a, b, c⟩
    cases swap <;> cases a <;> cases b <;> rfl
  canon_is_a_renaming := by
    rintro ⟨a, b, c⟩
    cases a <;> cases b
    · exact ⟨false, rfl⟩
    · exact ⟨false, rfl⟩
    · exact ⟨true, rfl⟩
    · exact ⟨false, rfl⟩
  canon_ignores_renaming := by
    rintro swap ⟨a, b, c⟩
    cases swap <;> cases a <;> cases b <;> rfl

theorem thirdFirst_ignores_renaming (swap : Bool) (state : Flags) (move : Flag) :
    thirdFirst (swapRecords swap state) (swapFlag swap move) = thirdFirst state move := by
  obtain ⟨a, b, c⟩ := state
  cases swap <;> cases move <;> rfl

theorem third_is_independent (move : Flag) (notThird : move ≠ .third) :
    Independent flags bothDone move .third where
  swap := by
    rintro ⟨a, b, c⟩ middle last first second
    rw [step_flags] at first second
    cases move
    · cases a <;> cases c <;> simp [setFlag] at first <;> subst first <;> simp [setFlag] at second <;>
        subst second <;> exact ⟨_, step_flags.mpr rfl, step_flags.mpr rfl⟩
    · cases b <;> cases c <;> simp [setFlag] at first <;> subst first <;> simp [setFlag] at second <;>
        subst second <;> exact ⟨_, step_flags.mpr rfl, step_flags.mpr rfl⟩
    · exact absurd rfl notThird
  diamond := by
    rintro ⟨a, b, c⟩ afterMove afterThird first second
    rw [step_flags] at first second
    cases move
    · cases a <;> cases c <;> simp [setFlag] at first second <;> subst first <;> subst second <;>
        exact ⟨_, step_flags.mpr rfl, step_flags.mpr rfl⟩
    · cases b <;> cases c <;> simp [setFlag] at first second <;> subst first <;> subst second <;>
        exact ⟨_, step_flags.mpr rfl, step_flags.mpr rfl⟩
    · exact absurd rfl notThird
  oneUnseen := by
    refine Or.inr ?_
    rintro ⟨a, b, c⟩ after step
    rw [step_flags] at step
    cases c <;> simp [setFlag] at step
    subst step
    rfl

theorem flags_safe_to_defer : SafeToDefer flags bothDone thirdFirst thirdRank 1 where
  independent := by
    intro state _ _ _ deferred move member other isTried
    have moveDeferred := deferred move member
    simp only [thirdFirst, Bool.or_eq_false_iff, beq_eq_false_iff_ne, ne_eq] at moveDeferred
    simp only [thirdFirst, moveDeferred.1, Bool.false_or, beq_iff_eq] at isTried
    subst isTried
    exact third_is_independent move moveDeferred.2
  triesSomething := by
    rintro ⟨a, b, c⟩ move after step
    cases c
    · exact ⟨.third, (a, b, true), rfl, step_flags.mpr rfl⟩
    · exact ⟨move, after, rfl, step⟩
  deferringEnds := by
    rintro ⟨a, b, c⟩ other next move after isTried stepOther isDeferred _
    cases c
    · have : other = .third := by simpa [thirdFirst] using isTried
      subst this
      rw [step_flags] at stepOther
      simp [setFlag] at stepOther
      subst stepOther
      simp [thirdRank]
    · simp [thirdFirst] at isDeferred
  rankBounded := by
    intro state
    simp only [thirdRank]
    split <;> omega

/-! ## How a search ended -/

variable {State Move : Type}

/-- Which way a search ended, without its run. -/
inductive Ended
  | found | exhausted | hitDepthBound | ranOutOfBudget
  deriving DecidableEq

def ended (report : Report State Move) : Ended :=
  match report.ending with
  | .foundViolation _ => .found
  | .exhausted => .exhausted
  | .hitDepthBound => .hitDepthBound
  | .ranOutOfBudget => .ranOutOfBudget

def stored (report : Report State Move) : Nat := report.visited.length

/-- Room for every state of these small systems, at any depth. -/
def roomy : Bounds := ⟨10, 100⟩

/-! ## What each shortcut saves -/

/-- Stored by a full search, renaming, one order, and both: 8, 6, 5 and 4 states of the same system.
Each search ends exhausted, and only the first stored everything. -/
theorem shortcuts_save_states :
    stored (search flags worstTable nothingBad roomy) = 8 ∧
    stored (search (flags.canonically sorted) worstTable nothingBad roomy) = 6 ∧
    stored (search (flags.tryingOnly thirdFirst) worstTable nothingBad roomy) = 5 ∧
    stored (search (flags.withShortcuts thirdFirst sorted) worstTable nothingBad roomy) = 4 := by
  decide

/-- All the shortcuts on, and the violation is still found. -/
theorem all_shortcuts_find_this_violation :
    ended (search (flags.withShortcuts thirdFirst sorted) worstTable bothDone roomy) = .found := by
  decide

/-- The assumptions of `all_shortcuts_report_truly`, all met at once on this system. -/
theorem all_shortcuts_are_justified_here (bounds : Bounds) :
    (search (flags.withShortcuts thirdFirst sorted) (hashTable id fun _ => 0) bothDone
      bounds).IsTrueWithAllShortcuts flags bothDone 1 :=
  all_shortcuts_report_truly (Renaming := Bool) (rename := swapRecords) (renameMove := swapFlag)
    (encode := id) (hash := fun _ => 0) (fun _ _ same => same)
    (harmless_trying_only flags_renamings_are_harmless thirdFirst_ignores_renaming)
    flags_safe_to_defer bounds

/-! ## One order moves a violation deeper, even with every assumption met -/

/-- **Depth under one order is not real depth.** `flags_safe_to_defer` holds, so nothing is lost in the
end. Yet a real violation two moves away is found by a full search to depth 2, missed by a reduced
search to depth 2, and found by a reduced search to depth 3. A report of "explored to depth 2" with
this shortcut says nothing about two real moves. -/
theorem one_order_moves_a_violation_deeper :
    ended (search flags worstTable bothDone ⟨2, 100⟩) = .found ∧
    ended (search (flags.tryingOnly thirdFirst) worstTable bothDone ⟨2, 100⟩) = .hitDepthBound ∧
    ended (search (flags.tryingOnly thirdFirst) worstTable bothDone ⟨3, 100⟩) = .found := by
  decide

/-! ## Dropping an assumption loses a violation -/

/-- A state with records `one` and `two` done, and a real run to it. -/
theorem both_done_is_reachable : Reachable flags (true, true, false) :=
  ⟨2, nothingDone, by simp [flags], [.one, .two], rfl, rfl⟩

/-- A hash that puts every state breaking the rule in the bucket of the initial state. -/
def collidesWithStart (state : Flags) : Nat :=
  if bothDone state then 0
  else (if state.1 then 4 else 0) + (if state.2.1 then 2 else 0) + (if state.2.2 then 1 else 0)

/-- **Hashing: comparing fingerprints instead of states.** The same hash, two stores. The table finds
the violation and the fingerprints report a clean, exhausted search, though a real run reaches it. -/
theorem fingerprints_can_lose_a_violation :
    ended (search flags (hashTable id collidesWithStart) bothDone roomy) = .found ∧
    ended (search flags (fingerprints collidesWithStart) bothDone roomy) = .exhausted ∧
    Reachable flags (true, true, false) ∧ bothDone (true, true, false) = true :=
  ⟨by decide, by decide, both_done_is_reachable, rfl⟩

/-- Record `one` done and record `two` not: this singles out a record. -/
def oneButNotTwo (state : Flags) : Bool := state.1 && !state.2.1

/-- **Renaming: a rule that singles out a record.** It fails `rule_ignores_renaming`. The canonical
search never stores the state that breaks it, and ends clean and exhausted. -/
theorem rule_that_singles_out_a_record_loses_a_violation :
    ended (search (flags.canonically sorted) worstTable oneButNotTwo roomy) = .exhausted ∧
    Reachable flags (true, false, false) ∧ oneButNotTwo (true, false, false) = true :=
  ⟨by decide, ⟨1, nothingDone, by simp [flags], [.one], rfl, rfl⟩, rfl⟩

/-- The same records, where the app never runs move `two`. -/
def twoNeverRuns : System Flags Flag where
  initial := [nothingDone]
  moves _ := [.one, .third]
  step := setFlag

/-- Nothing ever finishes record `two` here. -/
theorem two_never_done {count : Nat} {state : Flags} (reached : Reaches twoNeverRuns count state) :
    state.2.1 = false := by
  induction count generalizing state with
  | zero =>
    have := reaches_zero.mp reached
    simp only [twoNeverRuns, nothingDone, List.mem_singleton] at this
    subst this
    rfl
  | succ count ih =>
    obtain ⟨⟨a, b, c⟩, move, reachedBefore, listed, step⟩ := reaches_succ.mp reached
    have before : b = false := ih reachedBefore
    subst before
    simp only [twoNeverRuns] at step listed
    cases move
    · cases a <;> simp [setFlag] at step
      subst step
      rfl
    · simp at listed
    · cases c <;> simp [setFlag] at step
      subst step
      rfl

/-- **Renaming: an app that singles out a record.** It fails `renamed_step`, and the canonical search
makes up a violation: it reports one no real run reaches. -/
theorem step_that_singles_out_a_record_makes_up_a_violation :
    ended (search (twoNeverRuns.canonically sorted) worstTable bothDone roomy) = .found ∧
    ∀ state, Reachable twoNeverRuns state → bothDone state = false := by
  refine ⟨by decide, ?_⟩
  rintro state ⟨count, reached⟩
  simp [bothDone, two_never_done reached]

/-- One order: record `one` before record `two`. -/
def oneBeforeTwo (state : Flags) (move : Flag) : Bool := move != .two || state.1

/-- Record `two` done before record `one`. -/
def twoBeforeOne (state : Flags) : Bool := state.2.1 && !state.1

/-- **One order: two moves that both write what the rule reads.** They fail `oneUnseen`, the clause
"nor both write records that one rule reads". The order tried never passes through the state that
breaks the rule, and ends clean and exhausted. -/
theorem both_writing_what_the_rule_reads_loses_a_violation :
    ended (search (flags.tryingOnly oneBeforeTwo) worstTable twoBeforeOne roomy) = .exhausted ∧
    Reachable flags (false, true, false) ∧ twoBeforeOne (false, true, false) = true :=
  ⟨by decide, ⟨1, nothingDone, by simp [flags], [.two], rfl, rfl⟩, rfl⟩

/-- As `setFlag`, but move `two` reads record `one`: it runs only while `one` isn't done. -/
def setFlagReadingOne : Flags → Flag → Option Flags
  | (true, _, _), .two => none
  | state, move => setFlag state move

def twoReadsOne : System Flags Flag where
  initial := [nothingDone]
  moves _ := [.one, .two, .third]
  step := setFlagReadingOne

def twoDone (state : Flags) : Bool := state.2.1

/-- **One order: a move that reads what the other writes.** They fail `swap`, the clause "neither write
nor read each other's records". Running `one` first stops `two`, and the violation is lost. -/
theorem reading_what_the_other_writes_loses_a_violation :
    ended (search (twoReadsOne.tryingOnly oneBeforeTwo) worstTable twoDone roomy) = .exhausted ∧
    Reachable twoReadsOne (false, true, false) ∧ twoDone (false, true, false) = true :=
  ⟨by decide, ⟨1, nothingDone, by simp [twoReadsOne], [.two], rfl, rfl⟩, rfl⟩

/-- As `setFlag`, but the third move does nothing and can always run. -/
def setFlagWithTick : Flags → Flag → Option Flags
  | state, .third => some state
  | state, move => setFlag state move

def ticking : System Flags Flag where
  initial := [nothingDone]
  moves _ := [.third, .two]
  step := setFlagWithTick

/-- Always tick, and put everything else off. -/
def alwaysTick (_ : Flags) (move : Flag) : Bool := move == .third

/-- **One order: deferring for ever.** A tick that always runs, tried ahead of everything, fails
`deferringEnds`. The search sees nothing new after one tick and ends clean and exhausted, with the move
that breaks the rule never tried. -/
theorem deferring_for_ever_loses_a_violation :
    ended (search (ticking.tryingOnly alwaysTick) worstTable twoDone roomy) = .exhausted ∧
    Reachable ticking (false, true, false) ∧ twoDone (false, true, false) = true :=
  ⟨by decide, ⟨1, nothingDone, by simp [ticking], [.two], rfl, rfl⟩, rfl⟩

/-! ## S-VERIFY-04's rule about records can be met -/

/-- The same records as a map from record to value, each move reading and writing only its own. -/
def setRecord (state : Flag → Bool) (move : Flag) : Option (Flag → Bool) :=
  if state move then none else some fun record => if record = move then true else state record

def records : System (Flag → Bool) Flag where
  initial := [fun _ => false]
  moves _ := [.one, .two, .third]
  step := setRecord

def ownRecord : Footprint Flag Flag where
  reads move record := record = move
  writes move record := record = move

theorem records_keep_to_footprint : KeepsToFootprint records ownRecord where
  writes_only := by
    intro before move after step record notWritten
    obtain ⟨_, step⟩ := step
    simp only [records, setRecord] at step
    split at step
    · simp at step
    · simp only [Option.some.injEq] at step
      subst step
      simp only [ownRecord] at notWritten
      simp [notWritten]
  reads_only := by
    intro before move after other step same
    obtain ⟨listed, step⟩ := step
    have sameOwn : other move = before move := same move rfl
    simp only [records, setRecord] at step
    split at step
    · simp at step
    · rename_i notDone
      simp only [Option.some.injEq] at step
      subst step
      refine ⟨fun record => if record = move then true else other record, ⟨listed, ?_⟩, ?_⟩
      · simp [records, setRecord, sameOwn, notDone]
      · intro record written
        simp only [ownRecord] at written
        simp [written]

/-- With a rule that reads only record `one`, moves `one` and `third` meet the rule of S-VERIFY-04, and
so are independent. -/
theorem record_moves_are_independent :
    Independent records (fun state => state .one) .one .third :=
  independent_of_may_try_one_order records_keep_to_footprint (ruleReads := fun record => record = .one)
    (fun _ _ same => same .one rfl)
    { one_writes_not_read := by simp [ownRecord]
      other_writes_not_read := by simp [ownRecord]
      no_shared_write := by simp [ownRecord]
      not_both_seen := Or.inr (by simp [ownRecord]) }

end Explorer.Examples
