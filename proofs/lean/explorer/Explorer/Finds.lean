import Explorer.Coverage

/-!
# The search finds a violation if one exists within its bounds

`Report.IsTrue` says what a report claims. Here are the answers a person asks of it, each from that
one theorem: does what it reports happen, does it miss anything within its bounds, does it decide a
finite system, does it keep to its budget, and is the "never enabled" line right.

Bounds here means all of them: the depth, the states and the bytes per state.
-/

namespace Explorer

set_option linter.unusedSectionVars false

variable {State Move Seen Action : Type} [DecidableEq Move] [DecidableEq Action]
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

/-- There is room in the bytes budget for these states: with any of them stored, in any order, the
store counts under `perState` for each one. What a store counts is its own business, so this is
assumed wherever a theorem needs the search not to stop for bytes. -/
def Store.RoomForBytes (store : Store State Seen) (perState : Nat) (states : List State) : Prop :=
  ∀ stored : List State, stored ≠ [] → stored.Nodup → (∀ state ∈ stored, state ∈ states) →
    store.bytes (store.holding stored) < stored.length * perState

/-- With room in both budgets for every state within one move of `reached`, neither budget can be
over there. -/
theorem no_room_needed_past_the_bounds {bounds : Bounds} {kind : BudgetKind} {reached : Nat}
    {states : List State} (listed : ∀ other, WithinMoves sys (reached + 1) other → other ∈ states)
    (roomForStates : states.length ≤ bounds.maxStates)
    (roomForBytes : store.RoomForBytes bounds.bytesPerState states) :
    ¬ kind.IsOver sys store bounds reached := by
  rintro ⟨more, noRepeats, someStored, within, over⟩
  have onList : ∀ state ∈ more, state ∈ states :=
    fun state member => listed state ((within state).mp member)
  cases kind with
  | states which =>
    have fits := length_le_of_nodup_of_subset noRepeats onList
    obtain ⟨_, tooMany, _⟩ := over
    omega
  | bytesPerState =>
    have := roomForBytes more someStored noRepeats onList
    dsimp only at over
    omega

/-- **A reported violation is an actual run.** The trail starts at an initial state, replays through the step
to its last state, and that state breaks the rule. It is also a shortest one: no run with fewer moves
ends in a state that breaks the rule. -/
theorem every_reported_violation_is_a_real_run (lawful : store.Lawful) (bounds : Bounds)
    {trail : Trail State Move} (found : (search sys store bad bounds).ending = .foundViolation trail) :
    trail.start ∈ sys.initial ∧ replay sys trail.start trail.run = some trail.last ∧
      bad trail.last = true ∧
      ∀ count state, count < trail.run.length → Reaches sys count state → bad state = false := by
  obtain ⟨_, _, _, _, ending⟩ := search_report_is_true (sys := sys) lawful bad bounds
  rw [found] at ending
  obtain ⟨⟨start, length, replayed⟩, breaks, clean⟩ := ending
  exact ⟨start, replayed, breaks, by rw [length]; exact clean⟩

/-- **Every stored state has an actual run to it.** Each trail the report holds starts at an initial
state and replays through the step, in no more moves than the depth reached. -/
theorem every_stored_state_has_a_real_run (lawful : store.Lawful) (bounds : Bounds)
    {trail : Trail State Move} (stored : trail ∈ (search sys store bad bounds).visited) :
    trail.start ∈ sys.initial ∧ replay sys trail.start trail.run = some trail.last ∧
      trail.run.length ≤ (search sys store bad bounds).depthReached := by
  obtain ⟨_, _, real, _, _⟩ := search_report_is_true (sys := sys) lawful bad bounds
  obtain ⟨count, le, start, length, replayed⟩ := real trail stored
  exact ⟨start, replayed, length ▸ le⟩

/-- **The search finds a violation if one exists within its bounds.** `depth` must be within the
depth bound, and both budgets must have room for all the states within `depth`, which `statesWithin`
lists: that list is the finite reachable set this theorem assumes, and it needs no list of what sits
beyond `depth`. -/
theorem search_finds_a_violation_within_its_bounds (lawful : store.Lawful) {bounds : Bounds}
    {depth : Nat} {state : State} (within : WithinMoves sys depth state)
    (breaks : bad state = true) (deepEnough : depth ≤ bounds.maxDepth) {statesWithin : List State}
    (listed : ∀ other, WithinMoves sys depth other → other ∈ statesWithin)
    (roomForStates : statesWithin.length ≤ bounds.maxStates)
    (roomForBytes : store.RoomForBytes bounds.bytesPerState statesWithin) :
    ∃ trail, (search sys store bad bounds).ending = .foundViolation trail := by
  have clean : ∀ reached, CleanWithin sys bad reached → reached < depth := by
    intro reached cleanThere
    refine Nat.lt_of_not_ge fun deeper => ?_
    have := cleanThere state (within.mono deeper)
    simp [breaks] at this
  obtain ⟨_, _, _, _, ending⟩ := search_report_is_true (sys := sys) lawful bad bounds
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
  | ranOutOfBudget kind =>
    rw [shape] at ending
    obtain ⟨cleanThere, _, over⟩ := ending
    have shallow := clean _ cleanThere
    exact absurd over (no_room_needed_past_the_bounds
      (fun other inMore => listed other (inMore.mono shallow)) roomForStates roomForBytes)
  | checkerDefect _ =>
    rw [shape] at ending
    exact ending.elim

/-- **The search visits every state within its bounds.** This is decision 50's first claim. It holds
when `depth` is within the depth bound, both budgets have room for all the states within `depth`, and
no violation within `depth` stops the search early. -/
theorem search_visits_every_state_within_its_bounds (lawful : store.Lawful) {bounds : Bounds}
    {depth : Nat} (deepEnough : depth ≤ bounds.maxDepth) {statesWithin : List State}
    (listed : ∀ other, WithinMoves sys depth other → other ∈ statesWithin)
    (roomForStates : statesWithin.length ≤ bounds.maxStates)
    (roomForBytes : store.RoomForBytes bounds.bytesPerState statesWithin)
    (clean : CleanWithin sys bad depth) {state : State} (within : WithinMoves sys depth state) :
    state ∈ (search sys store bad bounds).visitedStates := by
  obtain ⟨visited, _, _, _, ending⟩ := search_report_is_true (sys := sys) lawful bad bounds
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
  | ranOutOfBudget kind =>
    rw [shape] at ending
    obtain ⟨_, _, over⟩ := ending
    refine within.mono (Nat.le_of_not_gt fun shallow => ?_)
    exact no_room_needed_past_the_bounds
      (fun other inMore => listed other (inMore.mono shallow)) roomForStates roomForBytes over
  | checkerDefect _ =>
    rw [shape] at ending
    exact ending.elim

/-- **On a finite system the search decides the rule.** If every reachable state is on `all`, the
depth bound is at least its length and both budgets have room for it, the search never stops short,
and it reports a violation exactly when one is reachable. -/
theorem search_decides_a_finite_system (lawful : store.Lawful) {bounds : Bounds}
    {all : List State} (listed : ∀ state, Reachable sys state → state ∈ all)
    (depthEnough : all.length ≤ bounds.maxDepth) (roomForStates : all.length ≤ bounds.maxStates)
    (roomForBytes : store.RoomForBytes bounds.bytesPerState all) :
    ((∃ trail, (search sys store bad bounds).ending = .foundViolation trail) ↔
        ∃ state, Reachable sys state ∧ bad state = true) ∧
      ((search sys store bad bounds).ending = .exhausted ↔
        ∀ state, Reachable sys state → bad state = false) := by
  have reachable : ∀ {depth state}, WithinMoves sys depth state → Reachable sys state := by
    rintro _ _ ⟨count, _, reached⟩
    exact ⟨count, reached⟩
  obtain ⟨visited, noRepeats, _, _, ending⟩ := search_report_is_true (sys := sys) lawful bad bounds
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
  | ranOutOfBudget kind =>
    rw [shape] at ending
    obtain ⟨_, _, over⟩ := ending
    exact absurd over (no_room_needed_past_the_bounds
      (fun other inMore => listed other (reachable inMore)) roomForStates roomForBytes)
  | checkerDefect _ =>
    rw [shape] at ending
    exact ending.elim

/-! ## The budget and what it prints -/

/-- Each level of `searchLevels` stores more only while the total stays within the budget. -/
theorem searchLevels_keeps_to_budget (bounds : Bounds) {levelsLeft depth : Nat} {seen : Seen}
    {visited frontier : List (Trail State Move)} :
    (searchLevels sys store bad bounds levelsLeft depth seen visited frontier).visited.length ≤
      max visited.length bounds.maxStates := by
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
        · rename_i noStop
          have := ih (depth := depth + 1) (seen := (nextLevel sys store seen frontier).1)
            (visited := visited ++ (nextLevel sys store seen frontier).2)
            (frontier := (nextLevel sys store seen frontier).2)
          have fits : (nextLevel sys store seen frontier).2 = [] ∨
              visited.length + (nextLevel sys store seen frontier).2.length ≤ bounds.maxStates := by
            unfold budgetRunOut at noStop
            split at noStop
            · cases noStop
            · rename_i underStates
              simp only [Bool.and_eq_true, Bool.not_eq_true', decide_eq_true_eq, not_and,
                List.isEmpty_eq_false_iff, Nat.not_lt] at underStates
              by_cases empty : (nextLevel sys store seen frontier).2 = []
              · exact Or.inl empty
              · exact Or.inr (underStates empty)
          simp only [List.length_append] at this ⊢
          rcases fits with empty | fits
          · have nothingNew : (nextLevel sys store seen frontier).2.length = 0 := by simp [empty]
            omega
          · omega

/-- **The budget holds.** The report claims no more states than the budget, or than the initial states
if they alone are over it: level 0 is always stored and checked, and states count only when new. A
store can hold more than this for a moment, from a level the search then doesn't claim. -/
theorem search_keeps_to_budget (bounds : Bounds) :
    (search sys store bad bounds).visited.length ≤
      max (firstLevel sys store).2.length bounds.maxStates :=
  searchLevels_keeps_to_budget bounds

/-- Each level after the first is claimed only if the store's bytes stayed under the budget. -/
theorem searchLevels_keeps_to_bytes (bounds : Bounds) {levelsLeft depth : Nat} {seen : Seen}
    {visited frontier : List (Trail State Move)}
    (holds : seen = store.holding (visited.map Trail.last))
    (under : depth = 0 ∨ store.bytes seen < visited.length * bounds.bytesPerState) :
    (searchLevels sys store bad bounds levelsLeft depth seen visited frontier).depthReached = 0 ∨
      store.bytes (store.holding (searchLevels sys store bad bounds levelsLeft depth seen visited
        frontier).visitedStates) <
        (searchLevels sys store bad bounds levelsLeft depth seen visited frontier).visited.length *
          bounds.bytesPerState := by
  have stays : depth = 0 ∨ store.bytes (store.holding (visited.map Trail.last)) <
      visited.length * bounds.bytesPerState := holds ▸ under
  induction levelsLeft generalizing depth seen visited frontier with
  | zero =>
    unfold searchLevels
    split
    · exact stays
    · split <;> exact stays
  | succ levelsLeft ih =>
    unfold searchLevels
    dsimp only
    split
    · exact stays
    · split
      · exact stays
      · split
        · exact stays
        · rename_i noStop
          have nextHolds : (nextLevel sys store seen frontier).1 =
              store.holding ((visited ++ (nextLevel sys store seen frontier).2).map Trail.last) := by
            rw [Store.holding, List.map_append, List.foldl_append, ← Store.holding, ← holds]
            exact keepNew_holds _ _
          have nextUnder : store.bytes (nextLevel sys store seen frontier).1 <
              (visited ++ (nextLevel sys store seen frontier).2).length * bounds.bytesPerState := by
            unfold budgetRunOut at noStop
            split at noStop
            · cases noStop
            · split at noStop
              · cases noStop
              · rename_i underBytes
                simpa using underBytes
          exact ih nextHolds (Or.inr nextUnder) (Or.inr (nextHolds ▸ nextUnder))

/-- **The bytes budget holds.** Once past level 0, which is always stored and checked, a report claims
no level that took the store to the bytes budget. Unlike the states budget, this one is read only once
a level is complete, so it can stop a search with `maxStates` to spare. -/
theorem search_keeps_to_bytes_budget (bounds : Bounds) :
    (search sys store bad bounds).depthReached = 0 ∨
      store.bytes (store.holding (search sys store bad bounds).visitedStates) <
        (search sys store bad bounds).visited.length * bounds.bytesPerState :=
  searchLevels_keeps_to_bytes bounds (keepNew_holds _ _) (Or.inl rfl)

/-! ## The "never enabled" line -/

/-- A state enables an action exactly when a move of that action really steps there. -/
theorem enables_iff {actionOf : Move → Action} {state : State} {action : Action} :
    enables sys actionOf state action = true ↔
      ∃ move after, actionOf move = action ∧ Step sys state move after := by
  unfold enables
  rw [List.any_eq_true]
  constructor
  · rintro ⟨move, listed, isEnabled⟩
    simp only [Bool.and_eq_true, decide_eq_true_eq] at isEnabled
    obtain ⟨after, step⟩ := Option.isSome_iff_exists.mp isEnabled.2
    exact ⟨move, after, isEnabled.1, listed, step⟩
  · rintro ⟨move, after, same, listed, step⟩
    exact ⟨move, listed, by simp [same, step]⟩

/-- What the line says of one action, in terms of the states the report stores. -/
theorem mem_neverEnabled {report : Report State Move} {actionOf : Move → Action}
    {actions : List Action} {action : Action} :
    action ∈ report.neverEnabled sys actionOf actions ↔
      action ∈ actions ∧ ∀ state ∈ report.visitedStates, ∀ move after,
        Step sys state move after → actionOf move ≠ action := by
  simp only [Report.neverEnabled, List.mem_filter, List.all_eq_true, Bool.not_eq_true']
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

/-- **The "never enabled" line is exactly true**, with no shortcut on. An action on the list has no
move that runs in any state within the depth the search reached, and every action it leaves off has
one that does. With renaming on see `never_enabled_is_exact_up_to_renaming`, and with one order on
see `Explorer/OneOrder.lean`. -/
theorem never_enabled_is_exact (lawful : store.Lawful) (bounds : Bounds) (actionOf : Move → Action)
    (actions : List Action) (action : Action) :
    action ∈ (search sys store bad bounds).neverEnabled sys actionOf actions ↔
      action ∈ actions ∧ ∀ state, WithinMoves sys (search sys store bad bounds).depthReached state →
        ∀ move after, Step sys state move after → actionOf move ≠ action := by
  obtain ⟨visited, _, _, _, _⟩ := search_report_is_true (sys := sys) lawful bad bounds
  generalize search sys store bad bounds = report at visited ⊢
  rw [mem_neverEnabled]
  simp only [visited]

end Explorer
