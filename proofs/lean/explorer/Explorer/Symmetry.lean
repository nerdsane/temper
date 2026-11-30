import Explorer.Finds

/-!
# Treating renamed records as one state

S-VERIFY-04: the search "treats two states that differ only by renaming records of one type as one
state". The search here is the ordinary one, run on `sys.canonically canon`: the same moves, with each
state put in canonical form before it is stored.

What this needs from the app is `RenamingsAreHarmless`. With it, depth is exact: the canonical search
reaches, in `count` moves, exactly the canonical forms of what the actual system reaches in `count`
moves. So no violation is lost, none is made up, and the depth printed is the actual depth.

The Lean here takes `rename` as given. Whether an app's actual step and rule do ignore renaming is what
`RenamingsAreHarmless` assumes, and `Explorer/Counterexamples.lean` shows what goes wrong when one doesn't.

A run the canonical search stores replays through `sys.canonically canon`, not through `sys`: each of
its steps may rename the records. `canonical_state_is_real` says an actual run of the same length exists,
and `Explorer/RealRun.lean` undoes the renamings to get it.

The "never enabled" line has to be per action here. A renaming turns one move into its twin, so the
search may never store a state where a given move runs though its twin does.
`Examples.move_by_move_line_would_be_false_under_renaming` shows the line going wrong per move.
-/

namespace Explorer

set_option linter.unusedSectionVars false

variable {State Move Seen Renaming Action : Type} [DecidableEq Move] [DecidableEq Action]

/-- The same moves, with each state stored in canonical form. -/
def System.canonically (sys : System State Move) (canon : State → State) : System State Move where
  initial := sys.initial.map canon
  moves := sys.moves
  step state move := (sys.step state move).map canon

/-- What renaming records must leave alone. These are assumptions, about the app and about `canon`. -/
structure RenamingsAreHarmless (sys : System State Move) (bad : State → Bool) (canon : State → State)
    (rename : Renaming → State → State) (renameMove : Renaming → Move → Move) : Prop where
  /-- A renamed initial state is an initial state. -/
  renamed_initial : ∀ names state, state ∈ sys.initial → rename names state ∈ sys.initial
  /-- A renamed step is a step: the app can't treat one record of a type differently from another. -/
  renamed_step : ∀ names before move after, Step sys before move after →
    Step sys (rename names before) (renameMove names move) (rename names after)
  /-- The rule can't tell renamed states apart. It may compare records, not single one out. -/
  rule_ignores_renaming : ∀ names state, bad (rename names state) = bad state
  /-- The canonical form is a renaming of the state itself. -/
  canon_is_a_renaming : ∀ state, ∃ names, canon state = rename names state
  /-- Renamed states have one canonical form. This is what makes the shortcut save states. -/
  canon_ignores_renaming : ∀ names state, canon (rename names state) = canon state

variable {sys : System State Move} {bad : State → Bool} {canon : State → State}
variable {rename : Renaming → State → State} {renameMove : Renaming → Move → Move}

theorem step_canonically {before after : State} {move : Move} :
    Step (sys.canonically canon) before move after ↔
      ∃ real, Step sys before move real ∧ after = canon real := by
  simp only [Step, System.canonically, Option.map_eq_some_iff]
  constructor
  · rintro ⟨listed, real, step, rfl⟩
    exact ⟨real, ⟨listed, step⟩, rfl⟩
  · rintro ⟨real, ⟨listed, step⟩, rfl⟩
    exact ⟨listed, real, step, rfl⟩

namespace RenamingsAreHarmless

variable (harmless : RenamingsAreHarmless sys bad canon rename renameMove)
include harmless

/-- A renamed run is a run, with the same number of moves. -/
theorem renamed_reaches (names : Renaming) {count : Nat} {state : State}
    (reached : Reaches sys count state) : Reaches sys count (rename names state) := by
  induction count generalizing state with
  | zero => exact reaches_zero.mpr (harmless.renamed_initial _ _ (reaches_zero.mp reached))
  | succ count ih =>
    obtain ⟨before, move, reachedBefore, step⟩ := reaches_succ.mp reached
    exact (ih reachedBefore).step (harmless.renamed_step _ _ _ _ step)

/-- No state is lost: what the actual system reaches, the canonical search reaches in canonical form,
in the same number of moves. -/
theorem canonical_form_is_reached {count : Nat} {state : State} (reached : Reaches sys count state) :
    Reaches (sys.canonically canon) count (canon state) := by
  induction count generalizing state with
  | zero =>
    exact reaches_zero.mpr (List.mem_map_of_mem (reaches_zero.mp reached))
  | succ count ih =>
    obtain ⟨before, move, reachedBefore, step⟩ := reaches_succ.mp reached
    obtain ⟨names, isRenaming⟩ := harmless.canon_is_a_renaming before
    have renamedStep := harmless.renamed_step names _ _ _ step
    rw [← isRenaming] at renamedStep
    refine (ih reachedBefore).step (step_canonically.mpr ⟨_, renamedStep, ?_⟩)
    exact (harmless.canon_ignores_renaming names state).symm

/-- No state is made up: what the canonical search stores is really reached, by an actual run through
the actual step, in the same number of moves. So a violation it reports is an actual run of that length. -/
theorem canonical_state_is_real {count : Nat} {state : State}
    (reached : Reaches (sys.canonically canon) count state) : Reaches sys count state := by
  induction count generalizing state with
  | zero =>
    obtain ⟨initial, isInitial, rfl⟩ := List.mem_map.mp (reaches_zero.mp reached)
    obtain ⟨names, isRenaming⟩ := harmless.canon_is_a_renaming initial
    rw [isRenaming]
    exact reaches_zero.mpr (harmless.renamed_initial _ _ isInitial)
  | succ count ih =>
    obtain ⟨before, move, reachedBefore, step⟩ := reaches_succ.mp reached
    obtain ⟨real, realStep, rfl⟩ := step_canonically.mp step
    obtain ⟨names, isRenaming⟩ := harmless.canon_is_a_renaming real
    rw [isRenaming]
    exact harmless.renamed_reaches names ((ih reachedBefore).step realStep)

/-- Putting a state in canonical form twice changes nothing. -/
theorem canon_is_stable (state : State) : canon (canon state) = canon state := by
  obtain ⟨names, isRenaming⟩ := harmless.canon_is_a_renaming state
  rw [isRenaming, harmless.canon_ignores_renaming, isRenaming]

/-- What the canonical search reaches is exactly the canonical forms of what is really reached. -/
theorem reaches_canonically_iff {count : Nat} {state : State} :
    Reaches (sys.canonically canon) count state ↔ ∃ real, Reaches sys count real ∧ canon real = state := by
  constructor
  · intro reached
    refine ⟨state, harmless.canonical_state_is_real reached, ?_⟩
    cases count with
    | zero =>
      obtain ⟨initial, _, rfl⟩ := List.mem_map.mp (reaches_zero.mp reached)
      exact harmless.canon_is_stable initial
    | succ count =>
      obtain ⟨before, move, _, step⟩ := reaches_succ.mp reached
      obtain ⟨real, _, rfl⟩ := step_canonically.mp step
      exact harmless.canon_is_stable real
  · rintro ⟨real, reached, rfl⟩
    exact harmless.canonical_form_is_reached reached

/-- The canonical form breaks the rule exactly when the state does. -/
theorem rule_ignores_canon (state : State) : bad (canon state) = bad state := by
  obtain ⟨names, isRenaming⟩ := harmless.canon_is_a_renaming state
  rw [isRenaming, harmless.rule_ignores_renaming]

/-- If the canonical search saw no violation within `depth`, the actual system has none there. -/
theorem clean_within_of_canonical {depth : Nat}
    (clean : CleanWithin (sys.canonically canon) bad depth) : CleanWithin sys bad depth := by
  rintro state ⟨count, le, reached⟩
  rw [← harmless.rule_ignores_canon state]
  exact clean _ ⟨count, le, harmless.canonical_form_is_reached reached⟩

end RenamingsAreHarmless

/-- What a report of the canonical search means **about the actual system**. -/
def Report.IsTrueUpToRenaming (report : Report State Move) (sys : System State Move)
    (bad : State → Bool) (canon : State → State) (bounds : Bounds) : Prop :=
  (∀ state, state ∈ report.visitedStates ↔
    ∃ real, WithinMoves sys report.depthReached real ∧ canon real = state) ∧
  match report.ending with
  | .foundViolation trail =>
    Reaches sys report.depthReached trail.last ∧ bad trail.last = true ∧
      ∀ count state, count < report.depthReached → Reaches sys count state → bad state = false
  | .exhausted => ∀ state, Reachable sys state → bad state = false
  | .hitDepthBound => CleanWithin sys bad report.depthReached ∧ report.depthReached = bounds.maxDepth
  | .ranOutOfBudget _ => CleanWithin sys bad report.depthReached ∧ report.depthReached < bounds.maxDepth
  | .checkerDefect _ => False

/-- **Renaming keeps the report true.** Depth is exact, the states stored are exactly the canonical
forms of the actual ones within that depth, a reported violation is really reached, and a clean ending
means clean in the actual system. -/
theorem search_up_to_renaming_is_true {store : Store State Seen} (lawful : store.Lawful)
    (harmless : RenamingsAreHarmless sys bad canon rename renameMove) (bounds : Bounds) :
    (search (sys.canonically canon) store bad bounds).IsTrueUpToRenaming sys bad canon bounds := by
  obtain ⟨visited, _, _, _, ending⟩ :=
    search_report_is_true (sys := sys.canonically canon) lawful bad bounds
  generalize search (sys.canonically canon) store bad bounds = report at visited ending ⊢
  refine ⟨?_, ?_⟩
  · intro state
    rw [visited state]
    constructor
    · rintro ⟨count, le, reached⟩
      obtain ⟨real, realReached, rfl⟩ := harmless.reaches_canonically_iff.mp reached
      exact ⟨real, ⟨count, le, realReached⟩, rfl⟩
    · rintro ⟨real, ⟨count, le, reached⟩, rfl⟩
      exact ⟨count, le, harmless.canonical_form_is_reached reached⟩
  · cases shape : report.ending with
    | foundViolation trail =>
      simp only [shape] at ending ⊢
      obtain ⟨real, breaks, clean⟩ := ending
      refine ⟨harmless.canonical_state_is_real real.reaches, breaks, ?_⟩
      intro count state less reached
      rw [← harmless.rule_ignores_canon state]
      exact clean count _ less (harmless.canonical_form_is_reached reached)
    | exhausted =>
      simp only [shape] at ending ⊢
      obtain ⟨clean, closed⟩ := ending
      rintro state ⟨count, reached⟩
      rw [← harmless.rule_ignores_canon state]
      exact clean _ (closed _ ⟨count, harmless.canonical_form_is_reached reached⟩)
    | hitDepthBound =>
      simp only [shape] at ending ⊢
      exact ⟨harmless.clean_within_of_canonical ending.1, ending.2.1⟩
    | ranOutOfBudget kind =>
      simp only [shape] at ending ⊢
      exact ⟨harmless.clean_within_of_canonical ending.1, ending.2.1⟩
    | checkerDefect _ =>
      simp only [shape] at ending

/-- **Renaming loses no violation within the bounds.** A violation within `depth` moves of the actual
system is found, as long as the depth bound reaches it and both budgets have room for the canonical
states within `depth`. -/
theorem search_up_to_renaming_finds_a_violation {store : Store State Seen} (lawful : store.Lawful)
    (harmless : RenamingsAreHarmless sys bad canon rename renameMove) {bounds : Bounds} {depth : Nat}
    {state : State} (within : WithinMoves sys depth state) (breaks : bad state = true)
    (deepEnough : depth ≤ bounds.maxDepth) {statesWithin : List State}
    (listed : ∀ other, WithinMoves (sys.canonically canon) depth other → other ∈ statesWithin)
    (roomForStates : statesWithin.length ≤ bounds.maxStates)
    (roomForBytes : store.RoomForBytes bounds.bytesPerState statesWithin) :
    ∃ trail, (search (sys.canonically canon) store bad bounds).ending = .foundViolation trail := by
  obtain ⟨count, le, reached⟩ := within
  exact search_finds_a_violation_within_its_bounds lawful
    ⟨count, le, harmless.canonical_form_is_reached reached⟩
    (by rw [harmless.rule_ignores_canon]; exact breaks) deepEnough listed roomForStates roomForBytes

/-- The canonical system tries the same moves and refuses the same ones, so the line reads the same
through either. The Rust marks an action from the step's own answer, before it renames anything. -/
theorem enables_canonically (actionOf : Move → Action) (state : State) (action : Action) :
    enables (sys.canonically canon) actionOf state action = enables sys actionOf state action := by
  simp [enables, System.canonically]

/-- **With renaming on, the "never enabled" line is exactly true of the actual system.** This is the
mode admission runs. An action on the list has no move that runs in any actual state within the depth
reached, and every action it leaves off has one that does.

It needs one thing more than `RenamingsAreHarmless`: a renamed move is a move of the same action. The
Rust's `action_of` and `rename_move` must keep to that, and per move it is false: see
`Examples.move_by_move_line_would_be_false_under_renaming`. -/
theorem never_enabled_is_exact_up_to_renaming {store : Store State Seen} (lawful : store.Lawful)
    (harmless : RenamingsAreHarmless sys bad canon rename renameMove) (bounds : Bounds)
    {actionOf : Move → Action}
    (sameAction : ∀ names move, actionOf (renameMove names move) = actionOf move)
    (actions : List Action) (action : Action) :
    action ∈ (search (sys.canonically canon) store bad bounds).neverEnabled sys actionOf actions ↔
      action ∈ actions ∧
        ∀ state, WithinMoves sys (search (sys.canonically canon) store bad bounds).depthReached state →
          ∀ move after, Step sys state move after → actionOf move ≠ action := by
  obtain ⟨visited, _⟩ := search_up_to_renaming_is_true (bad := bad) lawful harmless bounds
  generalize search (sys.canonically canon) store bad bounds = report at visited ⊢
  rw [mem_neverEnabled]
  refine and_congr_right fun _ => ⟨?_, ?_⟩
  · intro never state within move after step
    obtain ⟨names, isRenaming⟩ := harmless.canon_is_a_renaming state
    have stored : canon state ∈ report.visitedStates := (visited _).mpr ⟨state, within, rfl⟩
    have renamed := harmless.renamed_step names _ _ _ step
    rw [← isRenaming] at renamed
    rw [← sameAction names move]
    exact never _ stored _ _ renamed
  · intro never state stored move after step
    obtain ⟨real, within, rfl⟩ := (visited state).mp stored
    obtain ⟨count, le, reached⟩ := within
    exact never _ ⟨count, le, harmless.canonical_state_is_real
      (harmless.canonical_form_is_reached reached)⟩ move after step

end Explorer
