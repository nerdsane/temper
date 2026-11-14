import Explorer.Search

/-!
# What the search's report means, and that it is true

`Report.IsTrue` says what a report claims. `search_report_is_true` proves it, for any step function,
any rule and any lawful store. The theorems at the end say the same thing one claim at a time.
-/

namespace Explorer

set_option linter.unusedSectionVars false

variable {State Move Seen : Type} [DecidableEq Move]
variable {sys : System State Move} {store : Store State Seen} {bad : State → Bool}

/-- The trail's moves really run through the step, from an initial state, in `count` moves. This is
S-VERIFY-04's "every path it reports is replayed through the step". -/
def Trail.IsReal (sys : System State Move) (count : Nat) (trail : Trail State Move) : Prop :=
  trail.start ∈ sys.initial ∧ trail.run.length = count ∧
    replay sys trail.start trail.run = some trail.last

/-- No run of at most `depth` moves ends in a state that breaks the rule. -/
def CleanWithin (sys : System State Move) (bad : State → Bool) (depth : Nat) : Prop :=
  ∀ state, WithinMoves sys depth state → bad state = false

/-- The next level really goes over the budget `kind` names. `more` is everything within one move
past `depth`, so the claim is about the level itself and not about how the search counted.

* `maxStates`: the level has something new, and the total is over the budget.
* `bytesPerState`: with that level stored, the store counts at least the budget for each state. This
  can happen while `maxStates` has room. -/
def BudgetKind.IsOver (kind : BudgetKind) (sys : System State Move) (store : Store State Seen)
    (bounds : Bounds) (depth : Nat) : Prop :=
  ∃ more : List State, more.Nodup ∧ more ≠ [] ∧
    (∀ state, state ∈ more ↔ WithinMoves sys (depth + 1) state) ∧
    match kind with
    | .states which =>
      which = bounds.statesBudget ∧ bounds.maxStates < more.length ∧
        ∃ state ∈ more, ¬ WithinMoves sys depth state
    | .bytesPerState => more.length * bounds.bytesPerState ≤ store.bytes (store.holding more)

/-- What a report claims. The first four lines hold however the search ended.

The coverage claim is exact: what it stored is everything within `depthReached` moves and nothing
else, each with an actual run to it. An ending can't overstate how far the search got: only
`hitDepthBound` claims the bound, and `ranOutOfBudget` must both say it stopped short and be right
that the next level goes over the budget it names. This search replays nothing, so it never ends in a
defect: `explore` in `Explorer/RealRun.lean` is what can. -/
def Report.IsTrue (report : Report State Move) (sys : System State Move) (store : Store State Seen)
    (bad : State → Bool) (bounds : Bounds) : Prop :=
  (∀ state, state ∈ report.visitedStates ↔ WithinMoves sys report.depthReached state) ∧
  report.visitedStates.Nodup ∧
  (∀ trail ∈ report.visited, ∃ count ≤ report.depthReached, trail.IsReal sys count) ∧
  report.depthReached ≤ bounds.maxDepth ∧
  match report.ending with
  | .foundViolation trail =>
    trail.IsReal sys report.depthReached ∧ bad trail.last = true ∧
      ∀ count state, count < report.depthReached → Reaches sys count state → bad state = false
  | .exhausted =>
    CleanWithin sys bad report.depthReached ∧
      ∀ state, Reachable sys state → WithinMoves sys report.depthReached state
  | .hitDepthBound =>
    CleanWithin sys bad report.depthReached ∧ report.depthReached = bounds.maxDepth ∧
      bounds.maxDepth < report.visitedStates.length
  | .ranOutOfBudget kind =>
    CleanWithin sys bad report.depthReached ∧ report.depthReached < bounds.maxDepth ∧
      kind.IsOver sys store bounds report.depthReached
  | .checkerDefect _ => False

/-! ## Keeping what's new -/

theorem contains_after_keepNew (lawful : store.Lawful) (seen : Seen)
    (trails : List (Trail State Move)) (state : State) :
    store.contains (keepNew store seen trails).1 state = true ↔
      store.contains seen state = true ∨ state ∈ trails.map Trail.last := by
  induction trails generalizing seen with
  | nil => simp [keepNew]
  | cons trail rest ih =>
    have insert := lawful.contains_insert seen trail.last state
    simp only [keepNew]
    split <;> simp only [ih, insert, List.map_cons, List.mem_cons] <;> grind

/-- What `keepNew` leaves in the store is what it kept, put in in order. -/
theorem keepNew_holds (seen : Seen) (trails : List (Trail State Move)) :
    (keepNew store seen trails).1 =
      ((keepNew store seen trails).2.map Trail.last).foldl
        (fun seen state => store.insert state seen) seen := by
  induction trails generalizing seen with
  | nil => rfl
  | cons trail rest ih =>
    simp only [keepNew]
    split
    · exact ih seen
    · simpa using ih _

theorem kept_is_new (lawful : store.Lawful) {seen : Seen} {trails : List (Trail State Move)}
    {kept : Trail State Move} (h : kept ∈ (keepNew store seen trails).2) :
    kept ∈ trails ∧ store.contains seen kept.last = false := by
  induction trails generalizing seen with
  | nil => simp [keepNew] at h
  | cons trail rest ih =>
    simp only [keepNew] at h
    split at h
    · have := ih h
      grind
    · rcases List.mem_cons.mp h with rfl | later
      · grind
      · have := ih later
        have := lawful.contains_insert seen trail.last kept.last
        grind

theorem new_is_kept (lawful : store.Lawful) {seen : Seen} {trails : List (Trail State Move)}
    {state : State} (listed : state ∈ trails.map Trail.last)
    (fresh : store.contains seen state = false) :
    state ∈ (keepNew store seen trails).2.map Trail.last := by
  induction trails generalizing seen with
  | nil => simp at listed
  | cons trail rest ih =>
    simp only [keepNew]
    split
    · apply ih _ fresh
      grind
    · by_cases same : state = trail.last
      · simp [same]
      · have := lawful.contains_insert seen trail.last state
        simp only [List.map_cons, List.mem_cons]
        right
        apply ih <;> grind

theorem kept_has_no_duplicates (lawful : store.Lawful) (seen : Seen)
    (trails : List (Trail State Move)) :
    ((keepNew store seen trails).2.map Trail.last).Nodup := by
  induction trails generalizing seen with
  | nil => simp [keepNew]
  | cons trail rest ih =>
    simp only [keepNew]
    split
    · exact ih seen
    · simp only [List.map_cons, List.nodup_cons]
      refine ⟨?_, ih _⟩
      intro listed
      obtain ⟨kept, member, same⟩ := List.mem_map.mp listed
      have fresh := (kept_is_new lawful member).2
      have := (lawful.contains_insert seen trail.last kept.last).mpr (Or.inl same)
      grind

/-! ## One level -/

theorem Trail.IsReal.reaches {count : Nat} {trail : Trail State Move}
    (real : trail.IsReal sys count) : Reaches sys count trail.last :=
  ⟨trail.start, real.1, trail.run, real.2.1, real.2.2⟩

theorem Trail.IsReal.extend {count : Nat} {trail : Trail State Move} {move : Move} {after : State}
    (real : trail.IsReal sys count) (step : Step sys trail.last move after) :
    (trail.extend move after).IsReal sys (count + 1) := by
  refine ⟨real.1, ?_, ?_⟩
  · simpa [Trail.run, Trail.extend] using real.2.1
  · simpa [Trail.run, Trail.extend] using replay_snoc real.2.2 step

theorem mem_successors {trail next : Trail State Move} :
    next ∈ successors sys trail ↔
      ∃ move after, Step sys trail.last move after ∧ next = trail.extend move after := by
  simp only [successors, List.mem_filterMap, Option.map_eq_some_iff, Step]
  constructor
  · rintro ⟨move, listed, after, step, rfl⟩
    exact ⟨move, after, ⟨listed, step⟩, rfl⟩
  · rintro ⟨move, after, ⟨listed, step⟩, rfl⟩
    exact ⟨move, listed, after, step, rfl⟩

/-- What holds of the search each time it reaches a new level. -/
structure Level (sys : System State Move) (store : Store State Seen) (bad : State → Bool)
    (depth : Nat) (seen : Seen) (visited frontier : List (Trail State Move)) : Prop where
  seen_is_within : ∀ state, store.contains seen state = true ↔ WithinMoves sys depth state
  seen_holds_visited : seen = store.holding (visited.map Trail.last)
  visited_is_within : ∀ state, state ∈ visited.map Trail.last ↔ WithinMoves sys depth state
  visited_no_duplicates : (visited.map Trail.last).Nodup
  visited_real : ∀ trail ∈ visited, ∃ count ≤ depth, trail.IsReal sys count
  frontier_real : ∀ trail ∈ frontier, trail.IsReal sys depth
  frontier_is_first_reached : ∀ state, state ∈ frontier.map Trail.last ↔
    Reaches sys depth state ∧ ∀ count < depth, ¬ Reaches sys count state
  clean_before : ∀ count state, count < depth → Reaches sys count state → bad state = false
  enough_stored : frontier ≠ [] → depth < visited.length

/-- Level 0 holds these facts. -/
theorem first_level (lawful : store.Lawful) :
    Level sys store bad 0 (firstLevel sys store).1 (firstLevel sys store).2
      (firstLevel sys store).2 := by
  have within : ∀ state : State, WithinMoves sys 0 state ↔ state ∈ sys.initial := by
    intro state
    constructor
    · rintro ⟨count, le, reached⟩
      cases Nat.le_zero.mp le
      exact reaches_zero.mp reached
    · exact fun initial => (reaches_zero.mpr initial).within
  have listed : ∀ state : State,
      state ∈ (sys.initial.map (Trail.atStart (Move := Move))).map Trail.last ↔
        state ∈ sys.initial := by
    intro state
    simp [Trail.atStart]
  have kept : ∀ state : State,
      state ∈ (firstLevel sys store).2.map Trail.last ↔ state ∈ sys.initial := by
    intro state
    constructor
    · intro member
      obtain ⟨trail, inFirst, rfl⟩ := List.mem_map.mp member
      exact (listed _).mp (List.mem_map_of_mem (kept_is_new lawful inFirst).1)
    · intro initial
      exact new_is_kept lawful ((listed _).mpr initial) (lawful.contains_empty _)
  have real : ∀ trail ∈ (firstLevel sys store).2, trail.IsReal sys 0 := by
    intro trail member
    have := (kept_is_new lawful member).1
    obtain ⟨start, initial, rfl⟩ := List.mem_map.mp this
    exact ⟨initial, rfl, rfl⟩
  refine ⟨?_, keepNew_holds _ _, ?_, kept_has_no_duplicates lawful _ _,
    fun trail member => ⟨0, Nat.le_refl _, real trail member⟩, real, ?_, ?_, ?_⟩
  · intro state
    unfold firstLevel
    rw [contains_after_keepNew lawful, within, listed, lawful.contains_empty]
    simp
  · intro state
    rw [kept, within]
  · intro state
    rw [kept, ← reaches_zero]
    simp
  · intro count _ less
    omega
  · intro nonempty
    exact List.length_pos_iff.mpr nonempty

/-- If no state in this level breaks the rule, none within this depth does. -/
theorem Level.clean_within {depth : Nat} {seen : Seen} {visited frontier : List (Trail State Move)}
    (level : Level sys store bad depth seen visited frontier)
    (noneBad : frontier.find? (fun trail => bad trail.last) = none) :
    CleanWithin sys bad depth := by
  rintro state ⟨count, le, reached⟩
  by_cases earlier : ∃ smaller < depth, Reaches sys smaller state
  · obtain ⟨smaller, less, early⟩ := earlier
    exact level.clean_before smaller state less early
  · have atDepth : Reaches sys depth state := by
      rcases Nat.lt_or_eq_of_le le with less | same
      · exact absurd ⟨count, less, reached⟩ earlier
      · exact same ▸ reached
    have inFrontier := (level.frontier_is_first_reached state).mpr
      ⟨atDepth, fun smaller less early => earlier ⟨smaller, less, early⟩⟩
    obtain ⟨trail, member, rfl⟩ := List.mem_map.mp inFrontier
    simpa using List.find?_eq_none.mp noneBad trail member

/-- A state reached one level past `depth` that isn't within `depth` is in the next level. -/
theorem Level.next_is_first_reached (lawful : store.Lawful) {depth : Nat} {seen : Seen}
    {visited frontier : List (Trail State Move)}
    (level : Level sys store bad depth seen visited frontier) (state : State) :
    state ∈ (nextLevel sys store seen frontier).2.map Trail.last ↔
      Reaches sys (depth + 1) state ∧ ∀ count < depth + 1, ¬ Reaches sys count state := by
  unfold nextLevel
  constructor
  · intro member
    obtain ⟨kept, inKept, rfl⟩ := List.mem_map.mp member
    obtain ⟨listed, fresh⟩ := kept_is_new lawful inKept
    obtain ⟨parent, inFrontier, isSuccessor⟩ := List.mem_flatMap.mp listed
    obtain ⟨move, after, step, rfl⟩ := mem_successors.mp isSuccessor
    refine ⟨((level.frontier_real parent inFrontier).extend step).reaches, ?_⟩
    intro count less reached
    have := (level.seen_is_within after).mpr ⟨count, by omega, reached⟩
    simp_all [Trail.extend]
  · rintro ⟨reached, first⟩
    obtain ⟨before, move, reachedBefore, step⟩ := reaches_succ.mp reached
    have beforeInFrontier : before ∈ frontier.map Trail.last := by
      refine (level.frontier_is_first_reached before).mpr ⟨reachedBefore, ?_⟩
      intro smaller less early
      exact first (smaller + 1) (by omega) (early.step step)
    obtain ⟨parent, inFrontier, rfl⟩ := List.mem_map.mp beforeInFrontier
    apply new_is_kept lawful
    · refine List.mem_map.mpr ⟨parent.extend move state, ?_, rfl⟩
      exact List.mem_flatMap.mpr ⟨parent, inFrontier, mem_successors.mpr ⟨move, state, step, rfl⟩⟩
    · cases contained : store.contains seen state with
      | false => rfl
      | true =>
        obtain ⟨count, le, early⟩ := (level.seen_is_within state).mp contained
        exact absurd early (first count (by omega))

/-- One step past `depth`: within `depth`, or first reached at `depth + 1`. -/
theorem within_succ_iff {depth : Nat} {state : State} :
    WithinMoves sys (depth + 1) state ↔
      WithinMoves sys depth state ∨
        (Reaches sys (depth + 1) state ∧ ∀ count < depth + 1, ¬ Reaches sys count state) := by
  constructor
  · rintro ⟨count, le, reached⟩
    by_cases earlier : ∃ smaller ≤ depth, Reaches sys smaller state
    · exact Or.inl earlier
    · right
      have atNext : count = depth + 1 := by
        rcases Nat.lt_or_eq_of_le le with less | same
        · exact absurd ⟨count, by omega, reached⟩ earlier
        · exact same
      refine ⟨atNext ▸ reached, ?_⟩
      intro smaller less early
      exact earlier ⟨smaller, by omega, early⟩
  · rintro (within | ⟨reached, _⟩)
    · exact within.mono (by omega)
    · exact reached.within

/-- The next level, built from this one, holds the same facts one deeper. -/
theorem Level.next (lawful : store.Lawful) {depth : Nat} {seen : Seen}
    {visited frontier : List (Trail State Move)}
    (level : Level sys store bad depth seen visited frontier)
    (noneBad : frontier.find? (fun trail => bad trail.last) = none) (nonempty : frontier ≠ []) :
    Level sys store bad (depth + 1) (nextLevel sys store seen frontier).1
      (visited ++ (nextLevel sys store seen frontier).2) (nextLevel sys store seen frontier).2 := by
  have first := level.next_is_first_reached lawful
  have clean := level.clean_within noneBad
  have real : ∀ trail ∈ (nextLevel sys store seen frontier).2, trail.IsReal sys (depth + 1) := by
    intro trail member
    obtain ⟨parent, inFrontier, isSuccessor⟩ := List.mem_flatMap.mp (kept_is_new lawful member).1
    obtain ⟨move, after, step, rfl⟩ := mem_successors.mp isSuccessor
    exact (level.frontier_real parent inFrontier).extend step
  refine ⟨?_, ?_, ?_, ?_, ?_, real, first, ?_, ?_⟩
  · intro state
    unfold nextLevel
    rw [contains_after_keepNew lawful, level.seen_is_within, within_succ_iff]
    constructor
    · rintro (within | listed)
      · exact Or.inl within
      · obtain ⟨successor, inSuccessors, rfl⟩ := List.mem_map.mp listed
        obtain ⟨parent, inFrontier, isSuccessor⟩ := List.mem_flatMap.mp inSuccessors
        obtain ⟨move, after, step, rfl⟩ := mem_successors.mp isSuccessor
        have reached := ((level.frontier_real parent inFrontier).extend step).reaches
        by_cases earlier : WithinMoves sys depth (parent.extend move after).last
        · exact Or.inl earlier
        · right
          refine ⟨reached, ?_⟩
          intro smaller less early
          exact earlier ⟨smaller, by omega, early⟩
    · rintro (within | firstReached)
      · exact Or.inl within
      · right
        obtain ⟨trail, member, rfl⟩ := List.mem_map.mp ((first state).mpr firstReached)
        exact List.mem_map_of_mem (kept_is_new lawful member).1
  · rw [Store.holding, List.map_append, List.foldl_append, ← Store.holding, ← level.seen_holds_visited]
    exact keepNew_holds _ _
  · intro state
    simp only [List.map_append, List.mem_append]
    rw [level.visited_is_within, first, within_succ_iff]
  · simp only [List.map_append]
    refine List.nodup_append.mpr ⟨level.visited_no_duplicates, kept_has_no_duplicates lawful _ _, ?_⟩
    intro old inVisited new inNext same
    subst same
    have within := (level.visited_is_within old).mp inVisited
    obtain ⟨_, firstReached⟩ := (first old).mp inNext
    obtain ⟨count, le, reached⟩ := within
    exact firstReached count (by omega) reached
  · intro trail member
    rcases List.mem_append.mp member with old | new
    · obtain ⟨count, le, isReal⟩ := level.visited_real trail old
      exact ⟨count, by omega, isReal⟩
    · exact ⟨depth + 1, Nat.le_refl _, real trail new⟩
  · intro count state less reached
    exact clean state ⟨count, by omega, reached⟩
  · intro nextNonempty
    have stored := level.enough_stored nonempty
    have : 0 < (nextLevel sys store seen frontier).2.length :=
      List.length_pos_iff.mpr nextNonempty
    simp only [List.length_append]
    omega

/-! ## The report -/

/-- With nothing new to look at, nothing further can be reached: this level closes the search. -/
theorem Level.closed {depth : Nat} {seen : Seen} {visited : List (Trail State Move)}
    (level : Level sys store bad depth seen visited []) :
    ∀ state, Reachable sys state → WithinMoves sys depth state := by
  rintro state ⟨count, reached⟩
  induction count generalizing state with
  | zero => exact ⟨0, by omega, reached⟩
  | succ count ih =>
    obtain ⟨before, move, reachedBefore, step⟩ := reaches_succ.mp reached
    obtain ⟨smaller, le, early⟩ := ih before reachedBefore
    rcases Nat.lt_or_eq_of_le le with less | same
    · exact ⟨smaller + 1, by omega, early.step step⟩
    · by_cases earlier : ∃ evenSmaller < depth, Reaches sys evenSmaller before
      · obtain ⟨evenSmaller, less, evenEarlier⟩ := earlier
        exact ⟨evenSmaller + 1, by omega, evenEarlier.step step⟩
      · have := (level.frontier_is_first_reached before).mpr
          ⟨same ▸ early, fun smaller less reached => earlier ⟨smaller, less, reached⟩⟩
        simp at this

/-- A budget the next level runs out of really is one it goes over. -/
theorem Level.budget_is_over (lawful : store.Lawful) {bounds : Bounds} {depth : Nat} {seen : Seen}
    {visited frontier : List (Trail State Move)} {kind : BudgetKind}
    (level : Level sys store bad depth seen visited frontier)
    (noneBad : frontier.find? (fun trail => bad trail.last) = none) (nonempty : frontier ≠ [])
    (stop : budgetRunOut store bounds visited.length (nextLevel sys store seen frontier) = some kind) :
    kind.IsOver sys store bounds depth := by
  have next := level.next lawful noneBad nonempty
  have stored := level.enough_stored nonempty
  have someStored : (visited ++ (nextLevel sys store seen frontier).2).map Trail.last ≠ [] := by
    intro none
    have := congrArg List.length none
    simp only [List.length_map, List.length_append, List.length_nil] at this
    omega
  refine ⟨(visited ++ (nextLevel sys store seen frontier).2).map Trail.last,
    next.visited_no_duplicates, someStored, next.visited_is_within, ?_⟩
  unfold budgetRunOut at stop
  split at stop
  · rename_i overStates
    cases stop
    simp only [Bool.and_eq_true, Bool.not_eq_true', decide_eq_true_eq] at overStates
    obtain ⟨hasNew, tooMany⟩ := overStates
    refine ⟨rfl, by simpa using tooMany, ?_⟩
    obtain ⟨trail, member⟩ : ∃ trail, trail ∈ (nextLevel sys store seen frontier).2 := by
      cases shape : (nextLevel sys store seen frontier).2 with
      | nil => simp [shape] at hasNew
      | cons head _ => exact ⟨head, by simp⟩
    refine ⟨trail.last, by simp only [List.mem_map, List.mem_append]; exact ⟨trail, Or.inr member, rfl⟩, ?_⟩
    rintro ⟨count, le, reached⟩
    exact ((level.next_is_first_reached lawful trail.last).mp (List.mem_map_of_mem member)).2 count
      (by omega) reached
  · split at stop
    · rename_i overBytes
      cases stop
      rw [← next.seen_holds_visited]
      simpa using overBytes
    · cases stop

theorem searchLevels_is_true (lawful : store.Lawful) (bounds : Bounds) {levelsLeft depth : Nat}
    {seen : Seen} {visited frontier : List (Trail State Move)}
    (level : Level sys store bad depth seen visited frontier)
    (bound : depth + levelsLeft = bounds.maxDepth) :
    (searchLevels sys store bad bounds levelsLeft depth seen visited frontier).IsTrue
      sys store bad bounds := by
  have inBounds : depth ≤ bounds.maxDepth := by omega
  unfold searchLevels
  split
  · rename_i trail found
    exact ⟨level.visited_is_within, level.visited_no_duplicates, level.visited_real, inBounds,
      level.frontier_real trail (List.mem_of_find?_eq_some found),
      by simpa using List.find?_some found, level.clean_before⟩
  · rename_i noneBad
    split
    · rename_i empty
      cases List.isEmpty_iff.mp empty
      exact ⟨level.visited_is_within, level.visited_no_duplicates, level.visited_real, inBounds,
        level.clean_within noneBad, level.closed⟩
    · rename_i notEmpty
      have nonempty : frontier ≠ [] := fun same => notEmpty (by simp [same])
      split
      · have stored := level.enough_stored nonempty
        have atBound : depth = bounds.maxDepth := by omega
        subst atBound
        exact ⟨level.visited_is_within, level.visited_no_duplicates, level.visited_real, inBounds,
          level.clean_within noneBad, rfl, by simpa [Report.visitedStates] using stored⟩
      · rename_i levelsLeft
        split
        · rename_i kind stop
          have stopsShort : depth < bounds.maxDepth := by omega
          exact ⟨level.visited_is_within, level.visited_no_duplicates, level.visited_real, inBounds,
            level.clean_within noneBad, stopsShort, level.budget_is_over lawful noneBad nonempty stop⟩
        · exact searchLevels_is_true lawful bounds (level.next lawful noneBad nonempty) (by omega)
termination_by levelsLeft

/-- **The report is true.** For any step function, any rule and any lawful store, whatever the
bounds, every claim in `Report.IsTrue` holds of what the search prints. -/
theorem search_report_is_true (lawful : store.Lawful) (bad : State → Bool) (bounds : Bounds) :
    (search sys store bad bounds).IsTrue sys store bad bounds :=
  searchLevels_is_true lawful bounds (first_level lawful) (Nat.zero_add _)

end Explorer
