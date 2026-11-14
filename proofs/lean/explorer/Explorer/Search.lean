import Explorer.System

/-!
# The search

A breadth-first search, one level at a time. It is written to be read and proved, not to be fast. It
is a model: no Lean code runs at install, and SPEC C-12 has Verus prove that the Rust explorer does this
search. That proof isn't here.

This file is the levels. What admission runs with renaming on, and the actual run it prints, is
`explore` in `Explorer/RealRun.lean`.
-/

namespace Explorer

variable {State Move Seen Action : Type}

/-- Where the search remembers what it has seen. `Seen` is whatever the store keeps. Search never
looks inside: `empty`, `insert`, `contains` and `bytes` are all it uses.

`bytes` is what the budget counts as stored. B-04 budgets bytes per explored state, and what an actual
store counts depends on how it lays states out, so here it can be any function and no proof looks
inside it. -/
structure Store (State Seen : Type) where
  empty : Seen
  insert : State → Seen → Seen
  contains : Seen → State → Bool
  bytes : Seen → Nat

/-- What a store must do: it holds exactly what was put in it. `Explorer/Hashing.lean` shows that a
hash table comparing full states does, for any hash function, and that fingerprints alone don't. -/
structure Store.Lawful (store : Store State Seen) : Prop where
  contains_empty : ∀ state, store.contains store.empty state = false
  contains_insert : ∀ seen added state,
    store.contains (store.insert added seen) state = true ↔
      state = added ∨ store.contains seen state = true

/-- The store after these states are put in, first to last. -/
def Store.holding (store : Store State Seen) (states : List State) : Seen :=
  states.foldl (fun seen state => store.insert state seen) store.empty

/-- A state and the run that got there, newest move first. -/
structure Trail (State Move : Type) where
  start : State
  newestFirst : List Move
  last : State

/-- The trail's moves in the order they ran. -/
def Trail.run (trail : Trail State Move) : List Move := trail.newestFirst.reverse

def Trail.atStart (state : State) : Trail State Move := ⟨state, [], state⟩

def Trail.extend (trail : Trail State Move) (move : Move) (after : State) : Trail State Move :=
  ⟨trail.start, move :: trail.newestFirst, after⟩

/-- Everything one more move can do from the end of `trail`. -/
def successors (sys : System State Move) (trail : Trail State Move) : List (Trail State Move) :=
  (sys.moves trail.last).filterMap fun move => (sys.step trail.last move).map (trail.extend move)

/-- Keeps, in order, each trail whose state the store hasn't seen, and remembers those states. -/
def keepNew (store : Store State Seen) :
    Seen → List (Trail State Move) → Seen × List (Trail State Move)
  | seen, [] => (seen, [])
  | seen, trail :: rest =>
    if store.contains seen trail.last then
      keepNew store seen rest
    else
      let kept := keepNew store (store.insert trail.last seen) rest
      (kept.1, trail :: kept.2)

/-- Which of a rule's and an app's state budgets `Bounds.maxStates` stands for. -/
inductive StatesBudget
  | perRule
  | perApp
  deriving DecidableEq

/-- Which budget ran out. B-04: a refusal names it. -/
inductive BudgetKind
  | states (which : StatesBudget)
  | bytesPerState
  deriving DecidableEq

/-- Why a reported run can't stand, which S-VERIFY-04 says refuses the bundle as a checker defect. -/
inductive Defect
  /-- No start state gives the state the run starts from. -/
  | stateNotStored
  /-- No renaming gives the state stored for one the run reaches. -/
  | noRenamingFits
  /-- A move of the run isn't tried at that point, or the step refuses it. -/
  | doesNotReplay
  /-- The run replays and ends in a state where the rule holds. -/
  | ruleNotBroken
  deriving DecidableEq

/-- Why the search stopped. -/
inductive Ending (State Move : Type)
  /-- This trail's last state breaks the rule. -/
  | foundViolation (trail : Trail State Move)
  /-- Nothing new was left. -/
  | exhausted
  /-- It stopped at `Bounds.maxDepth`. -/
  | hitDepthBound
  /-- The next level would have gone over this budget. -/
  | ranOutOfBudget (kind : BudgetKind)
  /-- What it found can't stand. Only `explore` ends this way, since only it replays a run. -/
  | checkerDefect (defect : Defect)

/-- What the search prints. S-VERIFY-04: "admission reports ... the depth a search reached". -/
structure Report (State Move : Type) where
  ending : Ending State Move
  /-- The deepest level the search finished. -/
  depthReached : Nat
  /-- Every state in the levels it finished, once each, with the trail stored for it. That trail is an
  actual run of the system searched. For `explore` that is the canonical system, so it may not replay through
  the actual one: `Examples.stored_trail_does_not_replay`. -/
  visited : List (Trail State Move)

/-- How far a search may go. Work counts in B-04's units, explored states and bytes per explored
state, never in wall-clock time. -/
structure Bounds where
  maxDepth : Nat
  maxStates : Nat
  /-- Which budget `maxStates` stands for, to name when it runs out. -/
  statesBudget : StatesBudget
  /-- A search that reaches this per stored state has run out. -/
  bytesPerState : Nat

/-- Level 0: the initial states, once each. -/
def firstLevel (sys : System State Move) (store : Store State Seen) :
    Seen × List (Trail State Move) :=
  keepNew store store.empty (sys.initial.map Trail.atStart)

/-- The new states one move past this level, and the store with them added. -/
def nextLevel (sys : System State Move) (store : Store State Seen) (seen : Seen)
    (frontier : List (Trail State Move)) : Seen × List (Trail State Move) :=
  keepNew store seen (frontier.flatMap (successors sys))

/-- Which budget the next level goes over, if any, with `storedSoFar` states stored before it.

States count only when new, so a level with nothing new can't go over `maxStates`, even if the
initial states alone already have. Over states alone, the Rust stops at the first new state over the
budget and this counts the whole level, which gives the same answer. The Rust also counts each move tried
against `maxStates`, and this doesn't, so the Rust can stop sooner: see the README. Bytes are read once the
level is complete. -/
def budgetRunOut (store : Store State Seen) (bounds : Bounds) (storedSoFar : Nat)
    (next : Seen × List (Trail State Move)) : Option BudgetKind :=
  if !next.2.isEmpty && decide (bounds.maxStates < storedSoFar + next.2.length) then
    some (.states bounds.statesBudget)
  else if (storedSoFar + next.2.length) * bounds.bytesPerState ≤ store.bytes next.1 then
    some .bytesPerState
  else
    none

/-- Checks one level, then builds the next one from it. -/
def searchLevels (sys : System State Move) (store : Store State Seen) (bad : State → Bool)
    (bounds : Bounds) (levelsLeft depth : Nat) (seen : Seen)
    (visited frontier : List (Trail State Move)) : Report State Move :=
  match frontier.find? (fun trail => bad trail.last) with
  | some trail => ⟨.foundViolation trail, depth, visited⟩
  | none =>
    if frontier.isEmpty then
      ⟨.exhausted, depth, visited⟩
    else
      match levelsLeft with
      | 0 => ⟨.hitDepthBound, depth, visited⟩
      | levelsLeft + 1 =>
        match budgetRunOut store bounds visited.length (nextLevel sys store seen frontier) with
        | some kind => ⟨.ranOutOfBudget kind, depth, visited⟩
        | none =>
          searchLevels sys store bad bounds levelsLeft (depth + 1)
            (nextLevel sys store seen frontier).1
            (visited ++ (nextLevel sys store seen frontier).2)
            (nextLevel sys store seen frontier).2

/-- The search. Level 0 is always stored and checked: the bounds limit the levels after it. -/
def search (sys : System State Move) (store : Store State Seen) (bad : State → Bool)
    (bounds : Bounds) : Report State Move :=
  searchLevels sys store bad bounds bounds.maxDepth 0
    (firstLevel sys store).1 (firstLevel sys store).2 (firstLevel sys store).2

/-- The report's list of stored states. -/
def Report.visitedStates (report : Report State Move) : List State :=
  report.visited.map Trail.last

/-- Whether a state enables an action: some move of that action, of those tried here, runs. -/
def enables [DecidableEq Action] (sys : System State Move) (actionOf : Move → Action) (state : State)
    (action : Action) : Bool :=
  (sys.moves state).any fun move => decide (actionOf move = action) && (sys.step state move).isSome

/-- The actions on `actions` that no stored state enables. S-VERIFY-04 prints "the actions never
enabled", and the Rust's `never_enabled` is per action through `action_of`.

`sys` is what the moves are read from, which for a search with shortcuts is the actual system: the line
reads every move at each stored state, including any the search defers. -/
def Report.neverEnabled [DecidableEq Action] (report : Report State Move) (sys : System State Move)
    (actionOf : Move → Action) (actions : List Action) : List Action :=
  actions.filter fun action => report.visitedStates.all fun state => !enables sys actionOf state action

end Explorer
