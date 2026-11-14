import Explorer.Finds

/-!
# Trying only one order of independent moves

S-VERIFY-04: the search "tries only one order of moves that neither write nor read each other's
records nor both write records that one rule reads". The search here is the ordinary one, run on
`sys.tryingOnly tried`: in each state it takes only the moves `tried` picks, and defers the rest.

`SafeToDefer` is what `tried` must do. `Explorer/Footprints.lean` shows that S-VERIFY-04's rule about
records gives `Independent`, the first half of it.

**This shortcut changes depth.** Renaming and hashing don't, and this one does: a deferred move runs
later, so a violation `count` moves away in the actual system can be further away in the reduced one.
`Examples.one_order_moves_a_violation_one_level_deeper` has a violation one move away that a reduced
search misses at depth 1 and finds at depth 2. So:

* an exhausted reduced search means no violation at any depth (`one_order_exhausted_means_clean`);
* a reduced search to depth `count * (maxRank + 1)` covers `count` actual moves
  (`one_order_finds_a_violation`), and that example shows less isn't enough at `count` 1 and `maxRank` 1;
* "explored to depth N" under this shortcut means N moves of the **reduced** search, not N actual moves.

The "never enabled" line reads every move at each stored state, deferred ones too. Then it loses nothing
either: what an actual run can enable, a stored state enables (`one_order_keeps_what_can_run`), and the
rule doesn't come into it.
-/

namespace Explorer

set_option linter.unusedSectionVars false

variable {State Move Seen Action : Type} [DecidableEq Move] [DecidableEq Action]

/-- The same system, trying in each state only the moves `tried` picks. -/
def System.tryingOnly (sys : System State Move) (tried : State → Move → Bool) : System State Move where
  initial := sys.initial
  moves state := (sys.moves state).filter (tried state)
  step := sys.step

/-- The rule can't see this move: it never changes whether a state breaks the rule. -/
def Unseen (sys : System State Move) (bad : State → Bool) (move : Move) : Prop :=
  ∀ before after, Step sys before move after → bad after = bad before

/-- `deferred` can run after `tried` instead of before it, with the same result. -/
structure Independent (sys : System State Move) (bad : State → Bool) (deferred tried : Move) :
    Prop where
  /-- If `deferred` then `tried` runs, `tried` then `deferred` runs and ends in the same state. -/
  swap : ∀ {start middle last}, Step sys start deferred middle → Step sys middle tried last →
    ∃ other, Step sys start tried other ∧ Step sys other deferred last
  /-- If both can run, neither stops the other, and both orders end in the same state. -/
  diamond : ∀ {start afterDeferred afterTried}, Step sys start deferred afterDeferred →
    Step sys start tried afterTried →
    ∃ last, Step sys afterDeferred tried last ∧ Step sys afterTried deferred last
  /-- The two don't both write what the rule reads. -/
  oneUnseen : Unseen sys bad deferred ∨ Unseen sys bad tried

/-- What `tried` must do for no violation to be lost. These are assumptions. -/
structure SafeToDefer (sys : System State Move) (bad : State → Bool) (tried : State → Move → Bool)
    (rank : State → Nat) (maxRank : Nat) : Prop where
  /-- Any run of deferred moves stays independent of every move tried. A deferred move can't turn
  into one that touches what a tried move touches. -/
  independent : ∀ state run last, replay sys state run = some last →
    (∀ move ∈ run, tried state move = false) →
    ∀ move ∈ run, ∀ other, tried state other = true → Independent sys bad move other
  /-- If anything can run, something tried can run. -/
  triesSomething : ∀ state move after, Step sys state move after →
    ∃ other next, tried state other = true ∧ Step sys state other next
  /-- A deferred move can't be put off for ever. Each step taken while a move that could run is
  deferred brings `rank` down, so no cycle consists only of such steps. In a finite system this says
  the same as "every cycle of the reduced search has a state that defers nothing that could run". -/
  deferringEnds : ∀ state other next move after, tried state other = true →
    Step sys state other next → tried state move = false → Step sys state move after →
    rank next < rank state
  /-- How far a move can be put off. -/
  rankBounded : ∀ state, rank state ≤ maxRank

variable {sys : System State Move} {bad : State → Bool} {tried : State → Move → Bool}

theorem step_tryingOnly {before after : State} {move : Move} :
    Step (sys.tryingOnly tried) before move after ↔
      Step sys before move after ∧ tried before move = true := by
  simp only [Step, System.tryingOnly, List.mem_filter]
  exact and_right_comm

/-- **Nothing is made up.** A run of the reduced search is an actual run. -/
theorem replay_of_tryingOnly {state last : State} {run : List Move}
    (replayed : replay (sys.tryingOnly tried) state run = some last) :
    replay sys state run = some last := by
  induction run generalizing state with
  | nil => exact replayed
  | cons move rest ih =>
    obtain ⟨next, step, tail⟩ := replay_cons.mp replayed
    exact replay_cons.mpr ⟨next, (step_tryingOnly.mp step).1, ih tail⟩

theorem reaches_of_tryingOnly {count : Nat} {state : State}
    (reached : Reaches (sys.tryingOnly tried) count state) : Reaches sys count state :=
  let ⟨start, initial, run, length, replayed⟩ := reached
  ⟨start, initial, run, length, replay_of_tryingOnly replayed⟩

/-- Splits a run at the first move `tried` picks. -/
theorem first_tried {state : State} {run : List Move} (some : ∃ move ∈ run, tried state move = true) :
    ∃ before move after, run = before ++ move :: after ∧
      (∀ earlier ∈ before, tried state earlier = false) ∧ tried state move = true := by
  induction run with
  | nil => simp at some
  | cons head rest ih =>
    cases isTried : tried state head with
    | true => exact ⟨[], head, rest, rfl, by simp, isTried⟩
    | false =>
      obtain ⟨move, member, moveTried⟩ := some
      have inRest : move ∈ rest := by
        rcases List.mem_cons.mp member with same | later
        · simp [same, isTried] at moveTried
        · exact later
      obtain ⟨before, found, after, rfl, deferred, foundTried⟩ := ih ⟨move, inRest, moveTried⟩
      refine ⟨head :: before, found, after, rfl, ?_, foundTried⟩
      intro earlier member
      rcases List.mem_cons.mp member with same | later
      · exact same ▸ isTried
      · exact deferred earlier later

/-- A move independent of a whole run can run before it instead of after it. -/
theorem bring_to_front {other : Move} {before : List Move}
    (independent : ∀ move ∈ before, Independent sys bad move other) {start middle last : State}
    (run : replay sys start before = some middle) (step : Step sys middle other last) :
    ∃ front, Step sys start other front ∧ replay sys front before = some last := by
  induction before generalizing start with
  | nil =>
    cases run
    exact ⟨last, step, rfl⟩
  | cons move rest ih =>
    obtain ⟨next, first, tail⟩ := replay_cons.mp run
    obtain ⟨front, moved, afterMoved⟩ :=
      ih (fun other member => independent other (List.mem_cons_of_mem _ member)) tail
    obtain ⟨swapped, stepOther, stepMove⟩ := (independent move (by simp)).swap first moved
    exact ⟨swapped, stepOther, replay_cons.mpr ⟨front, stepMove, afterMoved⟩⟩

/-- A move that can run first, independent of a whole run, can still run after it. -/
theorem carry_along {other : Move} {run : List Move}
    (independent : ∀ move ∈ run, Independent sys bad move other) {start ahead last : State}
    (replayed : replay sys start run = some last) (step : Step sys start other ahead) :
    ∃ end_, replay sys ahead run = some end_ ∧ Step sys last other end_ := by
  induction run generalizing start ahead with
  | nil =>
    cases replayed
    exact ⟨ahead, rfl, step⟩
  | cons move rest ih =>
    obtain ⟨next, first, tail⟩ := replay_cons.mp replayed
    obtain ⟨both, otherAfter, moveAfter⟩ := (independent move (by simp)).diamond first step
    obtain ⟨end_, rest', final⟩ :=
      ih (fun other member => independent other (List.mem_cons_of_mem _ member)) tail otherAfter
    exact ⟨end_, replay_cons.mpr ⟨both, moveAfter, rest'⟩, final⟩

/-- A run of moves the rule can't see doesn't change what it says. -/
theorem unseen_run {run : List Move} (unseen : ∀ move ∈ run, Unseen sys bad move)
    {start last : State} (replayed : replay sys start run = some last) : bad last = bad start := by
  induction run generalizing start with
  | nil => cases replayed; rfl
  | cons move rest ih =>
    obtain ⟨next, first, tail⟩ := replay_cons.mp replayed
    rw [ih (fun other member => unseen other (List.mem_cons_of_mem _ member)) tail,
      unseen move (by simp) _ _ first]

/-- The step behind `one_order_keeps_a_violation`. The extra count of `maxRank - rank state` is what lets
each actual move pay for all the deferring before it, and no more. -/
theorem one_order_keeps_a_violation_counting {rank : State → Nat} {maxRank : Nat}
    (safe : SafeToDefer sys bad tried rank maxRank) {state last : State} {run : List Move}
    (replayed : replay sys state run = some last) (breaks : bad last = true) :
    ∃ reduced reached, replay (sys.tryingOnly tried) state reduced = some reached ∧
      bad reached = true ∧
      (reduced = [] ∨ reduced.length + (maxRank - rank state) ≤ run.length * (maxRank + 1)) := by
  by_cases someTried : ∃ move ∈ run, tried state move = true
  · -- Something on the run is tried now: bring the first such move to the front.
    obtain ⟨before, move, after, isRun, deferred, moveTried⟩ := first_tried someTried
    have split : replay sys state (before ++ move :: after) = some last := isRun ▸ replayed
    obtain ⟨middle, toMiddle, rest⟩ := replay_of_append split
    obtain ⟨next, step, toLast⟩ := replay_cons.mp rest
    obtain ⟨front, stepFront, frontRun⟩ := bring_to_front
      (fun other member => safe.independent state before middle toMiddle deferred other member move
        moveTried) toMiddle step
    have shorter : (before ++ after).length + 1 = run.length := by
      rw [isRun]
      simp only [List.length_append, List.length_cons]
      omega
    obtain ⟨reduced, reached, reducedRun, reachedBreaks, length⟩ :=
      one_order_keeps_a_violation_counting safe (replay_append frontRun toLast) breaks
    refine ⟨move :: reduced, reached,
      replay_cons.mpr ⟨front, step_tryingOnly.mpr ⟨stepFront, moveTried⟩, reducedRun⟩,
      reachedBreaks, Or.inr ?_⟩
    have bounded := safe.rankBounded front
    have boundedHere := safe.rankBounded state
    have spread : run.length * (maxRank + 1) =
        (before ++ after).length * (maxRank + 1) + (maxRank + 1) := by
      rw [← shorter, Nat.succ_mul]
    simp only [List.length_cons]
    rcases length with empty | length
    · simp only [empty, List.length_nil]
      omega
    · omega
  · -- Nothing on the run is tried now, so the whole run is deferred.
    have allDeferred : ∀ move ∈ run, tried state move = false := by
      intro move member
      cases isTried : tried state move with
      | false => rfl
      | true => exact absurd ⟨move, member, isTried⟩ someTried
    by_cases empty : run = []
    · rw [empty] at replayed
      cases replayed
      exact ⟨[], state, rfl, breaks, Or.inl rfl⟩
    · obtain ⟨first, rest, isRun⟩ := List.exists_cons_of_ne_nil empty
      have firstOnRun : first ∈ run := by simp [isRun]
      obtain ⟨next, firstStep, _⟩ := replay_cons.mp (isRun ▸ replayed)
      obtain ⟨other, ahead, otherTried, otherStep⟩ := safe.triesSomething state first next firstStep
      have independent := fun move member =>
        safe.independent state run last replayed allDeferred move member other otherTried
      by_cases otherUnseen : Unseen sys bad other
      · -- The rule can't see the tried move: run it first, and the run still ends in a violation.
        obtain ⟨final, aheadRun, lastStep⟩ := carry_along independent replayed otherStep
        have finalBreaks : bad final = true := by
          rw [otherUnseen _ _ lastStep]
          exact breaks
        have lower : rank ahead < rank state :=
          safe.deferringEnds state other ahead first next otherTried otherStep
            (allDeferred first firstOnRun) firstStep
        obtain ⟨reduced, reached, reducedRun, reachedBreaks, length⟩ :=
          one_order_keeps_a_violation_counting safe aheadRun finalBreaks
        refine ⟨other :: reduced, reached,
          replay_cons.mpr ⟨ahead, step_tryingOnly.mpr ⟨otherStep, otherTried⟩, reducedRun⟩,
          reachedBreaks, Or.inr ?_⟩
        have boundedHere := safe.rankBounded state
        have someMoves : 0 < run.length := by simp [isRun]
        have atLeastOne : maxRank + 1 ≤ run.length * (maxRank + 1) :=
          Nat.le_mul_of_pos_left _ someMoves
        simp only [List.length_cons]
        rcases length with none | length
        · simp only [none, List.length_nil]
          omega
        · omega
      · -- The rule can see the tried move, so it can't see any move on the run, and the run didn't
        -- change what the rule says: `state` itself already breaks the rule.
        have runUnseen : ∀ move ∈ run, Unseen sys bad move := fun move member =>
          (independent move member).oneUnseen.resolve_right otherUnseen
        have stateBreaks : bad state = true := by
          rw [← unseen_run runUnseen replayed]
          exact breaks
        exact ⟨[], state, rfl, stateBreaks, Or.inl rfl⟩
termination_by (run.length, rank state)
decreasing_by
  · exact Prod.Lex.left _ _ (by omega)
  · exact Prod.Lex.right _ lower

/-- **The shortcut loses no violation.** If an actual run from `state` ends in a violation, a run of the
reduced search from `state` ends in one too, and it is at most `run.length * (maxRank + 1)` moves long.
It need not be the same state: if the rule can see a move, the reduced search may stop at an earlier
state that already breaks the rule. -/
theorem one_order_keeps_a_violation {rank : State → Nat} {maxRank : Nat}
    (safe : SafeToDefer sys bad tried rank maxRank) {state last : State} {run : List Move}
    (replayed : replay sys state run = some last) (breaks : bad last = true) :
    ∃ reduced reached, replay (sys.tryingOnly tried) state reduced = some reached ∧
      bad reached = true ∧ reduced.length ≤ run.length * (maxRank + 1) := by
  obtain ⟨reduced, reached, reducedRun, reachedBreaks, length⟩ :=
    one_order_keeps_a_violation_counting safe replayed breaks
  refine ⟨reduced, reached, reducedRun, reachedBreaks, ?_⟩
  rcases length with empty | length
  · simp [empty]
  · omega

/-- **A violation is found when the reduced depth allows for deferring.** A violation within `count`
actual moves is found if the depth bound is at least `count * (maxRank + 1)` and both budgets have room
for the states of the reduced search within that depth. -/
theorem one_order_finds_a_violation {Seen : Type} {store : Store State Seen} (lawful : store.Lawful)
    {rank : State → Nat} {maxRank : Nat} (safe : SafeToDefer sys bad tried rank maxRank)
    {bounds : Bounds} {count : Nat} {state : State} (within : WithinMoves sys count state)
    (breaks : bad state = true) (deepEnough : count * (maxRank + 1) ≤ bounds.maxDepth)
    {statesWithin : List State}
    (listed : ∀ other, WithinMoves (sys.tryingOnly tried) (count * (maxRank + 1)) other →
      other ∈ statesWithin)
    (roomForStates : statesWithin.length ≤ bounds.maxStates)
    (roomForBytes : store.RoomForBytes bounds.bytesPerState statesWithin) :
    ∃ trail, (search (sys.tryingOnly tried) store bad bounds).ending = .foundViolation trail := by
  obtain ⟨moves, atMost, start, initial, run, length, replayed⟩ := within
  obtain ⟨reduced, reached, reducedRun, reachedBreaks, reducedLength⟩ :=
    one_order_keeps_a_violation safe replayed breaks
  have short : reduced.length ≤ count * (maxRank + 1) := by
    have grow : run.length * (maxRank + 1) ≤ count * (maxRank + 1) := by
      rw [length]
      exact Nat.mul_le_mul_right _ atMost
    omega
  exact search_finds_a_violation_within_its_bounds lawful
    ⟨reduced.length, short, start, initial, reduced, rfl, reducedRun⟩
    reachedBreaks deepEnough listed roomForStates roomForBytes

/-- The actual depth a reduced search has covered, once it has seen no violation within `reducedDepth`. -/
theorem clean_of_one_order_clean {rank : State → Nat} {maxRank : Nat}
    (safe : SafeToDefer sys bad tried rank maxRank) {reducedDepth count : Nat}
    (enough : count * (maxRank + 1) ≤ reducedDepth)
    (clean : CleanWithin (sys.tryingOnly tried) bad reducedDepth) : CleanWithin sys bad count := by
  rintro state ⟨moves, atMost, start, initial, run, length, replayed⟩
  cases isBad : bad state with
  | false => rfl
  | true =>
    obtain ⟨reduced, reached, reducedRun, reachedBreaks, reducedLength⟩ :=
      one_order_keeps_a_violation safe replayed isBad
    have short : reduced.length ≤ reducedDepth := by
      have grow : run.length * (maxRank + 1) ≤ count * (maxRank + 1) := by
        rw [length]
        exact Nat.mul_le_mul_right _ atMost
      omega
    have := clean reached ⟨reduced.length, short, start, initial, reduced, rfl, reducedRun⟩
    simp [reachedBreaks] at this

/-- What a report of the reduced search means **about the actual system**. A depth it reached says only
how far the reduced search went: it covers `count` actual moves once `count * (maxRank + 1)` is within
that depth. -/
def Report.IsTrueTryingOneOrder (report : Report State Move) (sys : System State Move)
    (bad : State → Bool) (maxRank : Nat) : Prop :=
  match report.ending with
  | .foundViolation trail => trail.IsReal sys report.depthReached ∧ bad trail.last = true
  | .exhausted => ∀ state, Reachable sys state → bad state = false
  | .hitDepthBound | .ranOutOfBudget _ =>
    ∀ count, count * (maxRank + 1) ≤ report.depthReached → CleanWithin sys bad count
  | .checkerDefect _ => False

/-- **Trying one order keeps the report true.** A reported violation is an actual run. An exhausted
search means no violation at any depth. A search that stops at a bound claims only the actual depth its
reduced depth covers. -/
theorem search_trying_one_order_is_true {store : Store State Seen} (lawful : store.Lawful)
    {rank : State → Nat} {maxRank : Nat} (safe : SafeToDefer sys bad tried rank maxRank)
    (bounds : Bounds) :
    (search (sys.tryingOnly tried) store bad bounds).IsTrueTryingOneOrder sys bad maxRank := by
  obtain ⟨_, _, _, _, ending⟩ :=
    search_report_is_true (sys := sys.tryingOnly tried) lawful bad bounds
  generalize search (sys.tryingOnly tried) store bad bounds = report at ending ⊢
  unfold Report.IsTrueTryingOneOrder
  cases shape : report.ending with
  | foundViolation trail =>
    simp only [shape] at ending ⊢
    obtain ⟨⟨start, length, replayed⟩, breaks, _⟩ := ending
    exact ⟨⟨start, length, replay_of_tryingOnly replayed⟩, breaks⟩
  | exhausted =>
    simp only [shape] at ending ⊢
    obtain ⟨clean, closed⟩ := ending
    rintro state ⟨count, reached⟩
    have allClean : ∀ depth, CleanWithin (sys.tryingOnly tried) bad depth := by
      rintro depth other ⟨moves, _, reachedOther⟩
      exact clean other (closed other ⟨moves, reachedOther⟩)
    exact clean_of_one_order_clean safe (Nat.le_refl _) (allClean _) state ⟨count, Nat.le_refl _, reached⟩
  | hitDepthBound =>
    simp only [shape] at ending ⊢
    exact fun _ enough => clean_of_one_order_clean safe enough ending.1
  | ranOutOfBudget kind =>
    simp only [shape] at ending ⊢
    exact fun _ enough => clean_of_one_order_clean safe enough ending.1
  | checkerDefect _ =>
    simp only [shape] at ending

/-- **An exhausted reduced search means no violation at any depth.** The plain statement of the case
above, and the one a person will want. -/
theorem one_order_exhausted_means_clean {store : Store State Seen} (lawful : store.Lawful)
    {rank : State → Nat} {maxRank : Nat} (safe : SafeToDefer sys bad tried rank maxRank)
    {bounds : Bounds} (exhausted : (search (sys.tryingOnly tried) store bad bounds).ending = .exhausted) :
    ∀ state, Reachable sys state → bad state = false := by
  have true_ := search_trying_one_order_is_true (bad := bad) lawful safe bounds
  unfold Report.IsTrueTryingOneOrder at true_
  rw [exhausted] at true_
  exact true_

/-! ## The "never enabled" line under one order -/

/-- Where a split of `run ++ [move]` falls: at `move` itself, or somewhere on `run`. -/
theorem split_of_end {run before rest : List Move} {move found : Move}
    (split : run ++ [move] = before ++ found :: rest) :
    (rest = [] ∧ found = move ∧ before = run) ∨
      ∃ shorter, rest = shorter ++ [move] ∧ run = before ++ found :: shorter := by
  rcases List.eq_nil_or_concat rest with empty | ⟨shorter, final, isRest⟩
  · subst empty
    obtain ⟨same, atEnd⟩ := List.append_inj' split rfl
    simp only [List.cons.injEq, and_true] at atEnd
    exact Or.inl ⟨rfl, atEnd.symm, same.symm⟩
  · rw [List.concat_eq_append] at isRest
    subst isRest
    rw [show before ++ found :: (shorter ++ [final]) = (before ++ found :: shorter) ++ [final] by
      simp] at split
    obtain ⟨same, atEnd⟩ := List.append_inj' split rfl
    simp only [List.cons.injEq, and_true] at atEnd
    subst atEnd
    exact Or.inr ⟨shorter, rfl, same⟩

/-- The step behind `one_order_keeps_what_can_run`. -/
theorem one_order_keeps_what_can_run_counting {rank : State → Nat} {maxRank : Nat}
    (safe : SafeToDefer sys bad tried rank maxRank) {state last after : State} {run : List Move}
    {move : Move} (replayed : replay sys state run = some last) (step : Step sys last move after) :
    ∃ reduced reached next, replay (sys.tryingOnly tried) state reduced = some reached ∧
      Step sys reached move next ∧
      (reduced = [] ∨ reduced.length + (maxRank - rank state) ≤ run.length * (maxRank + 1)) := by
  have whole : replay sys state (run ++ [move]) = some after := replay_snoc replayed step
  by_cases someTried : ∃ other ∈ run ++ [move], tried state other = true
  · obtain ⟨before, found, rest, isRun, deferred, foundTried⟩ := first_tried someTried
    have split : replay sys state (before ++ found :: rest) = some after := isRun ▸ whole
    obtain ⟨middle, toMiddle, tail⟩ := replay_of_append split
    obtain ⟨next, foundStep, toAfter⟩ := replay_cons.mp tail
    obtain ⟨front, stepFront, frontRun⟩ := bring_to_front
      (fun other member => safe.independent state before middle toMiddle deferred other member found
        foundTried) toMiddle foundStep
    rcases split_of_end isRun with ⟨_, same, _⟩ | ⟨shorter, isRest, isRunBefore⟩
    · -- The move itself is the first one tried, so it can already run here.
      subst same
      exact ⟨[], state, front, rfl, stepFront, Or.inl rfl⟩
    · -- Something earlier on the run is tried: bring it to the front, and go on with what's left.
      subst isRest
      obtain ⟨newLast, frontRest, lastStep⟩ : ∃ newLast, replay sys front (before ++ shorter) = some newLast ∧
          Step sys newLast move after := by
        have combined := replay_append frontRun toAfter
        rw [show before ++ (shorter ++ [move]) = (before ++ shorter) ++ [move] by simp] at combined
        obtain ⟨newLast, toNew, last⟩ := replay_of_append combined
        obtain ⟨other, finalStep, done⟩ := replay_cons.mp last
        cases done
        exact ⟨newLast, toNew, finalStep⟩
      obtain ⟨reduced, reached, next', reducedRun, enabled, length⟩ :=
        one_order_keeps_what_can_run_counting safe frontRest lastStep
      refine ⟨found :: reduced, reached, next',
        replay_cons.mpr ⟨front, step_tryingOnly.mpr ⟨stepFront, foundTried⟩, reducedRun⟩, enabled,
        Or.inr ?_⟩
      have bounded := safe.rankBounded front
      have boundedHere := safe.rankBounded state
      have shorterRun : (before ++ shorter).length + 1 = run.length := by
        rw [isRunBefore]
        simp only [List.length_append, List.length_cons]
        omega
      have spread : run.length * (maxRank + 1) =
          (before ++ shorter).length * (maxRank + 1) + (maxRank + 1) := by
        rw [← shorterRun, Nat.succ_mul]
      simp only [List.length_cons]
      rcases length with empty | length
      · simp only [empty, List.length_nil]
        omega
      · omega
  · -- Nothing on the run or the move is tried now.
    have allDeferred : ∀ other ∈ run ++ [move], tried state other = false := by
      intro other member
      cases isTried : tried state other with
      | false => rfl
      | true => exact absurd ⟨other, member, isTried⟩ someTried
    by_cases empty : run = []
    · -- The move runs here, in a state the search stores, though it is deferred.
      subst empty
      cases replayed
      exact ⟨[], state, after, rfl, step, Or.inl rfl⟩
    · obtain ⟨first, rest, isRun⟩ := List.exists_cons_of_ne_nil empty
      obtain ⟨next, firstStep, _⟩ := replay_cons.mp (isRun ▸ replayed)
      obtain ⟨other, ahead, otherTried, otherStep⟩ := safe.triesSomething state first next firstStep
      have independent := fun deferred member =>
        safe.independent state (run ++ [move]) after whole allDeferred deferred member other otherTried
      obtain ⟨final, aheadRun, lastStep⟩ := carry_along
        (fun deferred member => independent deferred (List.mem_append_left _ member)) replayed otherStep
      obtain ⟨_, _, moveAfter⟩ := (independent move (by simp)).diamond step lastStep
      have lower : rank ahead < rank state :=
        safe.deferringEnds state other ahead first next otherTried otherStep
          (allDeferred first (by simp [isRun])) firstStep
      obtain ⟨reduced, reached, next', reducedRun, enabled, length⟩ :=
        one_order_keeps_what_can_run_counting safe aheadRun moveAfter
      refine ⟨other :: reduced, reached, next',
        replay_cons.mpr ⟨ahead, step_tryingOnly.mpr ⟨otherStep, otherTried⟩, reducedRun⟩, enabled,
        Or.inr ?_⟩
      have boundedHere := safe.rankBounded state
      have someMoves : 0 < run.length := by simp [isRun]
      have atLeastOne : maxRank + 1 ≤ run.length * (maxRank + 1) :=
        Nat.le_mul_of_pos_left _ someMoves
      simp only [List.length_cons]
      rcases length with none | length
      · simp only [none, List.length_nil]
        omega
      · omega
termination_by (run.length, rank state)
decreasing_by
  · simp only [isRunBefore, List.length_append, List.length_cons]
    exact Prod.Lex.left _ _ (by omega)
  · exact Prod.Lex.right _ lower

/-- **What an actual run can enable, the reduced search stores a state that enables.** If `move` can run
after an actual run from `state`, it can run in a state the reduced search reaches from `state`, in at most
`run.length * (maxRank + 1)` moves. Only the swaps and the limit on deferring are used, so this holds
whatever the rule is. -/
theorem one_order_keeps_what_can_run {rank : State → Nat} {maxRank : Nat}
    (safe : SafeToDefer sys bad tried rank maxRank) {state last after : State} {run : List Move}
    {move : Move} (replayed : replay sys state run = some last) (step : Step sys last move after) :
    ∃ reduced reached next, replay (sys.tryingOnly tried) state reduced = some reached ∧
      Step sys reached move next ∧ reduced.length ≤ run.length * (maxRank + 1) := by
  obtain ⟨reduced, reached, next, reducedRun, enabled, length⟩ :=
    one_order_keeps_what_can_run_counting safe replayed step
  refine ⟨reduced, reached, next, reducedRun, enabled, ?_⟩
  rcases length with empty | length
  · simp [empty]
  · omega

/-- **Under one order the line says only true things about the actual system.** An action on the list has
no move that runs in any actual state within `count` moves, once `count * (maxRank + 1)` is within the
depth reached. An action off the list has a move that runs after an actual run within that depth. The line
reads every move at each stored state, not only those tried.

This is one-sided at a depth bound: an action off the list may be enabled only further than `count`
actual moves. `one_order_never_enabled_is_exact_when_exhausted` is the exact case. -/
theorem one_order_never_enabled_is_true {store : Store State Seen} (lawful : store.Lawful)
    {rank : State → Nat} {maxRank : Nat} (safe : SafeToDefer sys bad tried rank maxRank)
    (bounds : Bounds) (actionOf : Move → Action) (actions : List Action) (action : Action) :
    (action ∈ (search (sys.tryingOnly tried) store bad bounds).neverEnabled sys actionOf actions →
      ∀ count, count * (maxRank + 1) ≤ (search (sys.tryingOnly tried) store bad bounds).depthReached →
        ∀ state, WithinMoves sys count state → ∀ move after, Step sys state move after →
          actionOf move ≠ action) ∧
    (action ∈ actions →
      action ∉ (search (sys.tryingOnly tried) store bad bounds).neverEnabled sys actionOf actions →
      ∃ state, WithinMoves sys (search (sys.tryingOnly tried) store bad bounds).depthReached state ∧
        ∃ move after, actionOf move = action ∧ Step sys state move after) := by
  obtain ⟨visited, _, _, _, _⟩ := search_report_is_true (sys := sys.tryingOnly tried) lawful bad bounds
  generalize search (sys.tryingOnly tried) store bad bounds = report at visited ⊢
  refine ⟨?_, ?_⟩
  · intro listed count enough state ⟨moves, atMost, start, initial, run, length, replayed⟩ move after step
    obtain ⟨reduced, reached, next, reducedRun, enabled, reducedLength⟩ :=
      one_order_keeps_what_can_run safe replayed step
    have short : reduced.length ≤ report.depthReached := by
      have grow : run.length * (maxRank + 1) ≤ count * (maxRank + 1) := by
        rw [length]
        exact Nat.mul_le_mul_right _ atMost
      omega
    have stored : reached ∈ report.visitedStates :=
      (visited reached).mpr ⟨reduced.length, short, start, initial, reduced, rfl, reducedRun⟩
    exact (mem_neverEnabled.mp listed).2 _ stored _ _ enabled
  · intro onList notListed
    rw [mem_neverEnabled] at notListed
    refine Classical.byContradiction fun none => notListed ⟨onList, ?_⟩
    intro state stored move after step same
    obtain ⟨count, le, reached⟩ := (visited state).mp stored
    exact none ⟨state, ⟨count, le, reaches_of_tryingOnly reached⟩, move, after, same, step⟩

/-- **A reduced search that ends exhausted prints an exact line.** An action on it has no move that
runs in any state an actual run reaches, at any depth, and every action off it has one that does. -/
theorem one_order_never_enabled_is_exact_when_exhausted {store : Store State Seen}
    (lawful : store.Lawful) {rank : State → Nat} {maxRank : Nat}
    (safe : SafeToDefer sys bad tried rank maxRank) {bounds : Bounds}
    (exhausted : (search (sys.tryingOnly tried) store bad bounds).ending = .exhausted)
    (actionOf : Move → Action) (actions : List Action) (action : Action) :
    action ∈ (search (sys.tryingOnly tried) store bad bounds).neverEnabled sys actionOf actions ↔
      action ∈ actions ∧ ∀ state, Reachable sys state → ∀ move after, Step sys state move after →
        actionOf move ≠ action := by
  obtain ⟨visited, _, _, _, ending⟩ := search_report_is_true (sys := sys.tryingOnly tried) lawful bad bounds
  rw [exhausted] at ending
  obtain ⟨_, closed⟩ := ending
  generalize search (sys.tryingOnly tried) store bad bounds = report at visited closed ⊢
  rw [mem_neverEnabled]
  refine and_congr_right fun _ => ⟨?_, ?_⟩
  · rintro never state ⟨count, start, initial, run, _, replayed⟩ move after step
    obtain ⟨reduced, reached, next, reducedRun, enabled, _⟩ :=
      one_order_keeps_what_can_run safe replayed step
    have stored : reached ∈ report.visitedStates :=
      (visited reached).mpr (closed reached ⟨reduced.length, start, initial, reduced, rfl, reducedRun⟩)
    exact never _ stored _ _ enabled
  · intro never state stored move after step
    obtain ⟨count, _, reached⟩ := (visited state).mp stored
    exact never state ⟨count, reaches_of_tryingOnly reached⟩ move after step

end Explorer
