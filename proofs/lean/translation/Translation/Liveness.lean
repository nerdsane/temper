import Translation.Moves

/-!
# Liveness rules: one hop, over a follow-on the kernel owes

A rule says that from any state where `whenever` holds, `eventually` holds at that state or a later one, on
every fair run. Its questions are about one record, so what they give is this: a record for which the trigger
holds gets what it leads to, later. `each_record_arrives` is that. "There is a record such that" on both
sides follows, since the record that started waiting is the one that arrives, and that is the only form of
rule that gets questions.

The outline names one follow-on and the actions whose moves arrive. The proof is UNITY's `ensures`: a
waiting record stays waiting until it arrives, and a waiting record always has the follow-on armed, each of
whose ends makes it arrive. The only thing assumed about a run is that everything queued ends or is replaced
(`EverythingQueuedEnds`), so nothing here relies on a person or an agent doing anything.

A timer armed again replaces its last arming, which then never fires (S-WORK-02), so a waiting record could
keep losing its arming. So each move that arms the outline's timer must take a waiting record to arrival
(`rearmingArrives`), which makes a replacing move one more way the follow-on's row ends in arrival.

Its ends are the follow-on's delivery and every other outcome (S-VERIFY-03: "on each of those paths"). A call
that declares a path for each outcome can meet that. A timer or an intent can't: they declare no path, so a
give-up writes no record and a waiting record stays waiting. So a rule resting on one of those alone gets a
question that is not valid, and `the_timer_alone_has_an_invalid_question` shows it. What such a rule can have
is `Rule.HoldsWhileNothingGivesUp`, from the same proof with `everyPath` false: `Translation.lean` says what
that leaves open.

Here a move is refused only for its status, for its guard or because it stops on a count below zero, so
`ending_action_arrives` shows an action is not refused for those. The Rust kernel may also refuse it for a
reached budget or chain bound (S-WORK-09), at the authorizer (S-AUTH-06), by a run-time rule check (S-VERIFY-06) or
past the step's own limits (`StepError::Limit`). Those paths are not modeled. A refusal of a fire or an intent for
one of them writes no record, which is the step `.giveUp` here, and so is a refusal of a message or a call that
takes a declared path. A refusal of the move a path names has no step here, so a run that takes one is not a run
this proof covers. `Translation.lean` says so too.

Outlines of more than one hop are not covered.
-/

namespace Translation

variable {app : App} {recordType : String} {whenever eventually : Expr OneRecord .bool}
  {outline : LeadsToOutline} {everyPath : Bool}

/-- A record is waiting: its trigger holds and what it leads to does not yet. -/
def isWaiting (whenever eventually : Expr OneRecord .bool) (row : Row) : Bool :=
  whenever.eval (oneRecordView row) && !eventually.eval (oneRecordView row)

/-- This queued follow-on is the outline's, for this record: it has the outline's name, it was sent by the
record and its ends arrive. -/
structure Queued.IsOutlined (queued : Queued) (everyPath : Bool) (outline : LeadsToOutline)
    (recordType : String) (id : Nat) : Prop where
  name : queued.name = outline.followOn
  senderType : queued.senderType = recordType
  sender : queued.sender = id
  ends : queued.kind.endsIn everyPath outline.arrivals = true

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
      action.goesThrough (moveView before input context) = true := by
  unfold moveAllowed at allowed
  rw [startsHere] at allowed
  simp only [Term.eval, Bool.and_eq_true, status_test_means_contains] at allowed
  obtain ⟨inStatuses, goes⟩ := allowed
  constructor
  · unfold startingRow
    rw [startsHere]
    simp only
    have hasStatus : statuses.contains (before statusField) = true := inStatuses
    simp only [hasStatus, ite_true]
  · rw [move_goes_through_means_it_goes_through,
      existing_action_starts_from_moved_record startsHere] at goes
    exact goes

/-- A waiting record stays waiting or arrives, whichever move runs on it. -/
theorem move_keeps_waiting_or_arrives {action : Action}
    (valid : (staysWaitingOrArrives whenever eventually action).Valid)
    {statuses : List String} (startsHere : action.start = .fromStatuses statuses)
    {stored : Option Row} {before : Row} (input context : Row)
    (starts : startingRow action stored = some before)
    (goes : action.goesThrough (moveView before input context) = true)
    (waitingBefore : isWaiting whenever eventually before = true) :
    let after := applyEffects action.effects (moveView before input context) before
    isWaiting whenever eventually after = true ∨
      eventually.eval (oneRecordView after) = true := by
  have seen := allowed_move_meets_the_question action stored before blankRow input context starts
    goes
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

/-- A move that arms the outline's timer again takes a waiting record to arrival. -/
theorem move_arrives_when_it_rearms {action : Action}
    (valid : (rearmingArrives whenever eventually action).Valid)
    {statuses : List String} (startsHere : action.start = .fromStatuses statuses)
    {stored : Option Row} {before : Row} (input context : Row)
    (starts : startingRow action stored = some before)
    (goes : action.goesThrough (moveView before input context) = true)
    (waitingBefore : isWaiting whenever eventually before = true) :
    eventually.eval (oneRecordView
      (applyEffects action.effects (moveView before input context) before)) = true := by
  have seen := allowed_move_meets_the_question action stored before blankRow input context starts
    goes
  have rowAfter := row_after_through_the_question seen
  rw [existing_action_starts_from_moved_record startsHere] at rowAfter
  have waitingOverTerms :
      (waiting whenever eventually movedRecord).eval
        (assignmentFor before blankRow input context) = true := by
    rw [waiting_over_terms, moved_record_reads_the_moved_row]
    exact waitingBefore
  have concluded := conclusion_of_implication (valid (assignmentFor before blankRow input context))
    (both_parts_of_conjunction waitingOverTerms seen.allowed)
  rw [fact_about_means_the_fact, rowAfter] at concluded
  exact concluded

/-- A move that arms nothing cannot start a record waiting. -/
theorem move_cannot_start_waiting {action : Action}
    (valid : (cannotStartWaiting whenever eventually action).Valid)
    {stored : Option Row} {before : Row} (input context : Row)
    (starts : startingRow action stored = some before)
    (goes : action.goesThrough (moveView before input context) = true)
    (notBefore : stored = some before → isWaiting whenever eventually before = false) :
    isWaiting whenever eventually
      (applyEffects action.effects (moveView before input context) before) = false := by
  have seen := allowed_move_meets_the_question action stored before blankRow input context starts
    goes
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
      action.goesThrough (moveView before input context) = true ∧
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
  obtain ⟨starts, goes⟩ :=
    allowed_in_the_question_is_allowed_in_the_step startsHere before blankRow input context allowed
  have seen := allowed_move_meets_the_question action (some before) before blankRow input context
    starts goes
  have rowAfter := row_after_through_the_question seen
  rw [existing_action_starts_from_moved_record startsHere] at rowAfter
  rw [fact_about_means_the_fact, rowAfter] at arrives
  exact ⟨starts, goes, arrives⟩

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
  have taken : ∀ position context,
      (¬ (world.pending[position]? = some queued ∧ isDue queued context = true)) →
      queued ∈ (match world.pending[position]? with
        | some taken =>
          if isDue taken context = true then
            ({ world with pending := world.pending.eraseIdx position } : World) else world
        | none => world).pending := by
    intro position context notThisOne
    split
    · rename_i taken here
      split
      · rename_i due
        refine other_entry_survives_erase isQueued fun other otherHere isSame => notThisOne ?_
        rw [here] at otherHere
        simp only [Option.some.injEq] at otherHere
        subst otherHere
        subst isSame
        exact ⟨here, due⟩
      · exact isQueued
    · exact isQueued
  cases next with
  | idle => exact isQueued
  | call action target input context => exact isQueued
  | deliver position answer context => exact taken position context notEnded
  | giveUp position outcome answer context => exact taken position context notEnded

/-- A row stays when an arming that does not replace it joins the queue. -/
theorem enqueue_keeps_the_rest {pending : List Queued} {armed queued : Queued} (isQueued : queued ∈ pending)
    (notReplaced : armed.replaces queued = false) : queued ∈ enqueue pending armed :=
  List.mem_append_left _ (List.mem_filter.mpr ⟨isQueued, by simp [notReplaced]⟩)

/-- A row stays when no arming that joins the queue replaces it. -/
theorem armings_keep_the_rest {rows pending : List Queued} {queued : Queued} (isQueued : queued ∈ pending)
    (notReplaced : ∀ armed ∈ rows, armed.replaces queued = false) :
    queued ∈ rows.foldl enqueue pending := by
  induction rows generalizing pending with
  | nil => exact isQueued
  | cons armed rest ih =>
    exact ih (enqueue_keeps_the_rest isQueued (notReplaced armed (List.mem_cons_self ..)))
      fun other isOther => notReplaced other (List.mem_cons_of_mem _ isOther)

/-- A step only removes the follow-on it ends and the rows its commit replaces. -/
theorem steps_keep_what_they_do_not_end {world : World} {next : Step} {queued : Queued}
    (isQueued : queued ∈ world.pending) (notEnded : ¬ Ends world next queued)
    (notReplaced : ¬ Replaces app world next queued) :
    queued ∈ (step app world next).pending := by
  have stays := follow_on_stays_until_it_ends isQueued notEnded
  unfold step
  simp only
  split
  · rename_i move attempted
    refine List.mem_append_left _ ?_
    unfold tryMove
    split
    · exact stays
    · rename_i view allowed
      refine armings_keep_the_rest stays fun armed isArmed => ?_
      cases isReplaced : armed.replaces queued with
      | false => rfl
      | true => exact absurd ⟨move, view, attempted, allowed, armed, isArmed, isReplaced⟩ notReplaced
  · exact stays

/-- A commit keeps what a follow-on's kind says of its ends. -/
theorem arming_keeps_the_ends (view : MoveSlot → Row) (after : Row) (ownType : String) (ownId : Nat)
    (followOn : FollowOn) (arrivals : List String) :
    (arm view after ownType ownId followOn).kind.endsIn everyPath arrivals =
      followOn.kind.endsIn everyPath arrivals := by
  simp only [arm]
  cases followOn.kind <;> rfl

/-- A commit keeps whether a follow-on is a timer. -/
theorem arming_keeps_what_is_a_timer (view : MoveSlot → Row) (after : Row) (ownType : String) (ownId : Nat)
    (followOn : FollowOn) :
    (arm view after ownType ownId followOn).kind.isTimer = followOn.kind.isTimer := by
  simp only [arm]
  cases followOn.kind <;> rfl

/-- Of a move's rows that join the queue, a row of the outline's stands once they all have, if every one of
them by that name is the outline's: a later row by another name leaves it, and a later one by that name is the
outline's too. -/
theorem an_outlined_row_stands {rows pending : List Queued} {recordType : String} {id : Nat}
    (some : ∃ armed ∈ rows, armed.IsOutlined everyPath outline recordType id)
    (named : ∀ armed ∈ rows, armed.name = outline.followOn →
      armed.IsOutlined everyPath outline recordType id) :
    ∃ queued ∈ rows.foldl enqueue pending, queued.IsOutlined everyPath outline recordType id := by
  induction rows generalizing pending with
  | nil =>
    obtain ⟨_, isArmed, _⟩ := some
    simp at isArmed
  | cons first rest ih =>
    by_cases later : ∃ armed ∈ rest, armed.IsOutlined everyPath outline recordType id
    · exact ih later fun armed isArmed => named armed (List.mem_cons_of_mem _ isArmed)
    · have outlined : first.IsOutlined everyPath outline recordType id := by
        obtain ⟨armed, isArmed, isOutlined⟩ := some
        cases List.mem_cons.mp isArmed with
        | inl isFirst => exact isFirst ▸ isOutlined
        | inr inRest => exact absurd ⟨armed, inRest, isOutlined⟩ later
      have joined : first ∈ enqueue pending first := List.mem_append_right _ (List.mem_singleton.mpr rfl)
      refine ⟨first, armings_keep_the_rest (rows := rest) joined fun armed isArmed => ?_, outlined⟩
      cases replaces : armed.replaces first with
      | false => rfl
      | true =>
        simp only [Queued.replaces, Bool.and_eq_true, beq_iff_eq] at replaces
        exact absurd ⟨armed, isArmed, named armed (List.mem_cons_of_mem _ isArmed)
          (replaces.1.1.2.trans outlined.name)⟩ later

/-- A move that arms the outline's follow-on queues it for its own record. -/
theorem arming_queues_the_follow_on {world : World} {move : Attempt} {view : MoveSlot → Row}
    (allowed : allowedView world move = some view)
    (arms : move.action.arms everyPath outline = true) :
    ∃ queued ∈ (tryMove world move).pending,
      queued.IsOutlined everyPath outline move.action.recordType move.target := by
  unfold Action.arms at arms
  simp only [Bool.and_eq_true, List.any_eq_true, List.all_eq_true] at arms
  obtain ⟨⟨followOn, isDeclared, isTheOne⟩, every⟩ := arms
  simp only [beq_iff_eq] at isTheOne
  simp only [tryMove, allowed]
  refine an_outlined_row_stands ⟨_, List.mem_map.mpr ⟨followOn, isDeclared, rfl⟩, ⟨isTheOne.1, rfl, rfl, ?_⟩⟩ ?_
  · rw [arming_keeps_the_ends]
    exact isTheOne.2
  · intro armed isArmed sameName
    obtain ⟨other, isOther, isArm⟩ := List.mem_map.mp isArmed
    subst isArm
    have endsThere := every other isOther
    have named : other.name = outline.followOn := sameName
    simp only [named, bne_self_eq_false, Bool.false_or] at endsThere
    refine ⟨named, rfl, rfl, ?_⟩
    rw [arming_keeps_the_ends]
    exact endsThere

/-! ## What the questions give -/

/-- Everything a liveness rule's valid questions give, one field per kind of question. -/
structure LivenessAnswers (everyPath : Bool) (app : App) (recordType : String)
    (whenever eventually : Expr OneRecord .bool) (outline : LeadsToOutline) : Prop where
  arrivals : ∀ name ∈ outline.arrivals, ∃ action, app.actionNamed name = some action ∧
    action.recordType = recordType ∧ action.startsOnExisting = true ∧
    (endingArrives eventually whenever action).Valid
  stays : ∀ action ∈ actionsOn app recordType, action.startsOnExisting = true →
    (staysWaitingOrArrives whenever eventually action).Valid
  rearming : ∀ action ∈ actionsOn app recordType, action.startsOnExisting = true →
    action.rearms outline = true → (rearmingArrives whenever eventually action).Valid
  cannotStart : ∀ action ∈ actionsOn app recordType, action.arms everyPath outline = false →
    (cannotStartWaiting whenever eventually action).Valid

/-- The questions for an outline are exactly what `LivenessAnswers` asks for. -/
theorem answers_from_the_questions {questions : List Question}
    (translated : livenessQuestions everyPath app recordType whenever eventually outline = some questions)
    (valid : ∀ question ∈ questions, question.Valid) :
    LivenessAnswers everyPath app recordType whenever eventually outline := by
  unfold livenessQuestions at translated
  split at translated
  · rename_i real
    simp only [Option.some.injEq] at translated
    subst translated
    refine ⟨?_, ?_, ?_, ?_⟩
    · intro name isListed
      have isReal := List.all_eq_true.mp real name isListed
      cases named : app.actionNamed name with
      | none => simp [named] at isReal
      | some action =>
        simp only [named, Option.any_some, Bool.and_eq_true, beq_iff_eq] at isReal
        refine ⟨action, rfl, isReal.1, isReal.2, valid _ (List.mem_append_left _ ?_)⟩
        exact List.mem_map.mpr
          ⟨action, List.mem_filterMap.mpr ⟨name, isListed, named⟩, rfl⟩
    · intro action isAsked onExisting
      refine valid _ (List.mem_append_right _ (List.mem_flatMap.mpr ⟨action, isAsked, ?_⟩))
      simp [livenessQuestionsOf, onExisting]
    · intro action isAsked onExisting rearms
      refine valid _ (List.mem_append_right _ (List.mem_flatMap.mpr ⟨action, isAsked, ?_⟩))
      simp [livenessQuestionsOf, onExisting, rearms]
    · intro action isAsked armsNothing
      refine valid _ (List.mem_append_right _ (List.mem_flatMap.mpr ⟨action, isAsked, ?_⟩))
      simp [livenessQuestionsOf, armsNothing]
  · simp at translated

/-- The step on a waiting record runs one of the ending actions: the record arrives. -/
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
  obtain ⟨starts, goes, reached⟩ := ending_action_arrives arrives startsHere row input context
    waitingNow
  have sameRecords := taking_a_follow_on_keeps_the_records world next
  have allowed : allowedView (takeFollowOn world next) ⟨action, id, input, context⟩ =
      some (moveView row input context) := by
    simp only [allowedView, sameRecords, onType, stored, starts, goes, ite_true]
  refine ⟨applyEffects action.effects (moveView row input context) row, ?_, reached⟩
  simp only [step, attempted, tryMove, allowed, sameRecords, onType]
  exact writing_a_row_reads_back _ _ _ _

/-- A delivery that runs an action on the record that armed the follow-on: what that means for a row. -/
theorem delivery_runs_on_the_sender {queued : Queued} {name : String} (answer : Row)
    (delivered : queued.kind.deliveredOnOwn = some name) :
    ∃ input, queued.delivery answer = some (name, queued.sender, input) := by
  unfold Queued.delivery
  cases kind : queued.kind with
  | timer fires dueAt =>
    rw [kind] at delivered
    simp only [FollowOnKind.deliveredOnOwn, Option.some.injEq] at delivered
    exact ⟨queued.input, by rw [delivered]⟩
  | intent action =>
    rw [kind] at delivered
    simp only [FollowOnKind.deliveredOnOwn, Option.some.injEq] at delivered
    exact ⟨queued.input, by rw [delivered]⟩
  | message action to paths =>
    rw [kind] at delivered
    simp [FollowOnKind.deliveredOnOwn] at delivered
  | call paths =>
    rw [kind] at delivered
    simp only [FollowOnKind.deliveredOnOwn] at delivered
    exact ⟨answer, by simp [delivered]⟩

/-- A step that ends the outline's follow-on on a waiting record makes that record arrive, whichever way
it ended. `allowedEnd` says a give-up is one of the ends asked about, or that this step is not one. -/
theorem ending_the_follow_on_arrives
    (answers : LivenessAnswers everyPath app recordType whenever eventually outline)
    {world : World} {next : Step} {queued : Queued} {id : Nat} {row : Row}
    (allowedEnd : everyPath = true ∨
      ∀ position outcome answer context, next ≠ .giveUp position outcome answer context)
    (ended : Ends world next queued) (outlined : queued.IsOutlined everyPath outline recordType id)
    (stored : world.records recordType id = some row)
    (waitingNow : isWaiting whenever eventually row = true) :
    ∃ later, (step app world next).records recordType id = some later ∧
      eventually.eval (oneRecordView later) = true := by
  have ends := outlined.ends
  simp only [FollowOnKind.endsIn, Bool.and_eq_true] at ends
  obtain ⟨deliveryArrives, pathsArrive⟩ := ends
  cases next with
  | idle => exact ended.elim
  | call name target input context => exact ended.elim
  | deliver position answer context =>
    obtain ⟨here, due⟩ := ended
    cases delivered : queued.kind.deliveredOnOwn with
    | none => simp [delivered] at deliveryArrives
    | some name =>
      simp only [delivered, Option.any_some, List.contains_iff_mem] at deliveryArrives
      obtain ⟨action, named, onType, onExisting, arrives⟩ := answers.arrivals name deliveryArrives
      obtain ⟨input, runs⟩ := delivery_runs_on_the_sender answer delivered
      have attempted : attemptOf app world (.deliver position answer context) =
          some ⟨action, id, input, context⟩ := by
        simp only [attemptOf, here, due, ite_true, runs, named, outlined.sender]
      exact ending_action_writes_arrival attempted onType onExisting arrives stored waitingNow
  | giveUp position outcome answer context =>
    obtain ⟨here, due⟩ := ended
    have isEveryPath : everyPath = true := by
      rcases allowedEnd with isEvery | notGiveUp
      · exact isEvery
      · exact absurd rfl (notGiveUp position outcome answer context)
    subst isEveryPath
    simp only [Bool.not_true, Bool.false_or, List.all_eq_true, List.mem_cons, List.not_mem_nil,
      or_false, forall_eq_or_imp, forall_eq] at pathsArrive
    have pathArrives : (queued.kind.pathOn outcome).any outline.arrivals.contains = true := by
      cases outcome with
      | failed => exact pathsArrive.1
      | unknown => exact pathsArrive.2.1
      | refused => exact pathsArrive.2.2
    cases path : queued.kind.pathOn outcome with
    | none => simp [path] at pathArrives
    | some name =>
      simp only [path, Option.any_some, List.contains_iff_mem] at pathArrives
      obtain ⟨action, named, onType, onExisting, arrives⟩ := answers.arrivals name pathArrives
      have attempted : attemptOf app world (.giveUp position outcome answer context) =
          some ⟨action, id, answer, context⟩ := by
        simp only [attemptOf, here, due, ite_true, path, named, outlined.sender]
      exact ending_action_writes_arrival attempted onType onExisting arrives stored waitingNow

/-- A move on a waiting record that replaces its row of the outline makes that record arrive. -/
theorem replacing_the_follow_on_arrives
    (answers : LivenessAnswers everyPath app recordType whenever eventually outline)
    {world : World} {next : Step} {queued : Queued} {id : Nat} {row : Row}
    (replaced : Replaces app world next queued)
    (outlined : queued.IsOutlined everyPath outline recordType id)
    (stored : world.records recordType id = some row)
    (waitingNow : isWaiting whenever eventually row = true) :
    ∃ later, (step app world next).records recordType id = some later ∧
      eventually.eval (oneRecordView later) = true := by
  obtain ⟨move, view, attempted, allowed, armed, isArmed, replaces⟩ := replaced
  obtain ⟨followOn, isDeclared, isArm⟩ := List.mem_map.mp isArmed
  subst isArm
  simp only [Queued.replaces, Bool.and_eq_true, beq_iff_eq] at replaces
  obtain ⟨⟨⟨⟨timer, _⟩, sameName⟩, sameType⟩, sameSender⟩ := replaces
  rw [arming_keeps_what_is_a_timer] at timer
  have onType : move.action.recordType = recordType := sameType.trans outlined.senderType
  have onTarget : move.target = id := sameSender.trans outlined.sender
  have rearms : move.action.rearms outline = true := by
    refine List.any_eq_true.mpr ⟨followOn, isDeclared, ?_⟩
    simp only [Bool.and_eq_true, beq_iff_eq]
    exact ⟨timer, sameName.trans outlined.name⟩
  subst onType
  subst onTarget
  have sameRecords := taking_a_follow_on_keeps_the_records world next
  have allowedHere : allowedView world move = some view := by
    rw [← allowed_view_reads_only_the_records sameRecords]
    exact allowed
  obtain ⟨before, starts, isView, goes⟩ := allowed_view_is_the_moves_view allowedHere
  subst isView
  rw [stored] at starts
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
    have reached := move_arrives_when_it_rearms
      (answers.rearming _ (attempted_action_is_asked_about attempted rfl) onExisting rearms)
      startsHere move.input move.context starts goes waitingNow
    refine ⟨_, ?_, reached⟩
    simp only [step, attempted, tryMove, allowed, sameRecords]
    exact writing_a_row_reads_back _ _ _ _

/-- A waiting record, one step on: still waiting, or arrived. -/
theorem waiting_record_one_step_on
    (answers : LivenessAnswers everyPath app recordType whenever eventually outline)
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
      obtain ⟨before, starts, isView, goes⟩ := allowed_view_is_the_moves_view allowed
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
          move.input move.context starts goes waitingNow⟩
        rw [written, sameType]
        exact writing_a_row_reads_back _ _ _ _
    · exact ⟨row, by rw [written, writing_a_row_leaves_the_others _ _ _ _ _ _ here]; exact stored,
        Or.inl waitingNow⟩

/-- One step keeps the fact that every waiting record has the outline's follow-on queued. -/
theorem waiting_records_stay_armed
    (answers : LivenessAnswers everyPath app recordType whenever eventually outline)
    (world : World) (next : Step)
    (allowedEnd : everyPath = true ∨
      ∀ position outcome answer context, next ≠ .giveUp position outcome answer context)
    (armed : ∀ id row, world.records recordType id = some row →
      isWaiting whenever eventually row = true →
      ∃ queued ∈ world.pending, queued.IsOutlined everyPath outline recordType id)
    (id : Nat) (row : Row)
    (stored : (step app world next).records recordType id = some row)
    (waitingNow : isWaiting whenever eventually row = true) :
    ∃ queued ∈ (step app world next).pending, queued.IsOutlined everyPath outline recordType id := by
  by_cases wasWaiting : ∃ earlier, world.records recordType id = some earlier ∧
      isWaiting whenever eventually earlier = true
  · obtain ⟨earlier, storedEarlier, waitingEarlier⟩ := wasWaiting
    obtain ⟨queued, isQueued, outlined⟩ := armed id earlier storedEarlier waitingEarlier
    have noArrival : ∀ later, (step app world next).records recordType id = some later →
        eventually.eval (oneRecordView later) = true → False := by
      intro later storedLater arrived
      rw [stored] at storedLater
      simp only [Option.some.injEq] at storedLater
      subst storedLater
      simp [isWaiting, arrived] at waitingNow
    refine ⟨queued, steps_keep_what_they_do_not_end isQueued (fun ended => ?_) (fun replaced => ?_), outlined⟩
    · obtain ⟨later, storedLater, arrived⟩ := ending_the_follow_on_arrives answers allowedEnd ended
        outlined storedEarlier waitingEarlier
      exact noArrival later storedLater arrived
    · obtain ⟨later, storedLater, arrived⟩ := replacing_the_follow_on_arrives answers replaced
        outlined storedEarlier waitingEarlier
      exact noArrival later storedLater arrived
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
        cases arms : move.action.arms everyPath outline with
        | true =>
          have stillAllowed : allowedView (takeFollowOn world next) move = some view := by
            rw [allowed_view_reads_only_the_records sameRecords, allowed]
          obtain ⟨queued, isQueued, outlined⟩ := arming_queues_the_follow_on stillAllowed arms
          refine ⟨queued, ?_, sameType ▸ outlined⟩
          simp only [step, attempted]
          exact List.mem_append_left _ isQueued
        | false =>
          obtain ⟨before, starts, isView, goes⟩ := allowed_view_is_the_moves_view allowed
          subst isView
          have notStarted := move_cannot_start_waiting
            (answers.cannotStart _ (attempted_action_is_asked_about attempted sameType) arms)
            move.input move.context starts goes fun storedIsBefore => by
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
    (answers : LivenessAnswers everyPath app recordType whenever eventually outline)
    (run : Nat → Step)
    (allowedEnds : everyPath = true ∨ NothingGivesUp run) (n id : Nat) (row : Row)
    (stored : (worldAt app run n).records recordType id = some row)
    (waitingNow : isWaiting whenever eventually row = true) :
    ∃ queued ∈ (worldAt app run n).pending, queued.IsOutlined everyPath outline recordType id := by
  induction n generalizing id row with
  | zero => simp [worldAt, World.empty] at stored
  | succ n ih =>
    exact waiting_records_stay_armed answers (worldAt app run n) (run n)
      (allowedEnds.imp (fun isEvery => isEvery) fun none => none n) ih id row stored waitingNow

/-- What the questions give: on every run on which everything queued ends, whenever the trigger holds of a
record, what it leads to holds of that record at that point or later. -/
theorem each_record_arrives
    (answers : LivenessAnswers everyPath app recordType whenever eventually outline)
    (run : Nat → Step) (everythingEnds : EverythingQueuedEnds app run)
    (allowedEnds : everyPath = true ∨ NothingGivesUp run) (n id : Nat) (row : Row)
    (stored : (worldAt app run n).records recordType id = some row)
    (triggered : whenever.eval (oneRecordView row) = true) :
    ∃ m, n ≤ m ∧ ∃ later, (worldAt app run m).records recordType id = some later ∧
      eventually.eval (oneRecordView later) = true := by
  cases arrivedNow : eventually.eval (oneRecordView row) with
  | true => exact ⟨n, Nat.le_refl n, row, stored, arrivedNow⟩
  | false =>
    have waitingNow : isWaiting whenever eventually row = true := by
      simp [isWaiting, triggered, arrivedNow]
    obtain ⟨queued, isQueued, outlined⟩ :=
      waiting_record_has_its_follow_on answers run allowedEnds n id row stored waitingNow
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
    · rcases ended with ended | replaced
      · obtain ⟨reached, storedReached, arrived⟩ := ending_the_follow_on_arrives answers
          (allowedEnds.imp (fun isEvery => isEvery) fun none => none endsAt) ended outlined storedCurrent waitingCurrent
        exact ⟨endsAt + 1, by omega, reached, storedReached, arrived⟩
      · obtain ⟨reached, storedReached, arrived⟩ := replacing_the_follow_on_arrives answers replaced
          outlined storedCurrent waitingCurrent
        exact ⟨endsAt + 1, by omega, reached, storedReached, arrived⟩

/-- The rule, from what its questions give: the record that started waiting is the one that arrives. -/
theorem leads_to_from_the_questions {questions : List Question} {first second : TablesExpr}
    (translated : livenessRuleQuestions everyPath app outline first second = some questions)
    (valid : ∀ question ∈ questions, question.Valid) (run : Nat → Step)
    (everythingEnds : EverythingQueuedEnds app run)
    (allowedEnds : everyPath = true ∨ NothingGivesUp run) : LeadsToOn app run first second := by
  match first, second, translated with
  | .someRecord recordType whenever, .someRecord otherType eventually, translated =>
    simp only [livenessRuleQuestions] at translated
    split at translated
    · rename_i sameType
      have sameType : recordType = otherType := beq_iff_eq.mp sameType
      subst sameType
      have answers := answers_from_the_questions translated valid
      rintro n ⟨id, row, stored, triggered⟩
      obtain ⟨m, atLeast, later, storedLater, arrived⟩ :=
        each_record_arrives answers run everythingEnds allowedEnds n id row stored triggered
      exact ⟨m, atLeast, id, later, storedLater, arrived⟩
    · simp at translated

/-- A liveness rule's questions being valid means: on every run on which everything queued ends, from any
state where the trigger holds, what it leads to holds at that point or later. -/
theorem liveness_rule_holds {questions : List Question} {first second : TablesExpr}
    {given : Option LeadsToOutline}
    (translated : livenessRuleQuestions true app outline first second = some questions)
    (valid : ∀ question ∈ questions, question.Valid) :
    Rule.HoldsOnEveryRun app (.liveness first second given) :=
  fun run everythingEnds =>
    leads_to_from_the_questions translated valid run everythingEnds (Or.inl rfl)

/-- The questions asked of delivery alone, being valid, mean the same on every run on which nothing gives
up. This is all a rule resting on a timer can get: `Rule.HoldsWhileNothingGivesUp`. -/
theorem liveness_rule_holds_while_nothing_gives_up {questions : List Question}
    {first second : TablesExpr} {given : Option LeadsToOutline}
    (translated : livenessRuleQuestions false app outline first second = some questions)
    (valid : ∀ question ∈ questions, question.Valid) :
    Rule.HoldsWhileNothingGivesUp app (.liveness first second given) :=
  fun run everythingEnds nothingGivesUp =>
    leads_to_from_the_questions translated valid run everythingEnds (Or.inr nothingGivesUp)

end Translation
