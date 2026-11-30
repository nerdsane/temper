import Explorer.Symmetry

/-!
# The actual run, and what admission runs

S-VERIFY-04: "every path it reports is replayed through the step over values before it counts, so every
bug it reports is a real run and a path that does not replay refuses the bundle as a checker defect".

With renaming on, the trail the search stores replays only through `sys.canonically canon`: each of its
steps may have renamed the records. `undoRenamings` works back to the moves that run with no renaming,
as the Rust's `real_run` does, and `explore` is what admission runs: the search over canonical states,
then for a violation that actual run, replayed.

Two theorems say what this gives, and they rest on different things:

* `every_violation_explore_reports_is_a_real_run` assumes **nothing**. The replay is inside `explore`,
  so what it reports is an actual run whatever `canon` and the renamings do. If they are wrong, what
  suffers is the next theorem, never this one.
* `explore_report_is_true` assumes the renamings are right. Then the replay never fails: an actual
  violation comes out as a violation and never as a defect.
-/

namespace Explorer

set_option linter.unusedSectionVars false

variable {State Move Seen Renaming Action : Type} [DecidableEq Move] [DecidableEq State]
  [DecidableEq Action]

/-- What the search knows about renamings. `Renaming` itself stays abstract. -/
structure RenamingKit (State Move Renaming : Type) where
  /-- The renamings it tries on each state. -/
  all : List Renaming
  rename : Renaming → State → State
  /-- The same move on the renamed records. -/
  renameMove : Renaming → Move → Move
  /-- The renaming that undoes this one: the Rust's `inverse`. -/
  undo : Renaming → Renaming
  /-- This renaming, and that one after it: the Rust's `then`. -/
  andThen : Renaming → Renaming → Renaming

variable {sys : System State Move} {store : Store State Seen} {bad : State → Bool}
variable {canon : State → State} {kit : RenamingKit State Move Renaming} {bounds : Bounds}

/-- The first renaming on the list that takes `state` to `target`: the Rust's `renaming_to`. -/
def RenamingKit.renamingTo (kit : RenamingKit State Move Renaming) (state target : State) :
    Option Renaming :=
  kit.all.find? fun names => decide (kit.rename names state = target)

/-- The moves that run with no renaming, from a run through canonical states: the walk in the Rust's
`real_run`. `toCanonical` takes the actual state this far to `state`, the canonical one. Each move goes
through its inverse, and `toCanonical` picks up the renaming the step's result was stored under. -/
def undoRenamings (sys : System State Move) (canon : State → State)
    (kit : RenamingKit State Move Renaming) :
    Renaming → State → List Move → Except Defect (List Move)
  | _, _, [] => .ok []
  | toCanonical, state, move :: rest =>
    match sys.step state move with
    | none => .error .doesNotReplay
    | some after =>
      match kit.renamingTo after (canon after) with
      | none => .error .noRenamingFits
      | some next =>
        match undoRenamings sys canon kit (kit.andThen toCanonical next) (canon after) rest with
        | .error defect => .error defect
        | .ok moves => .ok (kit.renameMove (kit.undo toCanonical) move :: moves)

/-- The actual run to the end of a stored trail, once it has replayed and shown that it breaks the
rule: the Rust's `broken_run`. Its start is the first initial state stored as the trail's start. -/
def brokenRun (sys : System State Move) (canon : State → State)
    (kit : RenamingKit State Move Renaming) (bad : State → Bool) (stored : Trail State Move) :
    Except Defect (Trail State Move) :=
  match sys.initial.find? (fun start => decide (canon start = stored.start)) with
  | none => .error .stateNotStored
  | some start =>
    match kit.renamingTo start stored.start with
    | none => .error .noRenamingFits
    | some toCanonical =>
      match undoRenamings sys canon kit toCanonical stored.start stored.run with
      | .error defect => .error defect
      | .ok moves =>
        match replay sys start moves with
        | none => .error .doesNotReplay
        | some last =>
          if bad last then .ok ⟨start, moves.reverse, last⟩ else .error .ruleNotBroken

/-- **What admission runs for a safety rule**: the search over canonical states, and for a violation,
the actual run, replayed. The Rust's `search` with `Shortcut::Renaming`. Anything the replay refuses
ends in a checker defect. -/
def explore (sys : System State Move) (store : Store State Seen) (bad : State → Bool)
    (bounds : Bounds) (canon : State → State) (kit : RenamingKit State Move Renaming) :
    Report State Move :=
  let report := search (sys.canonically canon) store bad bounds
  match report.ending with
  | .foundViolation stored =>
    match brokenRun sys canon kit bad stored with
    | .ok real => { report with ending := .foundViolation real }
    | .error defect => { report with ending := .checkerDefect defect }
  | _ => report

/-! ## What holds with no assumption at all -/

/-- A run `brokenRun` hands back has been replayed through the actual step. -/
theorem brokenRun_is_real {stored trail : Trail State Move}
    (done : brokenRun sys canon kit bad stored = .ok trail) :
    trail.start ∈ sys.initial ∧ replay sys trail.start trail.run = some trail.last ∧
      bad trail.last = true := by
  unfold brokenRun at done
  split at done
  · cases done
  · rename_i start found
    split at done
    · cases done
    · split at done
      · cases done
      · rename_i moves _
        split at done
        · cases done
        · rename_i last replayed
          split at done
          · rename_i breaks
            cases done
            exact ⟨List.mem_of_find?_eq_some found, by simpa [Trail.run] using replayed, breaks⟩
          · cases done

/-- **Every violation `explore` reports is an actual run.** It starts at an initial state of the actual
system, replays through the actual step, and ends in a state that breaks the rule. This assumes nothing
about the app, `canon` or the renamings: a wrong one can only turn a violation into a defect. -/
theorem every_violation_explore_reports_is_a_real_run {trail : Trail State Move}
    (found : (explore sys store bad bounds canon kit).ending = .foundViolation trail) :
    trail.start ∈ sys.initial ∧ replay sys trail.start trail.run = some trail.last ∧
      bad trail.last = true := by
  unfold explore at found
  dsimp only at found
  split at found
  · split at found
    · rename_i done
      cases found
      exact brokenRun_is_real done
    · cases found
  · rename_i ending notFound
    exact absurd found (notFound trail)

/-- **A run that doesn't stand refuses the bundle as a checker defect**, as S-VERIFY-04 says, whatever the
reason and with no assumption. It is never printed, and it never ends any other way. -/
theorem a_run_that_does_not_stand_is_a_defect {stored : Trail State Move} {defect : Defect}
    (found : (search (sys.canonically canon) store bad bounds).ending = .foundViolation stored)
    (refused : brokenRun sys canon kit bad stored = .error defect) :
    (explore sys store bad bounds canon kit).ending = .checkerDefect defect := by
  simp [explore, found, refused]

/-- `explore` changes only how a violation ends. What it stored and how deep it got are the search's. -/
theorem explore_keeps_what_the_search_stored :
    (explore sys store bad bounds canon kit).visited = (search (sys.canonically canon) store bad bounds).visited ∧
      (explore sys store bad bounds canon kit).depthReached =
        (search (sys.canonically canon) store bad bounds).depthReached := by
  unfold explore
  dsimp only
  split
  · split <;> exact ⟨rfl, rfl⟩
  · exact ⟨rfl, rfl⟩

/-! ## What the renamings must do for an actual violation to come out as one -/

/-- What undoing a run needs, beyond `RenamingsAreHarmless`. The first three are what a permutation of
record slots does, and the Rust's `inverse` and `then` must be that. The last is true of the Rust by
construction: `canonicalize` keeps the smallest result of the renamings on its list. -/
structure RenamingsUndo (kit : RenamingKit State Move Renaming) (canon : State → State) : Prop where
  undo_after : ∀ names state, kit.rename (kit.undo names) (kit.rename names state) = state
  undo_before : ∀ names state, kit.rename names (kit.rename (kit.undo names) state) = state
  andThen_renames : ∀ first next state,
    kit.rename (kit.andThen first next) state = kit.rename next (kit.rename first state)
  canon_is_listed : ∀ state, ∃ names ∈ kit.all, canon state = kit.rename names state

/-- A state's canonical form always has a renaming on the list. -/
theorem RenamingsUndo.renaming_fits (undoes : RenamingsUndo kit canon) (state : State) :
    ∃ names, kit.renamingTo state (canon state) = some names ∧ kit.rename names state = canon state := by
  obtain ⟨listed, onList, isRenaming⟩ := undoes.canon_is_listed state
  cases found : kit.renamingTo state (canon state) with
  | none =>
    have := List.find?_eq_none.mp found listed onList
    simp [isRenaming] at this
  | some names => exact ⟨names, rfl, by simpa using List.find?_some found⟩

/-- **Undoing the renamings gives an actual run.** A run through canonical states, from the canonical form
of `real`, comes back as moves that run from `real` through the actual step, one for one, to a state
that renames to where the canonical run ended. -/
theorem undoRenamings_replays
    (harmless : RenamingsAreHarmless sys bad canon kit.rename kit.renameMove)
    (undoes : RenamingsUndo kit canon) {run : List Move} {toCanonical : Renaming}
    {real state last : State} (canonical : kit.rename toCanonical real = state)
    (replayed : replay (sys.canonically canon) state run = some last) :
    ∃ moves realLast, undoRenamings sys canon kit toCanonical state run = .ok moves ∧
      moves.length = run.length ∧ replay sys real moves = some realLast ∧
      ∃ names, kit.rename names realLast = last := by
  induction run generalizing toCanonical real state with
  | nil =>
    cases replayed
    exact ⟨[], real, rfl, rfl, rfl, toCanonical, canonical⟩
  | cons move rest ih =>
    subst canonical
    obtain ⟨next, step, tail⟩ := replay_cons.mp replayed
    obtain ⟨after, realStep, rfl⟩ := step_canonically.mp step
    obtain ⟨stored, fits, renamesTo⟩ := undoes.renaming_fits after
    have renamed := harmless.renamed_step (kit.undo toCanonical) _ _ _ realStep
    rw [undoes.undo_after] at renamed
    have canonicalAfter :
        kit.rename (kit.andThen toCanonical stored) (kit.rename (kit.undo toCanonical) after) =
          canon after := by
      rw [undoes.andThen_renames, undoes.undo_before, renamesTo]
    obtain ⟨moves, realLast, undone, length, realRun, lastRenamed⟩ := ih canonicalAfter tail
    refine ⟨kit.renameMove (kit.undo toCanonical) move :: moves, realLast, ?_, by simp [length],
      replay_cons.mpr ⟨_, renamed, realRun⟩, lastRenamed⟩
    simp [undoRenamings, realStep.2, fits, undone]

/-- **An actual violation stands.** A trail the canonical search stores, ending in a violation, gives an actual
run of the same length that replays and breaks the rule, with no defect on the way. -/
theorem brokenRun_stands (harmless : RenamingsAreHarmless sys bad canon kit.rename kit.renameMove)
    (undoes : RenamingsUndo kit canon) {stored : Trail State Move} {count : Nat}
    (real : stored.IsReal (sys.canonically canon) count) (breaks : bad stored.last = true) :
    ∃ trail, brokenRun sys canon kit bad stored = .ok trail ∧ trail.IsReal sys count ∧
      bad trail.last = true := by
  obtain ⟨initial, length, replayed⟩ := real
  obtain ⟨firstStart, isInitial, isStart⟩ := List.mem_map.mp initial
  cases found : sys.initial.find? (fun start => decide (canon start = stored.start)) with
  | none =>
    have := List.find?_eq_none.mp found firstStart isInitial
    simp [isStart] at this
  | some start =>
    have startInitial := List.mem_of_find?_eq_some found
    have startCanonical : canon start = stored.start := by simpa using List.find?_some found
    obtain ⟨toCanonical, fits, renamesTo⟩ := undoes.renaming_fits start
    rw [startCanonical] at fits renamesTo
    obtain ⟨moves, realLast, undone, sameLength, realRun, names, lastRenamed⟩ :=
      undoRenamings_replays harmless undoes renamesTo replayed
    have lastBreaks : bad realLast = true := by
      rw [← harmless.rule_ignores_renaming names, lastRenamed]
      exact breaks
    refine ⟨⟨start, moves.reverse, realLast⟩, ?_, ?_, lastBreaks⟩
    · simp [brokenRun, found, fits, undone, realRun, lastBreaks]
    · exact ⟨startInitial, by simpa [Trail.run] using sameLength.trans length,
        by simpa [Trail.run] using realRun⟩

/-! ## What `explore` reports, about the actual system -/

/-- What a report of `explore` means **about the actual system**. Unlike `Report.IsTrueUpToRenaming`, a
reported violation is a run through the actual step, and there is a defect case, which never happens
when the renamings are right. -/
def Report.IsTrueOfTheRealSystem (report : Report State Move) (sys : System State Move)
    (store : Store State Seen) (bad : State → Bool) (canon : State → State) (bounds : Bounds) : Prop :=
  (∀ state, state ∈ report.visitedStates ↔
    ∃ real, WithinMoves sys report.depthReached real ∧ canon real = state) ∧
  match report.ending with
  | .foundViolation trail =>
    trail.IsReal sys report.depthReached ∧ bad trail.last = true ∧
      ∀ count state, count < report.depthReached → Reaches sys count state → bad state = false
  | .exhausted => ∀ state, Reachable sys state → bad state = false
  | .hitDepthBound => CleanWithin sys bad report.depthReached ∧ report.depthReached = bounds.maxDepth
  | .ranOutOfBudget kind =>
    CleanWithin sys bad report.depthReached ∧ report.depthReached < bounds.maxDepth ∧
      kind.IsOver (sys.canonically canon) store bounds report.depthReached
  | .checkerDefect _ => False

/-- **The report of what admission runs is true of the actual system.** Depth is exact, what it stored is
exactly the canonical forms of the actual states within that depth, a violation is an actual run through
the actual step, a clean ending means clean in the actual system, and a budget ending is right about the
budget it names. There is no checker defect when the renamings are right. -/
theorem explore_report_is_true (lawful : store.Lawful)
    (harmless : RenamingsAreHarmless sys bad canon kit.rename kit.renameMove)
    (undoes : RenamingsUndo kit canon) (bounds : Bounds) :
    (explore sys store bad bounds canon kit).IsTrueOfTheRealSystem sys store bad canon bounds := by
  obtain ⟨visited, ending⟩ := search_up_to_renaming_is_true (bad := bad) lawful harmless bounds
  obtain ⟨_, _, _, _, plainEnding⟩ :=
    search_report_is_true (sys := sys.canonically canon) lawful bad bounds
  unfold explore
  dsimp only
  generalize search (sys.canonically canon) store bad bounds = report at visited ending plainEnding ⊢
  cases shape : report.ending with
  | foundViolation stored =>
    simp only [shape] at ending plainEnding
    obtain ⟨real, breaks, _⟩ := plainEnding
    obtain ⟨trail, done, isReal, trailBreaks⟩ := brokenRun_stands harmless undoes real breaks
    simp only [done]
    exact ⟨visited, isReal, trailBreaks, ending.2.2⟩
  | exhausted =>
    simp only [shape] at ending ⊢
    exact ⟨visited, by simpa [shape] using ending⟩
  | hitDepthBound =>
    simp only [shape] at ending ⊢
    exact ⟨visited, by simpa [shape] using ending⟩
  | ranOutOfBudget kind =>
    simp only [shape] at ending plainEnding ⊢
    exact ⟨visited, by simpa [shape] using ⟨ending.1, ending.2, plainEnding.2.2⟩⟩
  | checkerDefect _ =>
    simp only [shape] at ending

/-- **When the renamings are right, `explore` never ends in a defect.** So a bug in undoing them is the
only way an actual violation could be refused as one, and C-12's Verus half has to rule that out. -/
theorem explore_has_no_defect (lawful : store.Lawful)
    (harmless : RenamingsAreHarmless sys bad canon kit.rename kit.renameMove)
    (undoes : RenamingsUndo kit canon) (bounds : Bounds) (defect : Defect) :
    (explore sys store bad bounds canon kit).ending ≠ .checkerDefect defect := by
  intro isDefect
  have := (explore_report_is_true lawful harmless undoes bounds).2
  simp [isDefect] at this

/-- **What admission runs finds a violation if one exists within its bounds**, and prints an actual run.
The depth bound must reach it, and both budgets must have room for the canonical states within it. -/
theorem explore_finds_a_violation_within_its_bounds (lawful : store.Lawful)
    (harmless : RenamingsAreHarmless sys bad canon kit.rename kit.renameMove)
    (undoes : RenamingsUndo kit canon) {depth : Nat} {state : State}
    (within : WithinMoves sys depth state) (breaks : bad state = true)
    (deepEnough : depth ≤ bounds.maxDepth) {statesWithin : List State}
    (listed : ∀ other, WithinMoves (sys.canonically canon) depth other → other ∈ statesWithin)
    (roomForStates : statesWithin.length ≤ bounds.maxStates)
    (roomForBytes : store.RoomForBytes bounds.bytesPerState statesWithin) :
    ∃ trail, (explore sys store bad bounds canon kit).ending = .foundViolation trail := by
  obtain ⟨stored, found⟩ := search_up_to_renaming_finds_a_violation lawful harmless within breaks
    deepEnough listed roomForStates roomForBytes
  obtain ⟨_, _, _, _, ending⟩ :=
    search_report_is_true (sys := sys.canonically canon) lawful bad bounds
  rw [found] at ending
  obtain ⟨trail, done, _⟩ := brokenRun_stands harmless undoes ending.1 ending.2.1
  exact ⟨trail, by simp [explore, found, done]⟩

/-- **The "never enabled" line of what admission runs is exactly true of the actual system**, per action,
through `action_of`. See `never_enabled_is_exact_up_to_renaming`. -/
theorem explore_never_enabled_is_exact (lawful : store.Lawful)
    (harmless : RenamingsAreHarmless sys bad canon kit.rename kit.renameMove) (bounds : Bounds)
    {actionOf : Move → Action}
    (sameAction : ∀ names move, actionOf (kit.renameMove names move) = actionOf move)
    (actions : List Action) (action : Action) :
    action ∈ (explore sys store bad bounds canon kit).neverEnabled sys actionOf actions ↔
      action ∈ actions ∧ ∀ state, WithinMoves sys (explore sys store bad bounds canon kit).depthReached state →
        ∀ move after, Step sys state move after → actionOf move ≠ action := by
  obtain ⟨sameVisited, sameDepth⟩ := explore_keeps_what_the_search_stored (sys := sys) (store := store)
    (bad := bad) (bounds := bounds) (canon := canon) (kit := kit)
  rw [sameDepth, ← never_enabled_is_exact_up_to_renaming lawful harmless bounds sameAction]
  simp only [Report.neverEnabled, Report.visitedStates, sameVisited]

/-! ## With renaming off -/

/-- No renaming, which the Rust's `Shortcut::None` is: the checks turn renaming off to cross-check it. -/
def noRenaming : RenamingKit State Move Unit where
  all := [()]
  rename _ state := state
  renameMove _ move := move
  undo _ := ()
  andThen _ _ := ()

theorem noRenaming_is_harmless :
    RenamingsAreHarmless sys bad id (noRenaming (State := State) (Move := Move)).rename
      (noRenaming (State := State) (Move := Move)).renameMove where
  renamed_initial _ _ initial := initial
  renamed_step _ _ _ _ step := step
  rule_ignores_renaming _ _ := rfl
  canon_is_a_renaming _ := ⟨(), rfl⟩
  canon_ignores_renaming _ _ := rfl

theorem noRenaming_undoes : RenamingsUndo (noRenaming (State := State) (Move := Move)) id where
  undo_after _ _ := rfl
  undo_before _ _ := rfl
  andThen_renames _ _ _ := rfl
  canon_is_listed _ := ⟨(), by simp [noRenaming], rfl⟩

end Explorer
