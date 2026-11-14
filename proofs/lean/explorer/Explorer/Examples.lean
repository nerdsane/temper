import Explorer.AllTogether
import Explorer.Footprints

/-!
# Examples: the assumptions can be met

An assumption nothing can meet would make a theorem say nothing, so this file meets them all, on one
small system, and counts the states each shortcut saves. `Explorer/Counterexamples.lean` takes the
assumptions one at a time and shows an actual violation lost, or made up, without it.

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

/-- What the app declares: one action for finishing a record of the first type, whichever record it
is, and one for the third record. A move is an action on some records. -/
inductive FlagAction
  | finishOfTwo | finishThird
  deriving DecidableEq

def actionOfFlag : Flag → FlagAction
  | .one | .two => .finishOfTwo
  | .third => .finishThird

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

/-- A hash table where every state collides: the worst hash function there is. It counts no bytes, so
only a state budget can stop a search over it. -/
def worstTable : Store Flags (Nat → List Flags) := hashTable id (fun _ => 0) fun _ => 0

theorem worstTable_is_lawful : worstTable.Lawful :=
  hashTable_is_lawful _ _ fun _ _ same => same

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

/-- Everything the search needs to undo a swap: it undoes itself, and two swaps cancel. -/
def swaps : RenamingKit Flags Flag Bool where
  all := [false, true]
  rename := swapRecords
  renameMove := swapFlag
  undo swap := swap
  andThen one other := xor one other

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

theorem swaps_undo : RenamingsUndo swaps sorted where
  undo_after := by
    rintro swap ⟨a, b, c⟩
    cases swap <;> rfl
  undo_before := by
    rintro swap ⟨a, b, c⟩
    cases swap <;> rfl
  andThen_renames := by
    rintro one other ⟨a, b, c⟩
    cases one <;> cases other <;> rfl
  canon_is_listed := by
    rintro ⟨a, b, c⟩
    cases a <;> cases b
    · exact ⟨false, by simp [swaps], rfl⟩
    · exact ⟨false, by simp [swaps], rfl⟩
    · exact ⟨true, by simp [swaps], rfl⟩
    · exact ⟨false, by simp [swaps], rfl⟩

theorem action_ignores_swaps (swap : Bool) (move : Flag) :
    actionOfFlag (swapFlag swap move) = actionOfFlag move := by
  cases swap <;> cases move <;> rfl

theorem thirdFirst_ignores_renaming (swap : Bool) (state : Flags) (move : Flag) :
    thirdFirst (swapRecords swap state) (swapFlag swap move) = thirdFirst state move := by
  obtain ⟨a, b, c⟩ := state
  cases swap <;> cases move <;> rfl

theorem third_is_independent {bad : Flags → Bool} (thirdUnseen : ∀ a b, bad (a, b, true) = bad (a, b, false))
    (move : Flag) (notThird : move ≠ .third) :
    Independent flags bad move .third where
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
    exact thirdUnseen a b

/-- `thirdFirst` is safe for any rule that doesn't read the third record. -/
theorem thirdFirst_is_safe {bad : Flags → Bool} (thirdUnseen : ∀ a b, bad (a, b, true) = bad (a, b, false)) :
    SafeToDefer flags bad thirdFirst thirdRank 1 where
  independent := by
    intro state _ _ _ deferred move member other isTried
    have moveDeferred := deferred move member
    simp only [thirdFirst, Bool.or_eq_false_iff, beq_eq_false_iff_ne, ne_eq] at moveDeferred
    simp only [thirdFirst, moveDeferred.1, Bool.false_or, beq_iff_eq] at isTried
    subst isTried
    exact third_is_independent thirdUnseen move moveDeferred.2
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

theorem flags_safe_to_defer : SafeToDefer flags bothDone thirdFirst thirdRank 1 :=
  thirdFirst_is_safe fun _ _ => rfl

/-! ## How a search ended -/

variable {State Move : Type}

/-- Which way a search ended, without its run. -/
inductive Ended
  | found | exhausted | hitDepthBound | ranOutOfStates | ranOutOfBytes | defect
  deriving DecidableEq

def ended (report : Report State Move) : Ended :=
  match report.ending with
  | .foundViolation _ => .found
  | .exhausted => .exhausted
  | .hitDepthBound => .hitDepthBound
  | .ranOutOfBudget (.states _) => .ranOutOfStates
  | .ranOutOfBudget .bytesPerState => .ranOutOfBytes
  | .checkerDefect _ => .defect

def stored (report : Report State Move) : Nat := report.visited.length

/-- The budget a report names, if it ran out of one. -/
def budgetNamed (report : Report State Move) : Option BudgetKind :=
  match report.ending with
  | .ranOutOfBudget kind => some kind
  | _ => none

/-- The defect a report names, if it ended in one. -/
def defectNamed (report : Report State Move) : Option Defect :=
  match report.ending with
  | .checkerDefect defect => some defect
  | _ => none

/-- A depth, and room for every state of these small systems. `worstTable` counts no bytes, so one
byte per state is room enough. -/
def upTo (depth : Nat) : Bounds := ⟨depth, 100, .perRule, 1⟩

def roomy : Bounds := upTo 10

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

/-! ## The search's theorems, with their assumptions met -/

def everyFlags : List Flags :=
  [(false, false, false), (false, false, true), (false, true, false), (false, true, true),
   (true, false, false), (true, false, true), (true, true, false), (true, true, true)]

theorem every_flags_listed (state : Flags) : state ∈ everyFlags := by
  obtain ⟨a, b, c⟩ := state
  cases a <;> cases b <;> cases c <;> simp [everyFlags]

/-- `worstTable` counts no bytes, so any state has room at one byte each. -/
theorem worstTable_has_room (states : List Flags) : worstTable.RoomForBytes 1 states := by
  intro chosen someStored _ _
  have : 0 < chosen.length := List.length_pos_iff.mpr someStored
  simpa [worstTable, hashTable] using this

theorem both_done_within_two : WithinMoves flags 2 (true, true, false) :=
  ⟨2, Nat.le_refl _, nothingDone, by simp [flags], [.one, .two], rfl, rfl⟩

/-- `search_finds_a_violation_within_its_bounds`, every assumption met. -/
theorem search_finds_this_violation :
    ∃ trail, (search flags worstTable bothDone ⟨2, 8, .perRule, 1⟩).ending = .foundViolation trail :=
  search_finds_a_violation_within_its_bounds worstTable_is_lawful both_done_within_two rfl
    (Nat.le_refl _) (statesWithin := everyFlags) (fun other _ => every_flags_listed other) (by decide)
    (worstTable_has_room _)

/-- `search_decides_a_finite_system`, every assumption met. -/
theorem search_decides_this_system :
    (search flags worstTable nothingBad ⟨8, 8, .perRule, 1⟩).ending = .exhausted :=
  (search_decides_a_finite_system (bad := nothingBad) worstTable_is_lawful (bounds := ⟨8, 8, .perRule, 1⟩)
    (all := everyFlags) (fun state _ => every_flags_listed state) (by decide) (by decide)
    (worstTable_has_room _)).2.mpr fun _ _ => rfl

/-! ## What admission runs -/

/-- With renaming on, every assumption of `explore_report_is_true` is met here. -/
theorem explore_is_justified_here (bounds : Bounds) :
    (explore flags worstTable bothDone bounds sorted swaps).IsTrueOfTheRealSystem flags worstTable bothDone
      sorted bounds :=
  explore_report_is_true worstTable_is_lawful flags_renamings_are_harmless swaps_undo bounds

/-- `explore_finds_a_violation_within_its_bounds`, every assumption met. -/
theorem explore_finds_this_violation :
    ∃ trail, (explore flags worstTable bothDone ⟨2, 8, .perRule, 1⟩ sorted swaps).ending =
      .foundViolation trail :=
  explore_finds_a_violation_within_its_bounds worstTable_is_lawful flags_renamings_are_harmless
    swaps_undo both_done_within_two rfl (Nat.le_refl _) (statesWithin := everyFlags)
    (fun other _ => every_flags_listed other) (by decide) (worstTable_has_room _)

/-- With renaming off, `explore_report_is_true` holds too, which is the search the checks cross-check
against. -/
theorem explore_with_renaming_off_is_justified (bounds : Bounds) :
    (explore flags worstTable bothDone bounds id noRenaming).IsTrueOfTheRealSystem flags worstTable
      bothDone id bounds :=
  explore_report_is_true worstTable_is_lawful noRenaming_is_harmless noRenaming_undoes bounds

/-- **The run undoing the renamings gives is the actual one.** The canonical search reaches the violation
by `one`, then `one` again on the renamed state. The run `explore` prints is `one`, then `two`, and the
actual step takes it. `Examples.stored_trail_does_not_replay` is what happens without undoing them. -/
theorem explore_prints_a_run_the_real_step_takes :
    (match (explore flags worstTable bothDone roomy sorted swaps).ending with
      | .foundViolation trail => (trail.run, replay flags trail.start trail.run)
      | _ => ([], none)) = ([.one, .two], some (true, true, false)) := by
  decide

/-- The line of what admission runs, on the action each move belongs to. Nothing here is never enabled. -/
theorem explore_prints_this_line :
    (explore flags worstTable nothingBad roomy sorted swaps).neverEnabled flags actionOfFlag
      [.finishOfTwo, .finishThird] = [] := by
  decide

/-! ## One order and all three at once -/

/-- The assumptions of `all_shortcuts_report_truly`, all met at once on this system. -/
theorem all_shortcuts_are_justified_here (bounds : Bounds) :
    (search (flags.withShortcuts thirdFirst sorted) (hashTable id (fun _ => 0) fun _ => 0) bothDone
      bounds).IsTrueWithAllShortcuts flags bothDone 1 :=
  all_shortcuts_report_truly (Renaming := Bool) (rename := swapRecords) (renameMove := swapFlag)
    (encode := id) (hash := fun _ => 0) (bytes := fun _ => 0) (fun _ _ same => same)
    (harmless_trying_only flags_renamings_are_harmless thirdFirst_ignores_renaming)
    flags_safe_to_defer bounds

/-- `all_shortcuts_find_a_violation`, every assumption met. -/
theorem all_shortcuts_find_this_violation_by_theorem :
    ∃ trail, (search (flags.withShortcuts thirdFirst sorted) (hashTable id (fun _ => 0) fun _ => 0)
      bothDone ⟨4, 8, .perRule, 1⟩).ending = .foundViolation trail :=
  all_shortcuts_find_a_violation (Renaming := Bool) (rename := swapRecords) (renameMove := swapFlag)
    (encode := id) (hash := fun _ => 0) (bytes := fun _ => 0) (fun _ _ same => same)
    (harmless_trying_only flags_renamings_are_harmless thirdFirst_ignores_renaming)
    flags_safe_to_defer both_done_within_two rfl (by decide) (statesWithin := everyFlags)
    (fun other _ => every_flags_listed other) (by decide) (worstTable_has_room _)

theorem nothingBad_one_order_is_safe : SafeToDefer flags nothingBad thirdFirst thirdRank 1 :=
  thirdFirst_is_safe fun _ _ => rfl

/-- The line under one order, with `nothingBad_one_order_is_safe` meeting what
`one_order_never_enabled_is_exact_when_exhausted` assumes. -/
theorem one_order_prints_this_line :
    (search (flags.tryingOnly thirdFirst) worstTable nothingBad roomy).neverEnabled flags actionOfFlag
      [.finishOfTwo, .finishThird] = [] := by
  decide

/-! ## One order moves a violation deeper, even with every assumption met -/

/-- **Depth under one order is not actual depth.** `flags_safe_to_defer` holds, so nothing is lost in the
end. Yet an actual violation two moves away is found by a full search to depth 2, missed by a reduced
search to depth 2, and found by a reduced search to depth 3. A report of "explored to depth 2" with
this shortcut says nothing about two actual moves. -/
theorem one_order_moves_a_violation_deeper :
    ended (search flags worstTable bothDone (upTo 2)) = .found ∧
    ended (search (flags.tryingOnly thirdFirst) worstTable bothDone (upTo 2)) = .hitDepthBound ∧
    ended (search (flags.tryingOnly thirdFirst) worstTable bothDone (upTo 3)) = .found := by
  decide

/-- The rule: record `one` is not done. -/
def oneDone (state : Flags) : Bool := state.1

theorem oneDone_one_order_is_safe : SafeToDefer flags oneDone thirdFirst thirdRank 1 :=
  thirdFirst_is_safe fun _ _ => rfl

/-- **`count * (maxRank + 1)` can't be lowered in general.** With every assumption met, at `maxRank` 1, a
violation one move away is missed by a reduced search to depth 1 and found by one to depth 2, which is
`1 * (1 + 1)`. This shows the formula is reached here, and doesn't say it is reached at every `count`
and `maxRank`. -/
theorem one_order_moves_a_violation_one_level_deeper :
    ended (search flags worstTable oneDone (upTo 1)) = .found ∧
    ended (search (flags.tryingOnly thirdFirst) worstTable oneDone (upTo 1)) = .hitDepthBound ∧
    ended (search (flags.tryingOnly thirdFirst) worstTable oneDone (upTo 2)) = .found := by
  decide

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

/-- The rule: records `one` and `two` are not both done. -/
def bothDoneOnRecords (state : Flag → Bool) : Bool := state .one && state .two

def recordsTheRuleReads (record : Flag) : Prop := record = .one ∨ record = .two

/-- One order on the map of records: the third record first. -/
def thirdFirstOnRecords (state : Flag → Bool) (move : Flag) : Bool := state .third || move == .third

theorem bothDoneOnRecords_reads : RuleReads bothDoneOnRecords recordsTheRuleReads := by
  intro one other same
  simp only [bothDoneOnRecords, same .one (Or.inl rfl), same .two (Or.inr rfl)]

theorem thirdFirstOnRecords_allowed (state : Flag → Bool) (move other : Flag)
    (deferred : thirdFirstOnRecords state move = false)
    (isTried : thirdFirstOnRecords state other = true) :
    MayTryOneOrder ownRecord recordsTheRuleReads move other := by
  simp only [thirdFirstOnRecords, Bool.or_eq_false_iff, beq_eq_false_iff_ne, ne_eq] at deferred
  simp only [thirdFirstOnRecords, deferred.1, Bool.false_or, beq_iff_eq] at isTried
  subst isTried
  have different := deferred.2
  exact {
    one_writes_not_read := by
      intro record written read
      simp only [ownRecord] at written read
      exact different (written.symm.trans read)
    other_writes_not_read := by
      intro record written read
      simp only [ownRecord] at written read
      exact different (read.symm.trans written)
    no_shared_write := by
      intro record written other
      simp only [ownRecord] at written other
      exact different (written.symm.trans other)
    not_both_seen := Or.inr (by
      intro record written seen
      simp only [ownRecord] at written
      subst written
      rcases seen with h | h <;> cases h) }

/-- **S-VERIFY-04's rule, all the way to a whole `SafeToDefer`.** Its first field comes from the rule
about records, through `independent_runs_of_may_try_one_order`. -/
theorem records_safe_to_defer :
    SafeToDefer records bothDoneOnRecords thirdFirstOnRecords
      (fun state => if state .third then 0 else 1) 1 where
  independent := independent_runs_of_may_try_one_order records_keep_to_footprint
    bothDoneOnRecords_reads thirdFirstOnRecords_allowed
  triesSomething := by
    intro state move after step
    by_cases done : state .third
    · exact ⟨move, after, by simp [thirdFirstOnRecords, done], step⟩
    · exact ⟨.third, fun record => if record = .third then true else state record,
        by simp [thirdFirstOnRecords], by simp [records], by simp [records, setRecord, done]⟩
  deferringEnds := by
    intro state other next move after isTried stepOther isDeferred _
    simp only [thirdFirstOnRecords, Bool.or_eq_false_iff] at isDeferred
    simp only [thirdFirstOnRecords, isDeferred.1, Bool.false_or, beq_iff_eq] at isTried
    subst isTried
    obtain ⟨_, step⟩ := stepOther
    simp only [records, setRecord, isDeferred.1] at step
    simp at step
    subst step
    simp [isDeferred.1]
  rankBounded := by
    intro state
    split <;> omega

end Explorer.Examples
