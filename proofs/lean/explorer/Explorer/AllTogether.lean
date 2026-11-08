import Explorer.Hashing
import Explorer.Symmetry
import Explorer.OneOrder

/-!
# All three shortcuts at once

The real search would use a hash table, canonical states and one order together. Each theorem so far
holds for any system, so they stack: the search runs on the system that tries one order and stores
canonical states, with a hash table as its store.

The one new assumption is `tried_ignores_renaming`. Without it the reduced system isn't symmetric, and
renaming could turn a move the search deferred into one it tried. So the choice of what to defer can't
depend on which record of a type is which.
-/

namespace Explorer

set_option linter.unusedSectionVars false

variable {State Move Renaming Code : Type} [DecidableEq Move] [DecidableEq Code]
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

/-- The system the search runs on with all shortcuts on. -/
abbrev System.withShortcuts (sys : System State Move) (tried : State → Move → Bool)
    (canon : State → State) : System State Move :=
  (sys.tryingOnly tried).canonically canon

section
variable {encode : State → Code} {hash : Code → Nat} {rank : State → Nat} {maxRank : Nat}

/-- **With every shortcut on, the search loses no violation.** A violation within `count` real moves
is found if the depth bound allows for deferring and the budget has room for the states stored. -/
theorem all_shortcuts_find_a_violation (oneToOne : ∀ one other, encode one = encode other → one = other)
    (harmless : RenamingsAreHarmless (sys.tryingOnly tried) bad canon rename renameMove)
    (safe : SafeToDefer sys bad tried rank maxRank) {bounds : Bounds} {count : Nat} {state : State}
    (within : WithinMoves sys count state) (breaks : bad state = true)
    (deepEnough : count * (maxRank + 1) + maxRank ≤ bounds.maxDepth) {statesWithin : List State}
    (listed : ∀ other, WithinMoves (sys.withShortcuts tried canon) (count * (maxRank + 1) + maxRank) other →
      other ∈ statesWithin)
    (roomEnough : statesWithin.length ≤ bounds.maxStates) :
    ∃ trail, (search (sys.withShortcuts tried canon) (hashTable encode hash) bad bounds).ending =
      .foundViolation trail := by
  obtain ⟨moves, atMost, start, initial, run, length, replayed⟩ := within
  obtain ⟨reduced, reached, reducedRun, reachedBreaks, reducedLength⟩ :=
    one_order_keeps_a_violation safe replayed breaks
  have short : reduced.length ≤ count * (maxRank + 1) + maxRank := by
    have rankOk := safe.rankBounded start
    have grow : run.length * (maxRank + 1) ≤ count * (maxRank + 1) := by
      rw [length]
      exact Nat.mul_le_mul_right _ atMost
    omega
  exact search_up_to_renaming_finds_a_violation (hashTable_is_lawful hash oneToOne) harmless
    ⟨reduced.length, short, start, initial, reduced, rfl, reducedRun⟩
    reachedBreaks deepEnough listed roomEnough

/-- What a report means **about the real system** with every shortcut on. -/
def Report.IsTrueWithAllShortcuts (report : Report State Move) (sys : System State Move)
    (bad : State → Bool) (maxRank : Nat) : Prop :=
  match report.ending with
  | .foundViolation trail => Reaches sys report.depthReached trail.last ∧ bad trail.last = true
  | .exhausted => ∀ state, Reachable sys state → bad state = false
  | .hitDepthBound | .ranOutOfBudget =>
    ∀ count, count * (maxRank + 1) + maxRank ≤ report.depthReached → CleanWithin sys bad count

/-- **With every shortcut on, the report is true.** A reported violation is really reached, an exhausted
search means no violation at any depth, and a search that stops at a bound claims only the real depth
its depth covers. -/
theorem all_shortcuts_report_truly (oneToOne : ∀ one other, encode one = encode other → one = other)
    (harmless : RenamingsAreHarmless (sys.tryingOnly tried) bad canon rename renameMove)
    (safe : SafeToDefer sys bad tried rank maxRank) (bounds : Bounds) :
    (search (sys.withShortcuts tried canon) (hashTable encode hash) bad bounds).IsTrueWithAllShortcuts
      sys bad maxRank := by
  have report := search_up_to_renaming_is_true (hashTable_is_lawful hash oneToOne) harmless bounds
  have canonicalClean : ∀ depth, CleanWithin (sys.tryingOnly tried) bad depth →
      ∀ count, count * (maxRank + 1) + maxRank ≤ depth → CleanWithin sys bad count :=
    fun _ clean _ enough => clean_of_one_order_clean safe enough clean
  obtain ⟨_, ending⟩ := report
  generalize search (sys.withShortcuts tried canon) (hashTable encode hash) bad bounds = report at ending ⊢
  unfold Report.IsTrueWithAllShortcuts
  cases shape : report.ending with
  | foundViolation trail =>
    simp only [shape] at ending ⊢
    exact ⟨reaches_of_tryingOnly ending.1, ending.2.1⟩
  | exhausted =>
    simp only [shape] at ending ⊢
    rintro state ⟨count, reached⟩
    have allClean : CleanWithin (sys.tryingOnly tried) bad (count * (maxRank + 1) + maxRank) := by
      rintro other ⟨moves, _, reachedOther⟩
      exact ending other ⟨moves, reachedOther⟩
    exact canonicalClean _ allClean count (Nat.le_refl _) state ⟨count, Nat.le_refl _, reached⟩
  | hitDepthBound =>
    simp only [shape] at ending ⊢
    exact fun count enough => canonicalClean _ ending.1 count enough
  | ranOutOfBudget =>
    simp only [shape] at ending ⊢
    exact fun count enough => canonicalClean _ ending.1 count enough

end

end Explorer
