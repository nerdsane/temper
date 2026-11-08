import Explorer.Coverage

/-!
# The search finds a violation if one exists within its bounds

`Report.IsTrue` says what a report claims. Here are the answers a person asks of it, each from that
one theorem: is what it reports real, does it miss anything within its bounds, does it decide a
finite system, does it keep to its budget.
-/

namespace Explorer

set_option linter.unusedSectionVars false

variable {State Move Seen : Type} [DecidableEq Move]
variable {sys : System State Move} {store : Store State Seen} {bad : State → Bool}

/-- A list with no repeats, all on `all`, is no longer than `all`. This is the pigeonhole the
"enough room" assumptions below go through. -/
theorem length_le_of_nodup_of_subset {items all : List State} (noRepeats : items.Nodup)
    (listed : ∀ item ∈ items, item ∈ all) : items.length ≤ all.length := by
  classical
  induction items generalizing all with
  | nil => simp
  | cons item rest ih =>
    obtain ⟨notInRest, restNoRepeats⟩ := List.nodup_cons.mp noRepeats
    have inAll := listed item (by simp)
    have shrink : (all.erase item).length = all.length - 1 := List.length_erase_of_mem inAll
    have positive : 0 < all.length := List.length_pos_of_mem inAll
    have stillListed : ∀ other ∈ rest, other ∈ all.erase item := by
      intro other member
      have different : other ≠ item := fun same => notInRest (same ▸ member)
      exact (List.mem_erase_of_ne different).mpr (listed other (by simp [member]))
    have := ih restNoRepeats stillListed
    simp only [List.length_cons]
    omega

/-- **A reported violation is real.** The trail starts at an initial state, replays through the step
to its last state, and that state breaks the rule. It is also a shortest one: no run with fewer moves
ends in a state that breaks the rule. -/
theorem every_reported_violation_is_a_real_run (lawful : store.Lawful) (bounds : Bounds)
    {trail : Trail State Move} (found : (search sys store bad bounds).ending = .foundViolation trail) :
    trail.start ∈ sys.initial ∧ replay sys trail.start trail.run = some trail.last ∧
      bad trail.last = true ∧
      ∀ count state, count < trail.run.length → Reaches sys count state → bad state = false := by
  obtain ⟨_, _, _, ending⟩ := search_report_is_true (sys := sys) lawful bad bounds
  rw [found] at ending
  obtain ⟨⟨start, length, replayed⟩, breaks, clean⟩ := ending
  exact ⟨start, replayed, breaks, by rw [length]; exact clean⟩

/-- **The search finds a violation if one exists within its bounds.** `depth` must be within the
depth bound, and the budget must have room for all the states within `depth`, which `statesWithin`
lists: that list is the finite reachable set this theorem assumes, and it needs no list of what lies
beyond `depth`. -/
theorem search_finds_a_violation_within_its_bounds (lawful : store.Lawful) {bounds : Bounds}
    {depth : Nat} {state : State} (within : WithinMoves sys depth state)
    (breaks : bad state = true) (deepEnough : depth ≤ bounds.maxDepth) {statesWithin : List State}
    (listed : ∀ other, WithinMoves sys depth other → other ∈ statesWithin)
    (roomEnough : statesWithin.length ≤ bounds.maxStates) :
    ∃ trail, (search sys store bad bounds).ending = .foundViolation trail := by
  have clean : ∀ reached, CleanWithin sys bad reached → reached < depth := by
    intro reached cleanThere
    refine Nat.lt_of_not_ge fun deeper => ?_
    have := cleanThere state (within.mono deeper)
    simp [breaks] at this
  obtain ⟨_, _, _, ending⟩ := search_report_is_true (sys := sys) lawful bad bounds
  generalize search sys store bad bounds = report at ending
  cases shape : report.ending with
  | foundViolation trail => exact ⟨trail, rfl⟩
  | exhausted =>
    rw [shape] at ending
    obtain ⟨count, _, reached⟩ := within
    have := ending.1 state (ending.2 state ⟨count, reached⟩)
    simp [breaks] at this
  | hitDepthBound =>
    rw [shape] at ending
    have := clean _ ending.1
    omega
  | ranOutOfBudget =>
    rw [shape] at ending
    obtain ⟨cleanThere, _, more, noRepeats, tooMany, moreWithin⟩ := ending
    have shallow := clean _ cleanThere
    have fits := length_le_of_nodup_of_subset noRepeats
      fun item member => listed item ((moreWithin item member).mono (by omega))
    omega

/-- **The search visits every state within its bounds.** This is decision 50's first claim. It holds
when `depth` is within the depth bound, the budget has room for all the states within `depth`, and no
violation within `depth` stops the search early. -/
theorem search_visits_every_state_within_its_bounds (lawful : store.Lawful) {bounds : Bounds}
    {depth : Nat} (deepEnough : depth ≤ bounds.maxDepth) {statesWithin : List State}
    (listed : ∀ other, WithinMoves sys depth other → other ∈ statesWithin)
    (roomEnough : statesWithin.length ≤ bounds.maxStates) (clean : CleanWithin sys bad depth)
    {state : State} (within : WithinMoves sys depth state) :
    state ∈ (search sys store bad bounds).visitedStates := by
  obtain ⟨visited, _, _, ending⟩ := search_report_is_true (sys := sys) lawful bad bounds
  generalize search sys store bad bounds = report at visited ending ⊢
  refine (visited state).mpr ?_
  cases shape : report.ending with
  | foundViolation trail =>
    rw [shape] at ending
    obtain ⟨real, breaks, _⟩ := ending
    refine within.mono (Nat.le_of_not_gt fun shallow => ?_)
    have := clean _ (real.reaches.within.mono (Nat.le_of_lt shallow))
    simp [breaks] at this
  | exhausted =>
    rw [shape] at ending
    obtain ⟨count, _, reached⟩ := within
    exact ending.2 state ⟨count, reached⟩
  | hitDepthBound =>
    rw [shape] at ending
    exact within.mono (by omega)
  | ranOutOfBudget =>
    rw [shape] at ending
    obtain ⟨_, _, more, noRepeats, tooMany, moreWithin⟩ := ending
    refine within.mono (Nat.le_of_not_gt fun shallow => ?_)
    have fits := length_le_of_nodup_of_subset noRepeats
      fun item member => listed item ((moreWithin item member).mono shallow)
    omega

/-- **On a finite system the search decides the rule.** If every reachable state is on `all`, and
both bounds are at least its length, the search never stops short, and it reports a violation exactly
when one is reachable. -/
theorem search_decides_a_finite_system (lawful : store.Lawful) {bounds : Bounds}
    {all : List State} (listed : ∀ state, Reachable sys state → state ∈ all)
    (depthEnough : all.length ≤ bounds.maxDepth) (roomEnough : all.length ≤ bounds.maxStates) :
    ((∃ trail, (search sys store bad bounds).ending = .foundViolation trail) ↔
        ∃ state, Reachable sys state ∧ bad state = true) ∧
      ((search sys store bad bounds).ending = .exhausted ↔
        ∀ state, Reachable sys state → bad state = false) := by
  have reachable : ∀ {depth state}, WithinMoves sys depth state → Reachable sys state := by
    rintro _ _ ⟨count, _, reached⟩
    exact ⟨count, reached⟩
  obtain ⟨visited, noRepeats, _, ending⟩ := search_report_is_true (sys := sys) lawful bad bounds
  generalize search sys store bad bounds = report at visited noRepeats ending ⊢
  cases shape : report.ending with
  | foundViolation trail =>
    rw [shape] at ending
    have breaks := ending.2.1
    have reached := ending.1.reaches
    refine ⟨⟨fun _ => ⟨_, ⟨_, reached⟩, breaks⟩, fun _ => ⟨trail, rfl⟩⟩, ?_, ?_⟩
    · simp
    · intro clean
      have := clean _ ⟨_, reached⟩
      simp [breaks] at this
  | exhausted =>
    rw [shape] at ending
    obtain ⟨clean, closed⟩ := ending
    have allClean : ∀ state, Reachable sys state → bad state = false :=
      fun state reached => clean state (closed state reached)
    refine ⟨⟨?_, ?_⟩, fun _ => allClean, fun _ => rfl⟩
    · rintro ⟨_, found⟩
      cases found
    · rintro ⟨state, reached, breaks⟩
      simp [allClean state reached] at breaks
  | hitDepthBound =>
    rw [shape] at ending
    obtain ⟨_, _, tooFew⟩ := ending
    have fits := length_le_of_nodup_of_subset noRepeats
      fun item member => listed item (reachable ((visited item).mp member))
    omega
  | ranOutOfBudget =>
    rw [shape] at ending
    obtain ⟨_, _, more, moreNoRepeats, tooMany, moreWithin⟩ := ending
    have fits := length_le_of_nodup_of_subset moreNoRepeats
      fun item member => listed item (reachable (moreWithin item member))
    omega

/-! ## The budget and what it prints -/

/-- Each level of `searchLevels` stores more only while the total stays within the budget. -/
theorem searchLevels_keeps_to_budget (maxStates : Nat) {levelsLeft depth : Nat} {seen : Seen}
    {visited frontier : List (Trail State Move)} :
    (searchLevels sys store bad maxStates levelsLeft depth seen visited frontier).visited.length ≤
      max visited.length maxStates := by
  induction levelsLeft generalizing depth seen visited frontier with
  | zero =>
    unfold searchLevels
    split
    · exact Nat.le_max_left _ _
    · split <;> exact Nat.le_max_left _ _
  | succ levelsLeft ih =>
    unfold searchLevels
    dsimp only
    split
    · exact Nat.le_max_left _ _
    · split
      · exact Nat.le_max_left _ _
      · split
        · exact Nat.le_max_left _ _
        · have := ih (depth := depth + 1) (seen := (nextLevel sys store seen frontier).1)
            (visited := visited ++ (nextLevel sys store seen frontier).2)
            (frontier := (nextLevel sys store seen frontier).2)
          simp only [List.length_append] at this ⊢
          omega

/-- **The budget holds.** The search stores no more than its budget, or than the initial states if
they alone are over it: level 0 is always checked. -/
theorem search_keeps_to_budget (bounds : Bounds) :
    (search sys store bad bounds).visited.length ≤
      max (firstLevel sys store).2.length bounds.maxStates :=
  searchLevels_keeps_to_budget bounds.maxStates

/-- **The "never enabled" line is exactly true.** A move on the list is never enabled in any state
within the depth the search reached, and every move it leaves off is enabled in one of them. -/
theorem never_enabled_is_exact (lawful : store.Lawful) (bounds : Bounds) (candidates : List Move)
    (move : Move) :
    move ∈ (search sys store bad bounds).neverEnabled sys candidates ↔
      move ∈ candidates ∧ ∀ state, WithinMoves sys (search sys store bad bounds).depthReached state →
        ∀ after, ¬ Step sys state move after := by
  obtain ⟨visited, _, _, _⟩ := search_report_is_true (sys := sys) lawful bad bounds
  generalize search sys store bad bounds = report at visited ⊢
  simp only [Report.neverEnabled, List.mem_filter, List.all_eq_true]
  refine and_congr_right fun _ => ?_
  constructor
  · intro never state within after step
    have := never state ((visited state).mpr within)
    simp [step.1, step.2] at this
  · intro never state member
    have within := (visited state).mp member
    cases result : sys.step state move with
    | none => simp
    | some after =>
      by_cases listed : move ∈ sys.moves state
      · exact absurd ⟨listed, result⟩ (never state within after)
      · simp [listed]

end Explorer
