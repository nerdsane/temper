import Explorer.Hashing
import Explorer.RealRun
import Explorer.OneOrder

/-!
# All three shortcuts at once

A search could use a hash table, canonical states and one order together. The Rust explorer today uses
the first two: S-VERIFY-04 holds the one-order shortcut back until corpus measurements show it is
needed. Each theorem so far holds for any system, so they stack: the search runs on the system that
tries one order and stores canonical states, with a hash table as its store.

**This is narrower than each shortcut's assumptions taken together, and it has to be.** The theorems
here need renaming to stay harmless once only the tried moves run, which `harmless_trying_only` gets
from `tried_ignores_renaming`: the choice of what to defer can't depend on which record of a type is
which. So:

* At any state a renaming fixes, a move and its renamed twin must be tried together
  (`twins_are_tried_together`). A blank start is such a state, so `one` before `two` there, which
  S-VERIFY-04's rule about records allows, meets no theorem here
  (`Examples.one_before_two_meets_no_all_shortcuts_theorem`).
* The restriction can't simply be dropped. A system can meet `RenamingsAreHarmless` and `SafeToDefer`
  separately, each shortcut alone finding a violation, and lose it with both on
  (`Examples.shortcuts_safe_alone_lose_a_violation_together`).

S-VERIFY-04's text has no clause ruling that out. Nothing is lost today, since the shortcut isn't built,
but its rule needs this clause or another answer before it is.
-/

namespace Explorer

set_option linter.unusedSectionVars false

variable {State Move Renaming Code Action : Type} [DecidableEq Move] [DecidableEq Code]
  [DecidableEq Action]
variable {sys : System State Move} {bad : State → Bool} {tried : State → Move → Bool}
variable {canon : State → State} {rename : Renaming → State → State}
variable {renameMove : Renaming → Move → Move}

/-- If what is tried ignores renaming, renaming stays harmless once only those moves are tried. -/
theorem harmless_trying_only (harmless : RenamingsAreHarmless sys bad canon rename renameMove)
    (tried_ignores_renaming : ∀ names state move,
      tried (rename names state) (renameMove names move) = tried state move) :
    RenamingsAreHarmless (sys.tryingOnly tried) bad canon rename renameMove where
  renamed_initial := harmless.renamed_initial
  renamed_step := by
    intro names before move after step
    obtain ⟨real, isTried⟩ := step_tryingOnly.mp step
    exact step_tryingOnly.mpr
      ⟨harmless.renamed_step names _ _ _ real, (tried_ignores_renaming ..).trans isTried⟩
  rule_ignores_renaming := harmless.rule_ignores_renaming
  canon_is_a_renaming := harmless.canon_is_a_renaming
  canon_ignores_renaming := harmless.canon_ignores_renaming

/-- **What the theorems below rule out.** Where a renaming leaves a state as it is, trying a move there
means trying its renamed twin there too, when the move can run. -/
theorem twins_are_tried_together
    (harmless : RenamingsAreHarmless (sys.tryingOnly tried) bad canon rename renameMove)
    {names : Renaming} {state after : State} {move : Move} (fixed : rename names state = state)
    (step : Step sys state move after) (isTried : tried state move = true) :
    tried state (renameMove names move) = true := by
  have renamed := harmless.renamed_step names state move after (step_tryingOnly.mpr ⟨step, isTried⟩)
  rw [fixed] at renamed
  exact (step_tryingOnly.mp renamed).2

/-- The system the search runs on with all shortcuts on. -/
abbrev System.withShortcuts (sys : System State Move) (tried : State → Move → Bool)
    (canon : State → State) : System State Move :=
  (sys.tryingOnly tried).canonically canon

section
variable {encode : State → Code} {hash : Code → Nat} {bytes : (Nat → List Code) → Nat}
variable {rank : State → Nat} {maxRank : Nat}

/-- **With every shortcut on, the search loses no violation**, for a `tried` that keeps renaming harmless
as above. A violation within `count` actual moves is found if the depth bound allows for deferring and
both budgets have room for the states stored. -/
theorem all_shortcuts_find_a_violation (oneToOne : ∀ one other, encode one = encode other → one = other)
    (harmless : RenamingsAreHarmless (sys.tryingOnly tried) bad canon rename renameMove)
    (safe : SafeToDefer sys bad tried rank maxRank) {bounds : Bounds} {count : Nat} {state : State}
    (within : WithinMoves sys count state) (breaks : bad state = true)
    (deepEnough : count * (maxRank + 1) ≤ bounds.maxDepth) {statesWithin : List State}
    (listed : ∀ other, WithinMoves (sys.withShortcuts tried canon) (count * (maxRank + 1)) other →
      other ∈ statesWithin)
    (roomForStates : statesWithin.length ≤ bounds.maxStates)
    (roomForBytes : (hashTable encode hash bytes).RoomForBytes bounds.bytesPerState statesWithin) :
    ∃ trail, (search (sys.withShortcuts tried canon) (hashTable encode hash bytes) bad bounds).ending =
      .foundViolation trail := by
  obtain ⟨moves, atMost, start, initial, run, length, replayed⟩ := within
  obtain ⟨reduced, reached, reducedRun, reachedBreaks, reducedLength⟩ :=
    one_order_keeps_a_violation safe replayed breaks
  have short : reduced.length ≤ count * (maxRank + 1) := by
    have grow : run.length * (maxRank + 1) ≤ count * (maxRank + 1) := by
      rw [length]
      exact Nat.mul_le_mul_right _ atMost
    omega
  exact search_up_to_renaming_finds_a_violation (hashTable_is_lawful hash bytes oneToOne) harmless
    ⟨reduced.length, short, start, initial, reduced, rfl, reducedRun⟩
    reachedBreaks deepEnough listed roomForStates roomForBytes

/-- What a report means **about the actual system** with every shortcut on. -/
def Report.IsTrueWithAllShortcuts (report : Report State Move) (sys : System State Move)
    (bad : State → Bool) (maxRank : Nat) : Prop :=
  match report.ending with
  | .foundViolation trail => Reaches sys report.depthReached trail.last ∧ bad trail.last = true
  | .exhausted => ∀ state, Reachable sys state → bad state = false
  | .hitDepthBound | .ranOutOfBudget _ =>
    ∀ count, count * (maxRank + 1) ≤ report.depthReached → CleanWithin sys bad count
  | .checkerDefect _ => False

/-- **With every shortcut on, the report is true**, for a `tried` that keeps renaming harmless as above.
A reported violation is really reached, an exhausted search means no violation at any depth, and a
search that stops at a bound claims only the actual depth its depth covers. -/
theorem all_shortcuts_report_truly (oneToOne : ∀ one other, encode one = encode other → one = other)
    (harmless : RenamingsAreHarmless (sys.tryingOnly tried) bad canon rename renameMove)
    (safe : SafeToDefer sys bad tried rank maxRank) (bounds : Bounds) :
    (search (sys.withShortcuts tried canon) (hashTable encode hash bytes) bad bounds).IsTrueWithAllShortcuts
      sys bad maxRank := by
  have report := search_up_to_renaming_is_true (hashTable_is_lawful hash bytes oneToOne) harmless bounds
  have canonicalClean : ∀ depth, CleanWithin (sys.tryingOnly tried) bad depth →
      ∀ count, count * (maxRank + 1) ≤ depth → CleanWithin sys bad count :=
    fun _ clean _ enough => clean_of_one_order_clean safe enough clean
  obtain ⟨_, ending⟩ := report
  generalize search (sys.withShortcuts tried canon) (hashTable encode hash bytes) bad bounds = report at ending ⊢
  unfold Report.IsTrueWithAllShortcuts
  cases shape : report.ending with
  | foundViolation trail =>
    simp only [shape] at ending ⊢
    exact ⟨reaches_of_tryingOnly ending.1, ending.2.1⟩
  | exhausted =>
    simp only [shape] at ending ⊢
    rintro state ⟨count, reached⟩
    have allClean : CleanWithin (sys.tryingOnly tried) bad (count * (maxRank + 1)) := by
      rintro other ⟨moves, _, reachedOther⟩
      exact ending other ⟨moves, reachedOther⟩
    exact canonicalClean _ allClean count (Nat.le_refl _) state ⟨count, Nat.le_refl _, reached⟩
  | hitDepthBound =>
    simp only [shape] at ending ⊢
    exact fun count enough => canonicalClean _ ending.1 count enough
  | ranOutOfBudget kind =>
    simp only [shape] at ending ⊢
    exact fun count enough => canonicalClean _ ending.1 count enough
  | checkerDefect _ =>
    simp only [shape] at ending

/-- **With every shortcut on, a reported violation is an actual run through the actual step.** As for
`explore` alone, this assumes nothing: the replay is inside it, and a run of the reduced system is a
run of the actual one. -/
theorem all_shortcuts_report_real_runs [DecidableEq State] {kit : RenamingKit State Move Renaming}
    {bounds : Bounds} {trail : Trail State Move}
    (found : (explore (sys.tryingOnly tried) (hashTable encode hash bytes) bad bounds canon kit).ending =
      .foundViolation trail) :
    trail.start ∈ sys.initial ∧ replay sys trail.start trail.run = some trail.last ∧
      bad trail.last = true := by
  obtain ⟨initial, replayed, breaks⟩ := every_violation_explore_reports_is_a_real_run found
  exact ⟨initial, replay_of_tryingOnly replayed, breaks⟩

/-- **With every shortcut on, the "never enabled" line says only true things about the actual system.** An
action on the list has no move that runs in any actual state within `count` moves, once
`count * (maxRank + 1)` is within the depth reached. An action off the list has a move that runs after
an actual run within that depth. Here renaming has to be harmless on the actual system, not only the reduced
one, since the line reads every move at a stored state. -/
theorem all_shortcuts_never_enabled_is_true
    (oneToOne : ∀ one other, encode one = encode other → one = other)
    (harmless : RenamingsAreHarmless sys bad canon rename renameMove)
    (tried_ignores_renaming : ∀ names state move,
      tried (rename names state) (renameMove names move) = tried state move)
    (safe : SafeToDefer sys bad tried rank maxRank) (bounds : Bounds) {actionOf : Move → Action}
    (sameAction : ∀ names move, actionOf (renameMove names move) = actionOf move)
    (actions : List Action) (action : Action) :
    (action ∈ (search (sys.withShortcuts tried canon) (hashTable encode hash bytes) bad bounds).neverEnabled
        sys actionOf actions →
      ∀ count, count * (maxRank + 1) ≤
          (search (sys.withShortcuts tried canon) (hashTable encode hash bytes) bad bounds).depthReached →
        ∀ state, WithinMoves sys count state → ∀ move after, Step sys state move after →
          actionOf move ≠ action) ∧
    (action ∈ actions →
      action ∉ (search (sys.withShortcuts tried canon) (hashTable encode hash bytes) bad bounds).neverEnabled
        sys actionOf actions →
      ∃ state, WithinMoves sys
          (search (sys.withShortcuts tried canon) (hashTable encode hash bytes) bad bounds).depthReached state ∧
        ∃ move after, actionOf move = action ∧ Step sys state move after) := by
  have reducedHarmless := harmless_trying_only harmless tried_ignores_renaming
  obtain ⟨visited, _⟩ :=
    search_up_to_renaming_is_true (bad := bad) (hashTable_is_lawful (encode := encode) hash bytes oneToOne)
      reducedHarmless bounds
  generalize search (sys.withShortcuts tried canon) (hashTable encode hash bytes) bad bounds = report at visited ⊢
  refine ⟨?_, ?_⟩
  · intro listed count enough state ⟨moves, atMost, start, initial, run, length, replayed⟩ move after step
    obtain ⟨reduced, reached, next, reducedRun, enabled, reducedLength⟩ :=
      one_order_keeps_what_can_run safe replayed step
    have short : reduced.length ≤ report.depthReached := by
      have grow : run.length * (maxRank + 1) ≤ count * (maxRank + 1) := by
        rw [length]
        exact Nat.mul_le_mul_right _ atMost
      omega
    have stored : canon reached ∈ report.visitedStates :=
      (visited _).mpr ⟨reached, ⟨reduced.length, short, start, initial, reduced, rfl, reducedRun⟩, rfl⟩
    obtain ⟨names, isRenaming⟩ := harmless.canon_is_a_renaming reached
    have renamed := harmless.renamed_step names _ _ _ enabled
    rw [← isRenaming] at renamed
    rw [← sameAction names move]
    exact (mem_neverEnabled.mp listed).2 _ stored _ _ renamed
  · intro onList notListed
    rw [mem_neverEnabled] at notListed
    refine Classical.byContradiction fun none => notListed ⟨onList, ?_⟩
    intro state stored move after step same
    obtain ⟨real, ⟨count, le, reached⟩, isCanon⟩ := (visited state).mp stored
    subst isCanon
    exact none ⟨canon real, ⟨count, le, reaches_of_tryingOnly
      (reducedHarmless.canonical_state_is_real (reducedHarmless.canonical_form_is_reached reached))⟩,
      move, after, same, step⟩

/-- **With every shortcut on, a search that ends exhausted prints an exact line**, about every state an
actual run reaches at any depth. -/
theorem all_shortcuts_never_enabled_is_exact_when_exhausted
    (oneToOne : ∀ one other, encode one = encode other → one = other)
    (harmless : RenamingsAreHarmless sys bad canon rename renameMove)
    (tried_ignores_renaming : ∀ names state move,
      tried (rename names state) (renameMove names move) = tried state move)
    (safe : SafeToDefer sys bad tried rank maxRank) {bounds : Bounds}
    (exhausted : (search (sys.withShortcuts tried canon) (hashTable encode hash bytes) bad bounds).ending =
      .exhausted)
    {actionOf : Move → Action}
    (sameAction : ∀ names move, actionOf (renameMove names move) = actionOf move)
    (actions : List Action) (action : Action) :
    action ∈ (search (sys.withShortcuts tried canon) (hashTable encode hash bytes) bad bounds).neverEnabled
        sys actionOf actions ↔
      action ∈ actions ∧ ∀ state, Reachable sys state → ∀ move after, Step sys state move after →
        actionOf move ≠ action := by
  have reducedHarmless := harmless_trying_only harmless tried_ignores_renaming
  obtain ⟨visited, _, _, _, ending⟩ := search_report_is_true (sys := sys.withShortcuts tried canon)
    (hashTable_is_lawful (encode := encode) hash bytes oneToOne) bad bounds
  rw [exhausted] at ending
  obtain ⟨_, closed⟩ := ending
  generalize search (sys.withShortcuts tried canon) (hashTable encode hash bytes) bad bounds = report
    at visited closed ⊢
  rw [mem_neverEnabled]
  refine and_congr_right fun _ => ⟨?_, ?_⟩
  · rintro never state ⟨count, start, initial, run, _, replayed⟩ move after step
    obtain ⟨reduced, reached, next, reducedRun, enabled, _⟩ :=
      one_order_keeps_what_can_run safe replayed step
    have reachesReduced : Reaches (sys.tryingOnly tried) reduced.length reached :=
      ⟨start, initial, reduced, rfl, reducedRun⟩
    have stored : canon reached ∈ report.visitedStates :=
      (visited _).mpr (closed _ ⟨_, reducedHarmless.canonical_form_is_reached reachesReduced⟩)
    obtain ⟨names, isRenaming⟩ := harmless.canon_is_a_renaming reached
    have renamed := harmless.renamed_step names _ _ _ enabled
    rw [← isRenaming] at renamed
    rw [← sameAction names move]
    exact never _ stored _ _ renamed
  · intro never state stored move after step
    obtain ⟨count, _, reached⟩ := (visited state).mp stored
    exact never state ⟨count, reaches_of_tryingOnly (reducedHarmless.canonical_state_is_real reached)⟩
      move after step

end

end Explorer
