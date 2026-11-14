/-!
# What the explorer runs on: any step function

The explorer knows an app only through a `System`. Nothing here says what a state or a move is, and
`step` can be any function at all. So the search's theorems hold for every app, and each shortcut's holds
for every app that meets what that shortcut assumes, which nothing yet shows of an app in use.
-/

namespace Explorer

/-- What the explorer is given.

* `initial`: the states a run may start from.
* `moves`: the moves the explorer tries in a state. Inputs and record slots are bounds on this list:
  a theorem about the search says nothing about a move this list leaves out.
* `step`: what a move does. `none` means the move is refused in that state. -/
structure System (State Move : Type) where
  initial : List State
  moves : State → List Move
  step : State → Move → Option State

variable {State Move : Type}

/-- One actual step: the explorer tries `move` in `before`, and the step takes it to `after`. -/
def Step (sys : System State Move) (before : State) (move : Move) (after : State) : Prop :=
  move ∈ sys.moves before ∧ sys.step before move = some after

/-- The step is a function, so a move in a state has one outcome. -/
theorem Step.same_outcome {sys : System State Move} {before : State} {move : Move} {one other : State}
    (h₁ : Step sys before move one) (h₂ : Step sys before move other) : one = other := by
  have := h₁.2.symm.trans h₂.2
  exact Option.some.inj this

variable [DecidableEq Move]

/-- Runs moves in order through the step, as S-VERIFY-04's replay does. `none` if any is refused. -/
def replay (sys : System State Move) : State → List Move → Option State
  | state, [] => some state
  | state, move :: rest =>
    if move ∈ sys.moves state then
      match sys.step state move with
      | some next => replay sys next rest
      | none => none
    else none

/-- `Reaches sys count state`: an actual run of exactly `count` moves, from an initial state, ends in
`state`. This is what "reachable" means everywhere below. -/
def Reaches (sys : System State Move) (count : Nat) (state : State) : Prop :=
  ∃ start ∈ sys.initial, ∃ run : List Move, run.length = count ∧ replay sys start run = some state

/-- An actual run of at most `depth` moves ends in `state`. -/
def WithinMoves (sys : System State Move) (depth : Nat) (state : State) : Prop :=
  ∃ count ≤ depth, Reaches sys count state

/-- An actual run of any length ends in `state`. -/
def Reachable (sys : System State Move) (state : State) : Prop :=
  ∃ count, Reaches sys count state

/-! ## Facts about runs -/

variable {sys : System State Move}

@[simp] theorem replay_nil (state : State) : replay sys state [] = some state := rfl

theorem replay_cons {state last : State} {move : Move} {rest : List Move} :
    replay sys state (move :: rest) = some last ↔
      ∃ next, Step sys state move next ∧ replay sys next rest = some last := by
  simp only [replay, Step]
  split
  · split
    · rename_i next h
      constructor
      · intro run; exact ⟨next, ⟨‹_›, h⟩, run⟩
      · rintro ⟨other, ⟨_, same⟩, run⟩
        rw [h] at same
        cases same
        exact run
    · rename_i h
      simp [h]
  · rename_i h
    simp [h]

theorem replay_append {start middle last : State} {first second : List Move}
    (h₁ : replay sys start first = some middle) (h₂ : replay sys middle second = some last) :
    replay sys start (first ++ second) = some last := by
  induction first generalizing start with
  | nil => cases h₁; exact h₂
  | cons move rest ih =>
    obtain ⟨next, step, run⟩ := replay_cons.mp h₁
    exact replay_cons.mpr ⟨next, step, ih run⟩

theorem replay_of_append {start last : State} {first second : List Move}
    (h : replay sys start (first ++ second) = some last) :
    ∃ middle, replay sys start first = some middle ∧ replay sys middle second = some last := by
  induction first generalizing start with
  | nil => exact ⟨start, rfl, h⟩
  | cons move rest ih =>
    obtain ⟨next, step, run⟩ := replay_cons.mp h
    obtain ⟨middle, run₁, run₂⟩ := ih run
    exact ⟨middle, replay_cons.mpr ⟨next, step, run₁⟩, run₂⟩

/-- One step on the end of a run. -/
theorem replay_snoc {start before after : State} {run : List Move} {move : Move}
    (h₁ : replay sys start run = some before) (h₂ : Step sys before move after) :
    replay sys start (run ++ [move]) = some after :=
  replay_append h₁ (replay_cons.mpr ⟨after, h₂, rfl⟩)

theorem reaches_zero {state : State} : Reaches sys 0 state ↔ state ∈ sys.initial := by
  constructor
  · rintro ⟨start, initial, run, length, replayed⟩
    cases List.length_eq_zero_iff.mp length
    cases replayed
    exact initial
  · intro initial
    exact ⟨state, initial, [], rfl, rfl⟩

/-- A run of `count + 1` moves is a run of `count` moves and one more step. -/
theorem reaches_succ {count : Nat} {state : State} :
    Reaches sys (count + 1) state ↔
      ∃ before move, Reaches sys count before ∧ Step sys before move state := by
  constructor
  · rintro ⟨start, initial, run, length, replayed⟩
    obtain ⟨front, move, rfl⟩ : ∃ front move, run = front ++ [move] := by
      rcases List.eq_nil_or_concat run with empty | split
      · simp [empty] at length
      · simpa using split
    obtain ⟨before, run₁, run₂⟩ := replay_of_append replayed
    obtain ⟨next, step, rest⟩ := replay_cons.mp run₂
    cases rest
    exact ⟨before, move, ⟨start, initial, front, by simpa using length, run₁⟩, step⟩
  · rintro ⟨before, move, ⟨start, initial, run, length, replayed⟩, step⟩
    exact ⟨start, initial, run ++ [move], by simp [length], replay_snoc replayed step⟩

theorem Reaches.step {count : Nat} {before after : State} {move : Move}
    (reached : Reaches sys count before) (step : Step sys before move after) :
    Reaches sys (count + 1) after :=
  reaches_succ.mpr ⟨before, move, reached, step⟩

theorem Reachable.step {before after : State} {move : Move}
    (reached : Reachable sys before) (step : Step sys before move after) : Reachable sys after :=
  let ⟨count, h⟩ := reached
  ⟨count + 1, h.step step⟩

/-- A run from a reachable state ends in a reachable state. -/
theorem Reachable.run {start last : State} {run : List Move}
    (reached : Reachable sys start) (replayed : replay sys start run = some last) :
    Reachable sys last := by
  induction run generalizing start with
  | nil => cases replayed; exact reached
  | cons move rest ih =>
    obtain ⟨next, step, tail⟩ := replay_cons.mp replayed
    exact ih (reached.step step) tail

theorem Reaches.within {count : Nat} {state : State} (reached : Reaches sys count state) :
    WithinMoves sys count state :=
  ⟨count, Nat.le_refl _, reached⟩

theorem WithinMoves.mono {smaller larger : Nat} {state : State} (grow : smaller ≤ larger)
    (within : WithinMoves sys smaller state) : WithinMoves sys larger state :=
  let ⟨count, le, reached⟩ := within
  ⟨count, Nat.le_trans le grow, reached⟩

end Explorer
