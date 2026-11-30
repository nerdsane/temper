import Explorer.RealRun

/-!
# What the report's "never enabled" line reads

The search stops with one level it has checked and not gone on from, unless it ended exhausted, when that
level is empty. To say what that level's moves do it would have to try them all, and that is work its budget
never counted, so the Rust's line reads only the states it went on from, and says how many. `neverEnabled`, in
`Explorer/Search.lean`, reads every state the report holds, and is what the line says of a search that ended
exhausted: `the_lines_agree_when_exhausted`. Otherwise this line says less: `this_line_says_less`.

The theorems here say what the line reads, in the two modes the Rust runs. The search here has no count of moves,
and the Rust's line leaves out a level it left unfinished, so the two read the same states.
-/

namespace Explorer

set_option linter.unusedSectionVars false

variable {State Move Seen Action Names : Type} [DecidableEq Move] [DecidableEq Action]
variable {sys : System State Move} {store : Store State Seen} {bad : State → Bool}

/-- The states it went on from: every level before the one it stopped at. -/
def Report.expandedStates (report : Report State Move) : List State :=
  (report.visited.filter fun trail => trail.newestFirst.length < report.depthReached).map Trail.last

/-- The actions on `actions` that no state it went on from enables: the line the Rust prints. -/
def Report.neverEnabledExpanded (report : Report State Move) (sys : System State Move)
    (actionOf : Move → Action) (actions : List Action) : List Action :=
  actions.filter fun action => report.expandedStates.all fun state => !enables sys actionOf state action

/-- The trails of `visited` shorter than `depth` end in exactly what fewer than `depth` moves reach. -/
def ExpandedWithin (sys : System State Move) (depth : Nat) (visited : List (Trail State Move)) : Prop :=
  ∀ state, state ∈ (visited.filter fun trail => trail.newestFirst.length < depth).map Trail.last ↔
    ∃ count < depth, Reaches sys count state

theorem Trail.IsReal.length_is {count : Nat} {trail : Trail State Move} (real : trail.IsReal sys count) :
    trail.newestFirst.length = count := by
  have := real.2.1
  simpa [Trail.run] using this

theorem nothing_expanded_yet (visited : List (Trail State Move)) : ExpandedWithin sys 0 visited := by
  intro state
  simp

/-- Going on from a level expands it, and what that stored is one move further on. -/
theorem Level.expanded_next (lawful : store.Lawful) {depth : Nat} {seen : Seen}
    {visited frontier : List (Trail State Move)}
    (level : Level sys store bad depth seen visited frontier)
    (noneBad : frontier.find? (fun trail => bad trail.last) = none) (nonempty : frontier ≠ []) :
    ExpandedWithin sys (depth + 1) (visited ++ (nextLevel sys store seen frontier).2) := by
  have next := level.next lawful noneBad nonempty
  have old : ∀ trail ∈ visited, trail.newestFirst.length < depth + 1 := by
    intro trail member
    obtain ⟨count, le, real⟩ := level.visited_real trail member
    have := real.length_is
    omega
  have new : ∀ trail ∈ (nextLevel sys store seen frontier).2, ¬ trail.newestFirst.length < depth + 1 := by
    intro trail member
    have := (next.frontier_real trail member).length_is
    omega
  intro state
  rw [List.filter_append, List.filter_eq_self.mpr (by simpa using old),
    List.filter_eq_nil_iff.mpr (by simpa using new), List.append_nil, level.visited_is_within]
  constructor
  · rintro ⟨count, le, reached⟩
    exact ⟨count, by omega, reached⟩
  · rintro ⟨count, less, reached⟩
    exact ⟨count, by omega, reached⟩

theorem searchLevels_expanded (lawful : store.Lawful) (bounds : Bounds) {levelsLeft depth : Nat}
    {seen : Seen} {visited frontier : List (Trail State Move)}
    (level : Level sys store bad depth seen visited frontier)
    (here : ExpandedWithin sys depth visited) :
    ExpandedWithin sys (searchLevels sys store bad bounds levelsLeft depth seen visited frontier).depthReached
        (searchLevels sys store bad bounds levelsLeft depth seen visited frontier).visited ∧
      ((searchLevels sys store bad bounds levelsLeft depth seen visited frontier).ending = .exhausted →
        ∀ state ∈ (searchLevels sys store bad bounds levelsLeft depth seen visited frontier).visitedStates,
          ∃ count < (searchLevels sys store bad bounds levelsLeft depth seen visited frontier).depthReached,
            Reaches sys count state) := by
  unfold searchLevels
  split
  · exact ⟨here, by simp⟩
  · rename_i noneBad
    split
    · rename_i empty
      cases List.isEmpty_iff.mp empty
      refine ⟨here, fun _ state stored => ?_⟩
      obtain ⟨count, le, reached⟩ := (level.visited_is_within state).mp stored
      by_cases earlier : ∃ smaller < depth, Reaches sys smaller state
      · exact earlier
      · have atDepth : Reaches sys depth state := by
          rcases Nat.lt_or_eq_of_le le with less | same
          · exact absurd ⟨count, less, reached⟩ earlier
          · exact same ▸ reached
        have inFrontier := (level.frontier_is_first_reached state).mpr
          ⟨atDepth, fun smaller less early => earlier ⟨smaller, less, early⟩⟩
        simp at inFrontier
    · rename_i notEmpty
      have nonempty : frontier ≠ [] := fun same => notEmpty (by simp [same])
      split
      · exact ⟨here, by simp⟩
      · split
        · exact ⟨here, by simp⟩
        · exact searchLevels_expanded lawful bounds (level.next lawful noneBad nonempty)
            (level.expanded_next lawful noneBad nonempty)
termination_by levelsLeft

/-- **What the line reads**: the states it went on from are exactly what fewer moves than the depth it reached
can reach, and when it ended exhausted, that is every state it holds. -/
theorem search_expanded (lawful : store.Lawful) (bad : State → Bool) (bounds : Bounds) :
    ExpandedWithin sys (search sys store bad bounds).depthReached (search sys store bad bounds).visited ∧
      ((search sys store bad bounds).ending = .exhausted →
        ∀ state ∈ (search sys store bad bounds).visitedStates,
          ∃ count < (search sys store bad bounds).depthReached, Reaches sys count state) :=
  searchLevels_expanded lawful bounds (first_level lawful) (nothing_expanded_yet _)

/-- What the line says of one action, in terms of the states the report went on from. -/
theorem mem_neverEnabledExpanded {report : Report State Move} {actionOf : Move → Action}
    {actions : List Action} {action : Action} :
    action ∈ report.neverEnabledExpanded sys actionOf actions ↔
      action ∈ actions ∧ ∀ state ∈ report.expandedStates, ∀ move after,
        Step sys state move after → actionOf move ≠ action := by
  simp only [Report.neverEnabledExpanded, List.mem_filter, List.all_eq_true, Bool.not_eq_true']
  refine and_congr_right fun _ => forall₂_congr fun state _ => ?_
  constructor
  · intro never move after step same
    have := enables_iff.mpr ⟨move, after, same, step⟩
    simp [never] at this
  · intro never
    cases result : enables sys actionOf state action with
    | false => rfl
    | true =>
      obtain ⟨move, after, same, step⟩ := enables_iff.mp result
      exact absurd same (never move after step)

/-- What it goes on from, it holds. -/
theorem expanded_is_stored {report : Report State Move} {state : State}
    (expanded : state ∈ report.expandedStates) : state ∈ report.visitedStates := by
  obtain ⟨trail, member, rfl⟩ := List.mem_map.mp expanded
  exact List.mem_map_of_mem (List.mem_filter.mp member).1

/-- **This line says less**, however the search ended: what a line over every state it holds would name, this one
names, and it may name more, since it read less. -/
theorem this_line_says_less {report : Report State Move} {actionOf : Move → Action}
    {actions : List Action} {action : Action}
    (named : action ∈ report.neverEnabled sys actionOf actions) :
    action ∈ report.neverEnabledExpanded sys actionOf actions := by
  rw [mem_neverEnabled] at named
  rw [mem_neverEnabledExpanded]
  exact ⟨named.1, fun state expanded => named.2 state (expanded_is_stored expanded)⟩

/-- **A search that ended exhausted says what a line over every state it holds would say.** -/
theorem the_lines_agree_when_exhausted (lawful : store.Lawful) (bounds : Bounds)
    (ended : (search sys store bad bounds).ending = .exhausted) (actionOf : Move → Action)
    (actions : List Action) (action : Action) :
    action ∈ (search sys store bad bounds).neverEnabledExpanded sys actionOf actions ↔
      action ∈ (search sys store bad bounds).neverEnabled sys actionOf actions := by
  obtain ⟨expanded, all⟩ := search_expanded (sys := sys) lawful bad bounds
  have all := all ended
  generalize search sys store bad bounds = report at expanded all ⊢
  refine ⟨fun named => ?_, this_line_says_less⟩
  rw [mem_neverEnabledExpanded] at named
  rw [mem_neverEnabled]
  exact ⟨named.1, fun state stored => named.2 state ((expanded state).mpr (all state stored))⟩

/-- **The line is exactly true of what it read**, with no shortcut on. An action on the list has no move that runs
in any state reached in fewer moves than the depth it reached, and every action it leaves off has one that does. -/
theorem never_enabled_expanded_is_exact (lawful : store.Lawful) (bounds : Bounds)
    (actionOf : Move → Action) (actions : List Action) (action : Action) :
    action ∈ (search sys store bad bounds).neverEnabledExpanded sys actionOf actions ↔
      action ∈ actions ∧ ∀ count state, count < (search sys store bad bounds).depthReached →
        Reaches sys count state → ∀ move after, Step sys state move after → actionOf move ≠ action := by
  obtain ⟨expanded, _⟩ := search_expanded (sys := sys) lawful bad bounds
  generalize search sys store bad bounds = report at expanded ⊢
  rw [mem_neverEnabledExpanded]
  refine and_congr_right fun _ => ⟨?_, ?_⟩
  · intro never count state less reached
    exact never state ((expanded state).mpr ⟨count, less, reached⟩)
  · intro never state stored
    obtain ⟨count, less, reached⟩ := (expanded state).mp stored
    exact never count state less reached

section Renaming

variable {canon : State → State} {rename : Names → State → State} {renameMove : Names → Move → Move}

/-- **With renaming on, the line is exactly true of the actual system, over what it read.** This is the mode
admission runs. An actual state reached in fewer moves than the depth it reached has its canonical form among those it
went on from, and whatever it can do that form can do, by a move of the same action. -/
theorem never_enabled_expanded_is_exact_up_to_renaming (lawful : store.Lawful)
    (harmless : RenamingsAreHarmless sys bad canon rename renameMove) (bounds : Bounds)
    {actionOf : Move → Action}
    (sameAction : ∀ names move, actionOf (renameMove names move) = actionOf move)
    (actions : List Action) (action : Action) :
    action ∈ (search (sys.canonically canon) store bad bounds).neverEnabledExpanded sys actionOf actions ↔
      action ∈ actions ∧ ∀ count state, count < (search (sys.canonically canon) store bad bounds).depthReached →
        Reaches sys count state → ∀ move after, Step sys state move after → actionOf move ≠ action := by
  obtain ⟨expanded, _⟩ := search_expanded (sys := sys.canonically canon) (store := store) lawful bad bounds
  generalize search (sys.canonically canon) store bad bounds = report at expanded ⊢
  rw [mem_neverEnabledExpanded]
  refine and_congr_right fun _ => ⟨?_, ?_⟩
  · intro never count state less reached move after step
    obtain ⟨names, isRenaming⟩ := harmless.canon_is_a_renaming state
    have stored : canon state ∈ report.expandedStates :=
      (expanded _).mpr ⟨count, less, harmless.canonical_form_is_reached reached⟩
    have renamed := harmless.renamed_step names _ _ _ step
    rw [← isRenaming] at renamed
    rw [← sameAction names move]
    exact never _ stored _ _ renamed
  · intro never state stored move after step
    obtain ⟨count, less, reached⟩ := (expanded state).mp stored
    exact never count state less (harmless.canonical_state_is_real reached) move after step

end Renaming

/-- **The line of what admission runs is exactly true of the actual system, over what it read.** -/
theorem explore_never_enabled_expanded_is_exact [DecidableEq State] {canon : State → State}
    {kit : RenamingKit State Move Names}
    (lawful : store.Lawful)
    (harmless : RenamingsAreHarmless sys bad canon kit.rename kit.renameMove) (bounds : Bounds)
    {actionOf : Move → Action}
    (sameAction : ∀ names move, actionOf (kit.renameMove names move) = actionOf move)
    (actions : List Action) (action : Action) :
    action ∈ (explore sys store bad bounds canon kit).neverEnabledExpanded sys actionOf actions ↔
      action ∈ actions ∧ ∀ count state, count < (explore sys store bad bounds canon kit).depthReached →
        Reaches sys count state → ∀ move after, Step sys state move after → actionOf move ≠ action := by
  obtain ⟨sameVisited, sameDepth⟩ := explore_keeps_what_the_search_stored (sys := sys) (store := store)
    (bad := bad) (bounds := bounds) (canon := canon) (kit := kit)
  rw [sameDepth, ← never_enabled_expanded_is_exact_up_to_renaming lawful harmless bounds sameAction]
  simp only [Report.neverEnabledExpanded, Report.expandedStates, sameVisited, sameDepth]

end Explorer
