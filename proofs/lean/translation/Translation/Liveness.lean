import Translation.Moves

/-!
# Liveness rules: one hop, over a follow-on the kernel owes

The rule is "whenever `whenever` holds of a record, `eventually` holds of it later", on every fair
run. The outline names one follow-on. The proof is UNITY's `ensures`: a waiting record stays waiting
until it arrives, and a waiting record always has the follow-on armed, whose fire and give-up each
make it arrive. The only thing assumed about a run is that everything queued ends
(`EverythingQueuedEnds`), so nothing here relies on a person or an agent doing anything.

Here a move is refused only for its status or its guard, so `ending_action_arrives` shows a due fire is
not refused for those. The real kernel may also refuse it for a reached budget or chain bound (S-WORK-09),
at the door (S-AUTH-06) or by a run-time rule check (S-VERIFY-06). Those paths are not modeled, so a run
that takes one is not a run this proof covers. `Translation.lean` says so too.

Outlines of more than one hop are not covered.
-/

namespace Translation

variable {app : App} {recordType : String} {whenever eventually : Expr OneRecord .bool}
  {outline : LeadsToOutline}

/-- A record is waiting: its trigger holds and what it leads to does not yet. -/
def isWaiting (whenever eventually : Expr OneRecord .bool) (row : Row) : Bool :=
  whenever.eval (oneRecordView row) && !eventually.eval (oneRecordView row)

/-- This queued follow-on is the one the outline names, for this record. -/
structure Queued.IsOutlined (queued : Queued) (outline : LeadsToOutline) (id : Nat) : Prop where
  action : queued.action = outline.onFire
  giveUp : queued.giveUpAction = some outline.onGiveUp
  target : queued.target = id

theorem waiting_over_terms (record : RowTerms) (values : Assignment) :
    (waiting whenever eventually record).eval values =
      isWaiting whenever eventually (rowOf record values) := by
  simp only [waiting, Term.eval, fact_about_means_the_fact, isWaiting]

theorem existing_action_has_source_statuses {action : Action}
    (onExisting : action.startsOnExisting = true) : ∃ statuses, action.start = .fromStatuses statuses := by
  unfold Action.startsOnExisting at onExisting
  split at onExisting
  · simp at onExisting
  · rename_i statuses startsHere
    exact ⟨statuses, startsHere⟩

/-- A move that the question calls allowed is one the step over values allows. -/
theorem allowed_in_the_question_is_allowed_in_the_step {action : Action} {statuses : List String}
    (startsHere : action.start = .fromStatuses statuses) (before other input context : Row)
    (allowed : (moveAllowed action).eval (assignmentFor before other input context) = true) :
    startingRow action (some before) = some before ∧
      action.guard.eval (moveView before input context) = true := by
  unfold moveAllowed at allowed
  simp only at allowed
  rw [startsHere] at allowed
  simp only [Term.eval, Bool.and_eq_true, status_test_means_contains] at allowed
  obtain ⟨inStatuses, guardPasses⟩ := allowed
  constructor
  · unfold startingRow
    rw [startsHere]
    simp only
    have hasStatus : statuses.contains (before statusField) = true := inStatuses
    simp only [hasStatus, ite_true]
  · rw [term_of_expression_means_the_expression, move_reads_mean_the_move_view,
      existing_action_starts_from_moved_record startsHere] at guardPasses
    exact guardPasses

/-- A waiting record stays waiting or arrives, whichever move runs on it. -/
theorem move_keeps_waiting_or_arrives {action : Action}
    (valid : (staysWaitingOrArrives whenever eventually action).Valid)
    {statuses : List String} (startsHere : action.start = .fromStatuses statuses)
    {stored : Option Row} {before : Row} (input context : Row)
    (starts : startingRow action stored = some before)
    (guardPasses : action.guard.eval (moveView before input context) = true)
    (waitingBefore : isWaiting whenever eventually before = true) :
    let after := applyEffects action.effects (moveView before input context) before
    isWaiting whenever eventually after = true ∨
      eventually.eval (oneRecordView after) = true := by
  have seen := allowed_move_meets_the_question action stored before blankRow input context starts
    guardPasses
  have rowAfter := row_after_through_the_question seen
  rw [existing_action_starts_from_moved_record startsHere] at rowAfter
  have waitingOverTerms :
      (waiting whenever eventually movedRecord).eval
        (assignmentFor before blankRow input context) = true := by
    rw [waiting_over_terms, moved_record_reads_the_moved_row]
    exact waitingBefore
  have answer := valid (assignmentFor before blankRow input context)
  have concluded := conclusion_of_implication answer
    (both_parts_of_conjunction waitingOverTerms seen.allowed)
  simp only [Term.eval, Bool.or_eq_true] at concluded
  rw [show (Term.eval (assignmentFor before blankRow input context)
      (waiting whenever eventually (termsAfter action movedRecord))) =
      isWaiting whenever eventually
        (rowOf (termsAfter action movedRecord) (assignmentFor before blankRow input context))
      from waiting_over_terms _ _, fact_about_means_the_fact, rowAfter] at concluded
  exact concluded

/-- A move that arms nothing cannot start a record waiting. -/
theorem move_cannot_start_waiting {action : Action}
    (valid : (cannotStartWaiting whenever eventually action).Valid)
    {stored : Option Row} {before : Row} (input context : Row)
    (starts : startingRow action stored = some before)
    (guardPasses : action.guard.eval (moveView before input context) = true)
    (notBefore : stored = some before → isWaiting whenever eventually before = false) :
    isWaiting whenever eventually
      (applyEffects action.effects (moveView before input context) before) = false := by
  have seen := allowed_move_meets_the_question action stored before blankRow input context starts
    guardPasses
  have assumed :
      (assumingBefore action (.neg (waiting whenever eventually movedRecord))).eval
        (assignmentFor before blankRow input context) = true :=
    assumption_is_met starts fun storedIsBefore => by
      simp only [Term.eval, waiting_over_terms, moved_record_reads_the_moved_row,
        notBefore storedIsBefore, Bool.not_false]
  have answer := valid (assignmentFor before blankRow input context)
  have concluded := conclusion_of_implication answer
    (both_parts_of_conjunction assumed seen.allowed)
  simp only [Term.eval, waiting_over_terms, row_after_through_the_question seen,
    Bool.not_eq_true'] at concluded
  exact concluded

/-- The follow-on's ending action runs on any waiting record, whatever its input, and arrives. -/
theorem ending_action_arrives {action : Action}
    (valid : (endingArrives eventually whenever action).Valid)
    {statuses : List String} (startsHere : action.start = .fromStatuses statuses)
    (before input context : Row) (waitingBefore : isWaiting whenever eventually before = true) :
    startingRow action (some before) = some before ∧
      action.guard.eval (moveView before input context) = true ∧
      eventually.eval (oneRecordView
        (applyEffects action.effects (moveView before input context) before)) = true := by
  have answer := valid (assignmentFor before blankRow input context)
  have waitingOverTerms :
      (waiting whenever eventually movedRecord).eval
        (assignmentFor before blankRow input context) = true := by
    rw [waiting_over_terms, moved_record_reads_the_moved_row]
    exact waitingBefore
  have concluded := conclusion_of_implication answer waitingOverTerms
  simp only [Term.eval, Bool.and_eq_true] at concluded
  obtain ⟨allowed, arrives⟩ := concluded
  obtain ⟨starts, guardPasses⟩ :=
    allowed_in_the_question_is_allowed_in_the_step startsHere before blankRow input context allowed
  have seen := allowed_move_meets_the_question action (some before) before blankRow input context
    starts guardPasses
  have rowAfter := row_after_through_the_question seen
  rw [existing_action_starts_from_moved_record startsHere] at rowAfter
  rw [fact_about_means_the_fact, rowAfter] at arrives
  exact ⟨starts, guardPasses, arrives⟩

/-! ## The queue -/

/-- Taking one entry off a list leaves any entry of another value. -/
theorem other_entry_survives_erase {α : Type} {list : List α} {position : Nat} {entry : α}
    (isThere : entry ∈ list) (other : ∀ taken, list[position]? = some taken → taken ≠ entry) :
    entry ∈ list.eraseIdx position := by
  induction list generalizing position with
  | nil => simp at isThere
  | cons head tail ih =>
    cases position with
    | zero =>
      simp only [List.eraseIdx_zero, List.tail_cons]
      simp only [List.getElem?_cons_zero, Option.some.injEq, forall_eq'] at other
      cases List.mem_cons.mp isThere with
      | inl isHead => exact absurd isHead.symm other
      | inr inTail => exact inTail
    | succ position =>
      simp only [List.eraseIdx_cons_succ, List.mem_cons]
      cases List.mem_cons.mp isThere with
      | inl isHead => exact Or.inl isHead
      | inr inTail =>
        refine Or.inr (ih inTail fun taken here => ?_)
        exact other taken (by simpa using here)

/-- A follow-on no step ends stays queued. -/
theorem follow_on_stays_until_it_ends {world : World} {next : Step} {queued : Queued}
    (isQueued : queued ∈ world.pending) (notEnded : ¬ Ends world next queued) :
    queued ∈ (takeFollowOn world next).pending := by
  cases next with
  | idle => exact isQueued
  | call action target input context => exact isQueued
  | deliver position answer context =>
    simp only [takeFollowOn]
    split
    · rename_i taken here
      split
      · rename_i due
        refine other_entry_survives_erase isQueued fun other otherHere isSame => notEnded ?_
        rw [here] at otherHere
        simp only [Option.some.injEq] at otherHere
        subst otherHere
        subst isSame
        exact ⟨here, due⟩
      · exact isQueued
    · exact isQueued
  | giveUp position answer context =>
    refine other_entry_survives_erase isQueued fun other otherHere isSame => notEnded ?_
    subst isSame
    exact otherHere

/-- A committed or refused move only ever adds to the queue. -/
theorem moves_keep_the_queue {world : World} {move : Attempt} {queued : Queued}
    (isQueued : queued ∈ world.pending) : queued ∈ (tryMove world move).pending := by
  unfold tryMove
  split
  · exact isQueued
  · exact List.mem_append_left _ isQueued

/-- A step only removes the follow-on it ends. -/
theorem steps_keep_what_they_do_not_end {world : World} {next : Step} {queued : Queued}
    (isQueued : queued ∈ world.pending) (notEnded : ¬ Ends world next queued) :
    queued ∈ (step app world next).pending := by
  have stays := follow_on_stays_until_it_ends isQueued notEnded
  unfold step
  simp only
  split
  · exact moves_keep_the_queue stays
  · exact stays

/-- A move that arms the outline's follow-on queues it for its own record. -/
theorem arming_queues_the_follow_on {world : World} {move : Attempt} {view : MoveSlot → Row}
    (allowed : allowedView world move = some view)
    (arms : move.action.arms outline = true) :
    ∃ queued ∈ (tryMove world move).pending, queued.IsOutlined outline move.target := by
  unfold Action.arms at arms
  obtain ⟨followOn, isDeclared, isTheOne⟩ := List.any_eq_true.mp arms
  simp only [Bool.and_eq_true, beq_iff_eq] at isTheOne
  obtain ⟨⟨⟨_, firesAction⟩, givesUp⟩, ownRecord⟩ := isTheOne
  refine ⟨arm view move.target followOn, ?_, ⟨firesAction, ?_, ?_⟩⟩
  · simp only [tryMove, allowed]
    exact List.mem_append_right _ (List.mem_map.mpr ⟨followOn, isDeclared, rfl⟩)
  · exact givesUp
  · simp only [arm]
    split
    · rfl
    · rename_i targetHere
      rw [targetHere] at ownRecord
      simp at ownRecord

/-! ## What the questions give -/

/-- Everything a liveness rule's valid questions give, one field per kind of question. -/
structure LivenessAnswers (app : App) (recordType : String)
    (whenever eventually : Expr OneRecord .bool) (outline : LeadsToOutline)
    (fire giveUp : Action) : Prop where
  fireNamed : app.actionNamed outline.onFire = some fire
  giveUpNamed : app.actionNamed outline.onGiveUp = some giveUp
  fireOnType : fire.recordType = recordType
  giveUpOnType : giveUp.recordType = recordType
  fireOnExisting : fire.startsOnExisting = true
  giveUpOnExisting : giveUp.startsOnExisting = true
  fireArrives : (endingArrives eventually whenever fire).Valid
  giveUpArrives : (endingArrives eventually whenever giveUp).Valid
  stays : ∀ action ∈ actionsOn app recordType, action.startsOnExisting = true →
    (staysWaitingOrArrives whenever eventually action).Valid
  cannotStart : ∀ action ∈ actionsOn app recordType, action.arms outline = false →
    (cannotStartWaiting whenever eventually action).Valid

/-- The questions for an outline are exactly what `LivenessAnswers` asks for. -/
theorem answers_from_the_questions {questions : List Question}
    (translated : livenessQuestions app recordType whenever eventually outline = some questions)
    (valid : ∀ question ∈ questions, question.Valid) :
    ∃ fire giveUp, LivenessAnswers app recordType whenever eventually outline fire giveUp := by
  unfold livenessQuestions at translated
  split at translated
  · rename_i fire giveUp fireNamed giveUpNamed
    split at translated
    · rename_i checks
      simp only [Bool.and_eq_true, beq_iff_eq] at checks
      obtain ⟨⟨⟨fireOnType, giveUpOnType⟩, fireOnExisting⟩, giveUpOnExisting⟩ := checks
      simp only [Option.some.injEq] at translated
      subst translated
      refine ⟨fire, giveUp, fireNamed, giveUpNamed, fireOnType, giveUpOnType, fireOnExisting,
        giveUpOnExisting, valid _ (by simp), valid _ (by simp), ?_, ?_⟩
      · intro action isAsked onExisting
        refine valid _ (List.mem_cons_of_mem _ (List.mem_cons_of_mem _ ?_))
        refine List.mem_flatMap.mpr ⟨action, isAsked, ?_⟩
        simp [livenessQuestionsOf, onExisting]
      · intro action isAsked armsNothing
        refine valid _ (List.mem_cons_of_mem _ (List.mem_cons_of_mem _ ?_))
        refine List.mem_flatMap.mpr ⟨action, isAsked, ?_⟩
        simp [livenessQuestionsOf, armsNothing]
    · simp at translated
  · simp at translated

variable {fire giveUp : Action}

/-- The step on a waiting record runs one of the two ending actions: the record arrives. -/
theorem ending_action_writes_arrival {world : World} {next : Step} {id : Nat} {row : Row}
    {action : Action} {input context : Row}
    (attempted : attemptOf app world next = some ⟨action, id, input, context⟩)
    (onType : action.recordType = recordType) (onExisting : action.startsOnExisting = true)
    (arrives : (endingArrives eventually whenever action).Valid)
    (stored : world.records recordType id = some row)
    (waitingNow : isWaiting whenever eventually row = true) :
    ∃ later, (step app world next).records recordType id = some later ∧
      eventually.eval (oneRecordView later) = true := by
  obtain ⟨statuses, startsHere⟩ := existing_action_has_source_statuses onExisting
  obtain ⟨starts, guardPasses, reached⟩ := ending_action_arrives arrives startsHere row input context
    waitingNow
  have sameRecords := taking_a_follow_on_keeps_the_records world next
  have allowed : allowedView (takeFollowOn world next) ⟨action, id, input, context⟩ =
      some (moveView row input context) := by
    simp only [allowedView, sameRecords, onType, stored, starts, guardPasses, ite_true]
  refine ⟨applyEffects action.effects (moveView row input context) row, ?_, reached⟩
  simp only [step, attempted, tryMove, allowed, sameRecords, onType]
  exact writing_a_row_reads_back _ _ _ _

/-- A step that ends the outline's follow-on on a waiting record makes that record arrive, whether
the follow-on was delivered or given up. -/
theorem ending_the_follow_on_arrives 
    (answers : LivenessAnswers app recordType whenever eventually outline fire giveUp)
    {world : World} {next : Step} {queued : Queued} {id : Nat} {row : Row}
    (ended : Ends world next queued) (outlined : queued.IsOutlined outline id)
    (stored : world.records recordType id = some row)
    (waitingNow : isWaiting whenever eventually row = true) :
    ∃ later, (step app world next).records recordType id = some later ∧
      eventually.eval (oneRecordView later) = true := by
  cases next with
  | idle => exact ended.elim
  | call name target input context => exact ended.elim
  | deliver position answer context =>
    obtain ⟨here, due⟩ := ended
    have attempted : attemptOf app world (.deliver position answer context) =
        some ⟨fire, id, if queued.answeredOutside then answer else queued.input, context⟩ := by
      simp only [attemptOf, here, due, ite_true, outlined.action, answers.fireNamed, outlined.target]
    exact ending_action_writes_arrival attempted answers.fireOnType answers.fireOnExisting
      answers.fireArrives stored waitingNow
  | giveUp position answer context =>
    have here : world.pending[position]? = some queued := ended
    have attempted : attemptOf app world (.giveUp position answer context) =
        some ⟨giveUp, id, answer, context⟩ := by
      simp only [attemptOf, here, outlined.giveUp, answers.giveUpNamed, outlined.target]
    exact ending_action_writes_arrival attempted answers.giveUpOnType answers.giveUpOnExisting
      answers.giveUpArrives stored waitingNow

/-- A waiting record, one step on: still waiting, or arrived. -/
theorem waiting_record_one_step_on 
    (answers : LivenessAnswers app recordType whenever eventually outline fire giveUp)
    (world : World) (next : Step) {id : Nat} {row : Row}
    (stored : world.records recordType id = some row)
    (waitingNow : isWaiting whenever eventually row = true) :
    ∃ later, (step app world next).records recordType id = some later ∧
      (isWaiting whenever eventually later = true ∨
        eventually.eval (oneRecordView later) = true) := by
  rcases step_writes_at_most_one_row app world next with same | ⟨move, view, attempted, allowed, written⟩
  · exact ⟨row, by rw [same]; exact stored, Or.inl waitingNow⟩
  · by_cases here : recordType = move.action.recordType ∧ id = move.target
    · obtain ⟨sameType, sameId⟩ := here
      subst sameId
      obtain ⟨before, starts, isView, guardPasses⟩ := allowed_view_is_the_moves_view allowed
      subst isView
      have storedForMove : world.records move.action.recordType move.target = some row := by
        rw [← sameType]; exact stored
      rw [storedForMove] at starts
      have isAsked := attempted_action_is_asked_about attempted sameType
      cases startsHere : move.action.start with
      | firstMove _ =>
        have := (first_move_needs_no_record startsHere starts).1
        simp at this
      | fromStatuses statuses =>
        have sameRow := starting_on_existing_reads_the_stored_row startsHere starts
        simp only [Option.some.injEq] at sameRow
        subst sameRow
        have onExisting : move.action.startsOnExisting = true := by
          unfold Action.startsOnExisting
          rw [startsHere]
        refine ⟨_, ?_, move_keeps_waiting_or_arrives (answers.stays _ isAsked onExisting) startsHere
          move.input move.context starts guardPasses waitingNow⟩
        rw [written, sameType]
        exact writing_a_row_reads_back _ _ _ _
    · exact ⟨row, by rw [written, writing_a_row_leaves_the_others _ _ _ _ _ _ here]; exact stored,
        Or.inl waitingNow⟩

/-- One step keeps the fact that every waiting record has the outline's follow-on queued. -/
theorem waiting_records_stay_armed 
    (answers : LivenessAnswers app recordType whenever eventually outline fire giveUp)
    (world : World) (next : Step)
    (armed : ∀ id row, world.records recordType id = some row →
      isWaiting whenever eventually row = true →
      ∃ queued ∈ world.pending, queued.IsOutlined outline id)
    (id : Nat) (row : Row)
    (stored : (step app world next).records recordType id = some row)
    (waitingNow : isWaiting whenever eventually row = true) :
    ∃ queued ∈ (step app world next).pending, queued.IsOutlined outline id := by
  by_cases wasWaiting : ∃ earlier, world.records recordType id = some earlier ∧
      isWaiting whenever eventually earlier = true
  · obtain ⟨earlier, storedEarlier, waitingEarlier⟩ := wasWaiting
    obtain ⟨queued, isQueued, outlined⟩ := armed id earlier storedEarlier waitingEarlier
    refine ⟨queued, steps_keep_what_they_do_not_end isQueued fun ended => ?_, outlined⟩
    obtain ⟨later, storedLater, arrived⟩ := ending_the_follow_on_arrives answers ended outlined
      storedEarlier waitingEarlier
    rw [stored] at storedLater
    simp only [Option.some.injEq] at storedLater
    subst storedLater
    simp [isWaiting, arrived] at waitingNow
  · rcases step_writes_at_most_one_row app world next with
      same | ⟨move, view, attempted, allowed, written⟩
    · rw [same] at stored
      exact absurd ⟨row, stored, waitingNow⟩ wasWaiting
    · rw [written] at stored
      by_cases here : recordType = move.action.recordType ∧ id = move.target
      · obtain ⟨sameType, sameId⟩ := here
        subst sameId
        rw [sameType, writing_a_row_reads_back] at stored
        simp only [Option.some.injEq] at stored
        have sameRecords := taking_a_follow_on_keeps_the_records world next
        cases arms : move.action.arms outline with
        | true =>
          have stillAllowed : allowedView (takeFollowOn world next) move = some view := by
            rw [allowed_view_reads_only_the_records sameRecords, allowed]
          obtain ⟨queued, isQueued, outlined⟩ := arming_queues_the_follow_on stillAllowed arms
          refine ⟨queued, ?_, outlined⟩
          simp only [step, attempted]
          exact isQueued
        | false =>
          obtain ⟨before, starts, isView, guardPasses⟩ := allowed_view_is_the_moves_view allowed
          subst isView
          have notStarted := move_cannot_start_waiting
            (answers.cannotStart _ (attempted_action_is_asked_about attempted sameType) arms)
            move.input move.context starts guardPasses fun storedIsBefore => by
              cases waitingBefore : isWaiting whenever eventually before with
              | false => rfl
              | true =>
                exact absurd ⟨before, by rw [sameType]; exact storedIsBefore, waitingBefore⟩
                  wasWaiting
          subst stored
          simp only [moveView] at waitingNow
          rw [notStarted] at waitingNow
          simp at waitingNow
      · rw [writing_a_row_leaves_the_others _ _ _ _ _ _ here] at stored
        exact absurd ⟨row, stored, waitingNow⟩ wasWaiting

/-- On every run, a waiting record has the outline's follow-on queued. -/
theorem waiting_record_has_its_follow_on 
    (answers : LivenessAnswers app recordType whenever eventually outline fire giveUp)
    (run : Nat → Step) (n id : Nat) (row : Row)
    (stored : (worldAt app run n).records recordType id = some row)
    (waitingNow : isWaiting whenever eventually row = true) :
    ∃ queued ∈ (worldAt app run n).pending, queued.IsOutlined outline id := by
  induction n generalizing id row with
  | zero => simp [worldAt, World.empty] at stored
  | succ n ih =>
    exact waiting_records_stay_armed answers (worldAt app run n) (run n) ih id row stored waitingNow

/-- A liveness rule's questions being valid means: on every run on which everything queued ends,
whenever the trigger holds of a record, what it leads to holds of that record at that point or later. -/
theorem liveness_rule_holds {questions : List Question}
    (translated : livenessQuestions app recordType whenever eventually outline = some questions)
    (valid : ∀ question ∈ questions, question.Valid) :
    Rule.HoldsOnEveryRun app (.liveness recordType whenever eventually (some outline)) := by
  obtain ⟨fire, giveUp, answers⟩ := answers_from_the_questions translated valid
  intro run everythingEnds n id row stored triggered
  cases arrivedNow : eventually.eval (oneRecordView row) with
  | true => exact ⟨n, Nat.le_refl n, row, stored, arrivedNow⟩
  | false =>
    have waitingNow : isWaiting whenever eventually row = true := by
      simp [isWaiting, triggered, arrivedNow]
    obtain ⟨queued, isQueued, outlined⟩ :=
      waiting_record_has_its_follow_on answers run n id row stored waitingNow
    obtain ⟨endsAt, later, ended⟩ := everythingEnds n queued isQueued
    -- Until the follow-on ends, the record is waiting or has already arrived.
    have untilItEnds : ∀ k, n ≤ k →
        (∃ m, n ≤ m ∧ ∃ reached, (worldAt app run m).records recordType id = some reached ∧
          eventually.eval (oneRecordView reached) = true) ∨
        (∃ current, (worldAt app run k).records recordType id = some current ∧
          isWaiting whenever eventually current = true) := by
      intro k atLeast
      induction atLeast with
      | refl => exact Or.inr ⟨row, stored, waitingNow⟩
      | @step k atLeast ih =>
        rcases ih with arrivedEarlier | ⟨current, storedCurrent, waitingCurrent⟩
        · exact Or.inl arrivedEarlier
        · obtain ⟨next, storedNext, outcome⟩ :=
            waiting_record_one_step_on answers (worldAt app run k) (run k) storedCurrent waitingCurrent
          rcases outcome with stillWaiting | arrived
          · exact Or.inr ⟨next, storedNext, stillWaiting⟩
          · exact Or.inl ⟨k + 1, Nat.le.step atLeast, next, storedNext, arrived⟩
    rcases untilItEnds endsAt later with arrivedEarlier | ⟨current, storedCurrent, waitingCurrent⟩
    · exact arrivedEarlier
    · obtain ⟨reached, storedReached, arrived⟩ := ending_the_follow_on_arrives answers ended outlined
        storedCurrent waitingCurrent
      exact ⟨endsAt + 1, by omega, reached, storedReached, arrived⟩

end Translation
