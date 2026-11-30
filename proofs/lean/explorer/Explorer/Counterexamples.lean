import Explorer.Examples

/-!
# Counterexamples: what goes wrong without each assumption, and where a tempting claim is false

Each theorem here takes a system that drops one assumption, or a line a report might print, and shows
what goes wrong: an actual violation lost, one made up, or a printed line that isn't so. A proof that
breaks without an assumption shows the proof used it. These show the claim itself would be false.
-/

namespace Explorer.Examples

/-! ## Dropping an assumption loses a violation -/

/-- A state with records `one` and `two` done, and an actual run to it. -/
theorem both_done_is_reachable : Reachable flags (true, true, false) :=
  ⟨2, nothingDone, by simp [flags], [.one, .two], rfl, rfl⟩

/-- A hash that puts every state breaking the rule in the bucket of the initial state. -/
def collidesWithStart (state : Flags) : Nat :=
  if bothDone state then 0
  else (if state.1 then 4 else 0) + (if state.2.1 then 2 else 0) + (if state.2.2 then 1 else 0)

/-- **Hashing: comparing fingerprints instead of states.** The same hash, two stores. The table finds
the violation and the fingerprints report a clean, exhausted search, though an actual run reaches it. -/
theorem fingerprints_can_lose_a_violation :
    ended (search flags (hashTable id collidesWithStart fun _ => 0) bothDone roomy) = .found ∧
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
makes up a violation: it reports one no actual run reaches. -/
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

/-! ## The "never enabled" line, per move, under renaming -/

/-- Only a done record can promote the other one. Move `one` needs `(true, false, _)`, and move `two`
needs `(false, true, _)`. -/
def promoteStep : Flags → Flag → Option Flags
  | (true, false, c), .one => some (true, true, c)
  | (false, true, c), .two => some (true, true, c)
  | _, _ => none

def promote : System Flags Flag where
  initial := [(true, false, false), (false, true, false)]
  moves _ := [.one, .two]
  step := promoteStep

theorem promote_renamings_are_harmless :
    RenamingsAreHarmless promote nothingBad sorted swapRecords swapFlag where
  renamed_initial := by
    intro swap state member
    simp only [promote, List.mem_cons, List.not_mem_nil, or_false] at member ⊢
    rcases member with rfl | rfl <;> cases swap <;> simp [swapRecords]
  renamed_step := by
    rintro swap ⟨a, b, c⟩ move after ⟨listed, step⟩
    cases move
    · cases a <;> cases b <;> simp [promote, promoteStep] at step
      subst step
      cases swap
      · exact ⟨by simp [promote, swapFlag], rfl⟩
      · exact ⟨by simp [promote, swapFlag], rfl⟩
    · cases a <;> cases b <;> simp [promote, promoteStep] at step
      subst step
      cases swap
      · exact ⟨by simp [promote, swapFlag], rfl⟩
      · exact ⟨by simp [promote, swapFlag], rfl⟩
    · simp [promote] at listed
  rule_ignores_renaming := by intro _ _; rfl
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

/-- The search's report on `promote`, with renaming on and nothing to stop it. -/
def promoteReport : Report Flags Flag := search (promote.canonically sorted) worstTable nothingBad roomy

/-- **Per move, the line would be false.** Every assumption of renaming is met, the search ends
exhausted, and a line per move prints `one` as never enabled. Yet `one` runs in an initial state of the
actual system. Only `two` runs on what is stored, since `(true, false, _)` is stored as its twin. -/
theorem move_by_move_line_would_be_false_under_renaming :
    ended promoteReport = .exhausted ∧
    promoteReport.neverEnabled promote id [.one, .two] = [.one] ∧
    (true, false, false) ∈ promote.initial ∧
      Step promote (true, false, false) .one (true, true, false) :=
  ⟨by decide, by decide, by simp [promote], by simp [promote], rfl⟩

/-- **Per action, as the Rust prints it, the line is right.** `one` and `two` are one action, which is
enabled, and the only action on the list is the one nothing runs. -/
theorem action_line_is_true_under_renaming :
    promoteReport.neverEnabled promote actionOfFlag [.finishOfTwo, .finishThird] = [.finishThird] := by
  decide

/-- The same line by the theorem: every assumption of `never_enabled_is_exact_up_to_renaming` is met. -/
theorem action_line_is_exact_by_theorem (action : FlagAction) :
    action ∈ promoteReport.neverEnabled promote actionOfFlag [.finishOfTwo, .finishThird] ↔
      action ∈ [FlagAction.finishOfTwo, .finishThird] ∧
        ∀ state, WithinMoves promote promoteReport.depthReached state →
          ∀ move after, Step promote state move after → actionOfFlag move ≠ action :=
  never_enabled_is_exact_up_to_renaming worstTable_is_lawful promote_renamings_are_harmless roomy
    action_ignores_swaps _ action

/-! ## A run through canonical states isn't an actual run -/

/-- **The trail the search stores doesn't replay.** With every assumption of renaming met, the stored
trail is `one`, then `one` again on the renamed state, and the actual step refuses that. So the search's
own trail can't be what is printed. `explore_prints_a_run_the_real_step_takes` is what is. -/
theorem stored_trail_does_not_replay :
    (match (search (flags.canonically sorted) worstTable bothDone roomy).ending with
      | .foundViolation trail => (trail.run, replay flags trail.start trail.run)
      | _ => ([], some nothingDone)) = ([.one, .one], none) := by
  decide

/-- A bug in undoing renamings: it forgets to rename the moves back. -/
def swapsForgettingMoves : RenamingKit Flags Flag Bool := { swaps with renameMove := fun _ move => move }

/-- **A wrong undoing is refused and never printed.** The violation exists, and with this bug `explore`
refuses it as a checker defect instead of printing a run that doesn't replay. So a bug here costs a
wrongly refused bundle, and `every_violation_explore_reports_is_a_real_run` still holds. -/
theorem wrong_undoing_is_refused_as_a_defect :
    defectNamed (explore flags worstTable bothDone roomy sorted swapsForgettingMoves) =
      some .doesNotReplay := by
  decide

/-! ## The budgets -/

/-- A store that counts `perState` bytes for each state, so the bytes budget has something to read. -/
def countingStore (perState : Nat) : Store Flags (List Flags) where
  empty := []
  insert state seen := state :: seen
  contains seen state := seen.contains state
  bytes seen := seen.length * perState

theorem countingStore_is_lawful (perState : Nat) : (countingStore perState).Lawful where
  contains_empty := by simp [countingStore]
  contains_insert := by simp [countingStore]

/-- **The bytes budget can stop a search while the states budget has room**, as the Rust's does. At 3
bytes a state, a budget of 3 per state stops the search as soon as it has a level to add, with room for
100 states and only one stored. It stored 1, and doesn't claim the level it stopped on. A budget of 4
goes on. -/
theorem bytes_budget_stops_with_states_to_spare :
    ended (search flags (countingStore 3) nothingBad ⟨10, 100, .perRule, 3⟩) = .ranOutOfBytes ∧
    stored (search flags (countingStore 3) nothingBad ⟨10, 100, .perRule, 3⟩) = 1 ∧
    (search flags (countingStore 3) nothingBad ⟨10, 100, .perRule, 3⟩).depthReached = 0 ∧
    ended (search flags (countingStore 3) nothingBad ⟨10, 100, .perRule, 4⟩) = .exhausted := by
  decide

/-- The same search, with a violation it never gets to. So `RoomForBytes` is needed for
`search_finds_a_violation_within_its_bounds`, and a search that ran out says so. -/
theorem bytes_budget_can_hide_a_violation :
    ended (search flags (countingStore 3) bothDone ⟨10, 100, .perRule, 3⟩) = .ranOutOfBytes ∧
    ended (search flags (countingStore 3) bothDone ⟨10, 100, .perRule, 4⟩) = .found := by
  decide

theorem countingStore_holds_every_state (perState : Nat) (states seen : List Flags) :
    (states.foldl (fun seen state => (countingStore perState).insert state seen) seen).length =
      states.length + seen.length := by
  induction states generalizing seen with
  | nil => simp
  | cons head rest ih =>
    simp only [List.foldl_cons, ih, List.length_cons]
    simp only [countingStore, List.length_cons]
    omega

/-- A store that really counts can meet `Store.RoomForBytes`: at 3 bytes a state, a budget of 4 has room
for anything. -/
theorem countingStore_has_room (states : List Flags) : (countingStore 3).RoomForBytes 4 states := by
  intro chosen someStored _ _
  have some : 0 < chosen.length := List.length_pos_iff.mpr someStored
  have holds := countingStore_holds_every_state 3 chosen []
  simp only [List.length_nil, Nat.add_zero] at holds
  show ((countingStore 3).holding chosen).length * 3 < chosen.length * 4
  rw [Store.holding, show (countingStore 3).empty = [] from rfl, holds]
  omega

/-- `search_finds_a_violation_within_its_bounds`, every assumption met, with the bytes really counted. -/
theorem search_finds_this_violation_with_bytes_counted :
    ∃ trail, (search flags (countingStore 3) bothDone ⟨2, 8, .perRule, 4⟩).ending = .foundViolation trail :=
  search_finds_a_violation_within_its_bounds (countingStore_is_lawful 3) both_done_within_two rfl
    (Nat.le_refl _) (statesWithin := everyFlags) (fun other _ => every_flags_listed other) (by decide)
    (countingStore_has_room _)

/-- The states budget, named as what it stands for. -/
theorem states_budget_names_itself :
    budgetNamed (search flags worstTable nothingBad ⟨10, 2, .perApp, 1⟩) = some (.states .perApp) ∧
    budgetNamed (search flags worstTable nothingBad ⟨10, 2, .perRule, 1⟩) = some (.states .perRule) := by
  decide

/-- The same flags, with nothing to do past the start. -/
def startOnly : System Flags Flag where
  initial := [nothingDone]
  moves _ := []
  step := setFlag

/-- **States count only when new.** The start alone is over a budget of 0, and with nothing new to store
the search ends exhausted, as the Rust's does, storing more than the budget. That is why
`search_keeps_to_budget` allows for the initial states. -/
theorem start_over_budget_with_nothing_new_is_exhausted :
    ended (search startOnly worstTable nothingBad ⟨10, 0, .perRule, 1⟩) = .exhausted ∧
    stored (search startOnly worstTable nothingBad ⟨10, 0, .perRule, 1⟩) = 1 := by
  decide

/-! ## Two shortcuts, each safe alone -/

/-- `one` before `two` from a blank start, which S-VERIFY-04's rule about records allows on two records
of a type, meets none of the all-shortcuts theorems: it fails `twins_are_tried_together`. -/
theorem one_before_two_meets_no_all_shortcuts_theorem (bad : Flags → Bool) :
    ¬ RenamingsAreHarmless (flags.tryingOnly oneBeforeTwo) bad sorted swapRecords swapFlag := by
  intro harmless
  have := twins_are_tried_together harmless (names := true) (state := nothingDone)
    (after := (true, false, false)) (move := .one) rfl ⟨by simp [flags], rfl⟩ rfl
  simp [oneBeforeTwo, swapFlag, nothingDone] at this

/-- Records of one type that toggle, and a third that finishes once. -/
def toggleStep : Flags → Flag → Option Flags
  | (a, b, c), .one => some (!a, b, c)
  | (a, b, c), .two => some (a, !b, c)
  | (a, b, c), .third => if c then none else some (a, b, true)

def toggles : System Flags Flag where
  initial := [nothingDone]
  moves _ := [.one, .two, .third]
  step := toggleStep

theorem step_toggles {before after : Flags} {move : Flag} :
    Step toggles before move after ↔ toggleStep before move = some after := by
  cases move <;> simp [Step, toggles]

/-- The rule: the third record is not done. -/
def thirdDone (state : Flags) : Bool := state.2.2

/-- One order that takes turns between the two toggles, reaching the third only when both are on. -/
def turnTaking : Flags → Flag → Bool
  | (false, false, _), move => move == .one
  | (true, false, _), move => move == .two
  | (false, true, _), move => move == .two
  | (true, true, _), _ => true

def turnRank : Flags → Nat
  | (true, true, _) => 0
  | (true, false, _) => 1
  | (false, false, _) => 2
  | (false, true, _) => 3

theorem toggles_renamings_are_harmless :
    RenamingsAreHarmless toggles thirdDone sorted swapRecords swapFlag where
  renamed_initial := by
    intro swap state member
    simp only [toggles, nothingDone, List.mem_singleton] at member ⊢
    subst member
    cases swap <;> rfl
  renamed_step := by
    rintro swap ⟨a, b, c⟩ move after step
    rw [step_toggles] at step ⊢
    cases swap <;> cases move <;> cases a <;> cases b <;> cases c <;> simp [toggleStep] at step <;>
      subst step <;> rfl
  rule_ignores_renaming := by
    rintro swap ⟨a, b, c⟩
    cases swap <;> rfl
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

theorem toggle_moves_are_independent (move other : Flag) (different : move ≠ other)
    (notThird : other ≠ .third) : Independent toggles thirdDone move other where
  swap := by
    rintro ⟨a, b, c⟩ middle last first second
    rw [step_toggles] at first second
    cases move <;> cases other <;> cases a <;> cases b <;> cases c <;>
      first
        | exact absurd rfl different
        | exact absurd rfl notThird
        | (simp [toggleStep] at first <;> subst first <;> simp [toggleStep] at second <;> subst second <;>
           exact ⟨_, step_toggles.mpr rfl, step_toggles.mpr rfl⟩)
  diamond := by
    rintro ⟨a, b, c⟩ afterMove afterOther first second
    rw [step_toggles] at first second
    cases move <;> cases other <;> cases a <;> cases b <;> cases c <;>
      first
        | exact absurd rfl different
        | exact absurd rfl notThird
        | (simp [toggleStep] at first second <;> subst first <;> subst second <;>
           exact ⟨_, step_toggles.mpr rfl, step_toggles.mpr rfl⟩)
  oneUnseen := by
    refine Or.inr ?_
    rintro ⟨a, b, c⟩ after step
    rw [step_toggles] at step
    cases other
    · simp [toggleStep] at step; subst step; rfl
    · simp [toggleStep] at step; subst step; rfl
    · exact absurd rfl notThird

theorem toggles_safe_to_defer : SafeToDefer toggles thirdDone turnTaking turnRank 3 where
  independent := by
    rintro ⟨a, b, c⟩ _ _ _ deferred move member other isTried
    have moveDeferred := deferred move member
    cases a <;> cases b <;> cases move <;> cases other <;>
      simp [turnTaking] at moveDeferred isTried <;>
      exact toggle_moves_are_independent _ _ (by decide) (by decide)
  triesSomething := by
    rintro ⟨a, b, c⟩ move after step
    cases a <;> cases b
    · exact ⟨.one, _, by rfl, step_toggles.mpr rfl⟩
    · exact ⟨.two, _, by rfl, step_toggles.mpr rfl⟩
    · exact ⟨.two, _, by rfl, step_toggles.mpr rfl⟩
    · exact ⟨.one, _, by rfl, step_toggles.mpr rfl⟩
  deferringEnds := by
    rintro ⟨a, b, c⟩ other next move after isTried stepOther isDeferred _
    rw [step_toggles] at stepOther
    cases a <;> cases b <;> cases other <;> cases move <;>
      simp [turnTaking] at isTried isDeferred <;> simp [toggleStep] at stepOther <;>
      subst stepOther <;> simp [turnRank]
  rankBounded := by
    rintro ⟨a, b, c⟩
    cases a <;> cases b <;> simp [turnRank]

/-- **Renaming and one order, each safe alone, lose a violation together.** `toggles` meets
`RenamingsAreHarmless` and `SafeToDefer` separately. Alone, each shortcut finds the violation. With both
on, the search ends clean and exhausted, though one actual move breaks the rule. This is why the
all-shortcuts theorems need renaming to stay harmless on the reduced system. -/
theorem shortcuts_safe_alone_lose_a_violation_together :
    ended (search (toggles.canonically sorted) worstTable thirdDone roomy) = .found ∧
    ended (search (toggles.tryingOnly turnTaking) worstTable thirdDone roomy) = .found ∧
    ended (search (toggles.withShortcuts turnTaking sorted) worstTable thirdDone roomy) = .exhausted ∧
    Reachable toggles (false, false, true) ∧ thirdDone (false, false, true) = true :=
  ⟨by decide, by decide, by decide, ⟨1, nothingDone, by simp [toggles], [.third], rfl, by decide⟩, rfl⟩

end Explorer.Examples
