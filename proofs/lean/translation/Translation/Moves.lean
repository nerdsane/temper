import Translation.TermsMatchValues

/-!
# What one step does to the tables

A step writes at most one row, and only an action of the app can write it. Every rule kind's proof
is an induction over runs that leans on these facts.
-/

namespace Translation

theorem writing_a_row_reads_back (records : String → Nat → Option Row) (recordType : String)
    (id : Nat) (row : Row) : putRow records recordType id row recordType id = some row := by
  simp [putRow]

theorem writing_a_row_leaves_the_others (records : String → Nat → Option Row)
    (recordType otherType : String) (id otherId : Nat) (row : Row)
    (different : ¬(otherType = recordType ∧ otherId = id)) :
    putRow records recordType id row otherType otherId = records otherType otherId := by
  simp [putRow, different]

theorem taking_a_follow_on_keeps_the_records (world : World) (next : Step) :
    (takeFollowOn world next).records = world.records := by
  cases next with
  | deliver position answer context =>
    simp only [takeFollowOn]
    split
    · split <;> rfl
    · rfl
  | giveUp position outcome answer context =>
    simp only [takeFollowOn]
    split
    · split <;> rfl
    · rfl
  | idle => rfl
  | call action target input context => rfl

theorem named_action_is_in_the_app {app : App} {name : String} {action : Action}
    (named : app.actionNamed name = some action) : action ∈ app.actions :=
  List.mem_of_find?_eq_some named

theorem attempted_action_is_in_the_app {app : App} {world : World} {next : Step} {move : Attempt}
    (attempted : attemptOf app world next = some move) : move.action ∈ app.actions := by
  cases next with
  | idle => simp [attemptOf] at attempted
  | call name target input context =>
    simp only [attemptOf] at attempted
    split at attempted
    · rename_i action named
      simp only [Option.some.injEq] at attempted
      subst attempted
      exact named_action_is_in_the_app named
    · simp at attempted
  | deliver position answer context =>
    simp only [attemptOf] at attempted
    split at attempted
    · split at attempted
      · split at attempted
        · split at attempted
          · rename_i action named
            simp only [Option.some.injEq] at attempted
            subst attempted
            exact named_action_is_in_the_app named
          · simp at attempted
        · simp at attempted
      · simp at attempted
    · simp at attempted
  | giveUp position outcome answer context =>
    simp only [attemptOf] at attempted
    split at attempted
    · split at attempted
      · split at attempted
        · split at attempted
          · rename_i action named
            simp only [Option.some.injEq] at attempted
            subst attempted
            exact named_action_is_in_the_app named
          · simp at attempted
        · simp at attempted
      · simp at attempted
    · simp at attempted

/-- An action of the app that writes this record type is one the translation asks about. -/
theorem attempted_action_is_asked_about {app : App} {world : World} {next : Step} {move : Attempt}
    {recordType : String} (attempted : attemptOf app world next = some move)
    (onType : recordType = move.action.recordType) : move.action ∈ actionsOn app recordType := by
  simp [actionsOn, List.mem_filter, attempted_action_is_in_the_app attempted, onType]

theorem allowed_view_reads_only_the_records {first second : World} {move : Attempt}
    (sameRecords : first.records = second.records) :
    allowedView first move = allowedView second move := by
  unfold allowedView
  rw [sameRecords]

/-- What an allowed move looks like. -/
theorem allowed_view_is_the_moves_view {world : World} {move : Attempt} {view : MoveSlot → Row}
    (allowed : allowedView world move = some view) :
    ∃ before, startingRow move.action (world.records move.action.recordType move.target) = some before ∧
      view = moveView before move.input move.context ∧
      move.action.guard.eval (moveView before move.input move.context) = true := by
  unfold allowedView at allowed
  split at allowed
  · simp at allowed
  · rename_i before starts
    simp only at allowed
    split at allowed
    · rename_i guardPasses
      simp only [Option.some.injEq] at allowed
      exact ⟨before, starts, allowed.symm, guardPasses⟩
    · simp at allowed

/-- A move that starts on an existing record read the stored row. -/
theorem starting_on_existing_reads_the_stored_row {action : Action} {stored : Option Row}
    {before : Row} {statuses : List String} (startsHere : action.start = .fromStatuses statuses)
    (starts : startingRow action stored = some before) : stored = some before := by
  unfold startingRow at starts
  rw [startsHere] at starts
  cases stored with
  | none => simp at starts
  | some row =>
    simp only at starts
    split at starts
    · simp_all
    · simp at starts

/-- A first move needs the record not to exist. -/
theorem first_move_needs_no_record {action : Action} {stored : Option Row} {before initial : Row}
    (startsHere : action.start = .firstMove initial)
    (starts : startingRow action stored = some before) :
    stored = none ∧ before = initial := by
  unfold startingRow at starts
  rw [startsHere] at starts
  cases stored with
  | none => simp_all
  | some row => simp at starts

/-- A move on an existing record reads the moved record's variables. -/
theorem existing_action_starts_from_moved_record {action : Action} {statuses : List String}
    (startsHere : action.start = .fromStatuses statuses) :
    recordBefore action = movedRecord := by
  unfold recordBefore
  rw [startsHere]

/-- A step leaves the tables alone, or one allowed move writes one row. -/
theorem step_writes_at_most_one_row (app : App) (world : World) (next : Step) :
    (step app world next).records = world.records ∨
    ∃ move view, attemptOf app world next = some move ∧
      allowedView world move = some view ∧
      (step app world next).records =
        putRow world.records move.action.recordType move.target
          (applyEffects move.action.effects view (view .record)) := by
  have sameRecords := taking_a_follow_on_keeps_the_records world next
  unfold step
  simp only
  cases attempted : attemptOf app world next with
  | none =>
    left
    exact sameRecords
  | some move =>
    simp only
    cases allowed : allowedView world move with
    | none =>
      left
      have refused : allowedView (takeFollowOn world next) move = none := by
        rw [allowed_view_reads_only_the_records sameRecords, allowed]
      simp [tryMove, refused, sameRecords]
    | some view =>
      right
      have stillAllowed : allowedView (takeFollowOn world next) move = some view := by
        rw [allowed_view_reads_only_the_records sameRecords, allowed]
      refine ⟨move, view, rfl, allowed, ?_⟩
      simp [tryMove, stillAllowed, sameRecords]

/-- Records are never deleted in this model, so a stored record stays stored. -/
theorem records_stay_stored (app : App) (world : World) (next : Step) (recordType : String)
    (id : Nat) (row : Row) (stored : world.records recordType id = some row) :
    ∃ later, (step app world next).records recordType id = some later := by
  rcases step_writes_at_most_one_row app world next with same | ⟨move, view, _, _, written⟩
  · exact ⟨row, by rw [same]; exact stored⟩
  · rw [written]
    by_cases here : recordType = move.action.recordType ∧ id = move.target
    · obtain ⟨sameType, sameId⟩ := here
      subst sameType
      subst sameId
      exact ⟨_, writing_a_row_reads_back _ _ _ _⟩
    · exact ⟨row, by rw [writing_a_row_leaves_the_others _ _ _ _ _ _ here]; exact stored⟩

/-! ## One move, seen through the question about it -/

/-- The row the question's terms compute is the row the step commits. -/
theorem row_after_through_the_question {action : Action} {before other input context : Row}
    (seen : SeenThroughQuestion action before other input context) :
    rowOf (termsAfter action (recordBefore action)) (assignmentFor before other input context) =
      applyEffects action.effects (moveView before input context) before := by
  rw [terms_after_mean_the_row_after, seen.before_is_right]
  rfl

/-- `assumingBefore` asks nothing of a first move, and of any other move only what held before. -/
theorem assumption_is_met {action : Action} {stored : Option Row} {before : Row}
    {heldBefore : Question} {values : Assignment}
    (starts : startingRow action stored = some before)
    (held : stored = some before → heldBefore.eval values = true) :
    (assumingBefore action heldBefore).eval values = true := by
  unfold assumingBefore
  split
  · rfl
  · rename_i statuses startsHere
    exact held (starting_on_existing_reads_the_stored_row startsHere starts)

/-- The moved record's row, through the terms for it. -/
theorem moved_record_reads_the_moved_row (moved other input context : Row) :
    rowOf movedRecord (assignmentFor moved other input context) = moved := rfl

/-- The other record's row, through the terms for it. -/
theorem other_record_reads_the_other_row (moved other input context : Row) :
    rowOf otherRecord (assignmentFor moved other input context) = other := rfl

/-- An implication that is valid gives its conclusion when its hypothesis holds. -/
theorem conclusion_of_implication {hypothesis conclusion : Question} {values : Assignment}
    (holds : (Term.implies hypothesis conclusion).eval values = true)
    (met : hypothesis.eval values = true) : conclusion.eval values = true := by
  simpa [Term.eval, met] using holds

/-- A conjunction is true when both of its parts are. -/
theorem both_parts_of_conjunction {first second : Question} {values : Assignment}
    (firstHolds : first.eval values = true) (secondHolds : second.eval values = true) :
    (Term.conj first second).eval values = true := by
  simp [Term.eval, firstHolds, secondHolds]

end Translation
