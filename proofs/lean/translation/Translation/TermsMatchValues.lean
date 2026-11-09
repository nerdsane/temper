import Translation.Questions

/-!
# The step over terms agrees with the step over values

This is the heart of the proof. Whatever values a question's variables take, its terms evaluate to
what the IR's meaning computes on those values. Everything after this file is induction over runs.
-/

namespace Translation

/-- The row these terms stand for under an assignment. -/
def rowOf (record : RowTerms) (values : Assignment) : Row :=
  fun field => (record field).eval values

/-- Translating an expression and evaluating the term is the same as evaluating the expression
on the values of its reads. -/
theorem term_of_expression_means_the_expression {Slot : Type} (reads : Slot → RowTerms)
    (values : Assignment) {t : ValueType} (expression : Expr Slot t) :
    (expression.toTerm reads).eval values =
      expression.eval fun slot => rowOf (reads slot) values := by
  induction expression with
  | literal value => rfl
  | read slot field => rfl
  | equal a b iha ihb => simp only [Expr.toTerm, Term.eval, Expr.eval, iha, ihb]
  | lessThan a b iha ihb => simp only [Expr.toTerm, Term.eval, Expr.eval, iha, ihb]
  | atMost a b iha ihb =>
    simp only [Expr.toTerm, Term.eval, Expr.eval, iha, ihb]
    by_cases h : (a.eval fun slot => rowOf (reads slot) values) ≤
        (b.eval fun slot => rowOf (reads slot) values)
    · have : ¬ (b.eval fun slot => rowOf (reads slot) values) <
          (a.eval fun slot => rowOf (reads slot) values) := Int.not_lt.mpr h
      simp [h, this]
    · have : (b.eval fun slot => rowOf (reads slot) values) <
          (a.eval fun slot => rowOf (reads slot) values) := Int.not_le.mp h
      simp [h, this]
  | plus a b iha ihb => simp only [Expr.toTerm, Term.eval, Expr.eval, iha, ihb]
  | minus a b iha ihb => simp only [Expr.toTerm, Term.eval, Expr.eval, iha, ihb]
  | minusCount a b iha ihb => simp only [Expr.toTerm, Term.eval, Expr.eval, iha, ihb]
  | and a b iha ihb => simp only [Expr.toTerm, Term.eval, Expr.eval, iha, ihb]
  | or a b iha ihb => simp only [Expr.toTerm, Term.eval, Expr.eval, iha, ihb]
  | not a iha => simp only [Expr.toTerm, Term.eval, Expr.eval, iha]
  | ifThenElse condition a b ihc iha ihb =>
    simp only [Expr.toTerm, Term.eval, Expr.eval, ihc, iha, ihb]

/-- A move's reads, as terms, stand for the move's view. -/
theorem move_reads_mean_the_move_view (record : RowTerms) (values : Assignment) :
    (fun slot => rowOf (moveReads record slot) values) =
      moveView (rowOf record values) (values .input) (values .context) := by
  funext slot
  cases slot <;> rfl

/-- The step over terms gives the row the step over values gives. -/
theorem terms_after_mean_the_row_after (action : Action) (record : RowTerms) (values : Assignment) :
    rowOf (termsAfter action record) values =
      applyEffects action.effects
        (moveView (rowOf record values) (values .input) (values .context))
        (rowOf record values) := by
  funext field
  show (termsAfter action record field).eval values = _
  unfold termsAfter applyEffects
  cases effectOn action.effects field with
  | some value =>
    simp only
    rw [term_of_expression_means_the_expression, move_reads_mean_the_move_view]
  | none => rfl

/-- Whether an expression stops, over terms, is whether it stops on the values of its reads. -/
theorem stops_term_means_it_stops {Slot : Type} (reads : Slot → RowTerms) (values : Assignment)
    {t : ValueType} (expression : Expr Slot t) :
    (expression.stopsTerm reads).eval values =
      expression.stops fun slot => rowOf (reads slot) values := by
  induction expression with
  | literal value => rfl
  | read slot field => rfl
  | equal a b iha ihb => simp only [Expr.stopsTerm, Term.eval, Expr.stops, iha, ihb]
  | lessThan a b iha ihb => simp only [Expr.stopsTerm, Term.eval, Expr.stops, iha, ihb]
  | atMost a b iha ihb => simp only [Expr.stopsTerm, Term.eval, Expr.stops, iha, ihb]
  | plus a b iha ihb => simp only [Expr.stopsTerm, Term.eval, Expr.stops, iha, ihb]
  | minus a b iha ihb => simp only [Expr.stopsTerm, Term.eval, Expr.stops, iha, ihb]
  | minusCount a b iha ihb =>
    simp only [Expr.stopsTerm, Term.eval, Expr.stops, iha, ihb,
      term_of_expression_means_the_expression]
  | and a b iha ihb =>
    simp only [Expr.stopsTerm, Term.eval, Expr.stops, iha, ihb,
      term_of_expression_means_the_expression]
  | or a b iha ihb =>
    simp only [Expr.stopsTerm, Term.eval, Expr.stops, iha, ihb,
      term_of_expression_means_the_expression]
  | not a iha => simp only [Expr.stopsTerm, Expr.stops, iha]
  | ifThenElse condition a b ihc iha ihb =>
    simp only [Expr.stopsTerm, Term.eval, Expr.stops, ihc, iha, ihb,
      term_of_expression_means_the_expression]

/-- At least one holds, over terms, is at least one holds on the values. -/
theorem any_holds_means_any (questions : List Question) (values : Assignment) :
    (anyHolds questions).eval values = questions.any fun question => question.eval values := by
  induction questions with
  | nil => rfl
  | cons question rest ih => simp only [anyHolds, Term.eval, List.any_cons, ih]

/-- Whether effects stop, over terms, is whether they stop on the values of their reads. -/
theorem effects_stop_term_means_they_stop (effects : List Effect) (reads : MoveSlot → RowTerms)
    (values : Assignment) :
    (effectsStopTerm effects reads).eval values =
      effectsStop effects fun slot => rowOf (reads slot) values := by
  induction effects with
  | nil => rfl
  | cons effect rest ih =>
    simp only [effectsStopTerm, effectsStop, anyHolds, List.map_cons, List.any_cons, Term.eval,
      stops_term_means_it_stops] at ih ⊢
    rw [ih]

/-- Whether a follow-on's values stop, over terms, is whether they stop on the row they stand for. -/
theorem follow_on_stops_term_means_it_stops (followOn : FollowOn) (record after : RowTerms)
    (values : Assignment) :
    (followOn.stopsTerm record after).eval values =
      followOn.stops (moveView (rowOf record values) (values .input) (values .context))
        (rowOf after values) := by
  unfold FollowOn.stopsTerm FollowOn.stops
  simp only [Term.eval, effects_stop_term_means_they_stop, move_reads_mean_the_move_view]
  cases followOn.kind with
  | timer fires wait =>
    simp only [stops_term_means_it_stops, move_reads_mean_the_move_view]
    rfl
  | intent action => rfl
  | message action to paths =>
    simp only [stops_term_means_it_stops, move_reads_mean_the_move_view]
  | call request paths =>
    simp only [stops_term_means_it_stops, move_reads_mean_the_move_view]

/-- Whether a move stops, over terms, is whether it stops on the values its question stands for. -/
theorem move_stops_means_it_stops (action : Action) (values : Assignment) :
    (moveStops action).eval values =
      action.stops (moveView (rowOf (recordBefore action) values) (values .input) (values .context)) := by
  have followOns : (anyHolds (action.followOns.map fun followOn =>
      followOn.stopsTerm (recordBefore action) (termsAfter action (recordBefore action)))).eval values =
      action.followOns.any fun followOn =>
        followOn.stops (moveView (rowOf (recordBefore action) values) (values .input) (values .context))
          (applyEffects action.effects
            (moveView (rowOf (recordBefore action) values) (values .input) (values .context))
            (rowOf (recordBefore action) values)) := by
    rw [any_holds_means_any, List.any_map]
    congr 1
    funext followOn
    simp only [Function.comp, follow_on_stops_term_means_it_stops, terms_after_mean_the_row_after]
  unfold moveStops Action.stops
  simp only [Term.eval, stops_term_means_it_stops, effects_stop_term_means_they_stop,
    move_reads_mean_the_move_view, followOns]
  rfl

/-- Going through, over terms, is going through on the values its question stands for. -/
theorem move_goes_through_means_it_goes_through (action : Action) (values : Assignment) :
    (moveGoesThrough action).eval values =
      action.goesThrough
        (moveView (rowOf (recordBefore action) values) (values .input) (values .context)) := by
  unfold moveGoesThrough Action.goesThrough
  simp only [Term.eval, move_stops_means_it_stops, term_of_expression_means_the_expression,
    move_reads_mean_the_move_view]

/-- A fact over terms means the fact over the row they stand for. -/
theorem fact_about_means_the_fact (record : RowTerms) (fact : Expr OneRecord .bool)
    (values : Assignment) :
    (factAbout record fact).eval values = fact.eval (oneRecordView (rowOf record values)) := by
  have sameView : (fun slot => rowOf ((fun .record => record : OneRecord → RowTerms) slot) values) =
      oneRecordView (rowOf record values) := by
    funext slot
    cases slot
    rfl
  unfold factAbout
  rw [term_of_expression_means_the_expression, sameView]

/-- A pair over terms means the rule over the rows they stand for. -/
theorem pair_means_the_rule (left right : RowTerms) (holds : Expr TwoRecords .bool)
    (values : Assignment) :
    (holds.toTerm (pairReads left right)).eval values =
      holds.eval (twoRecordsView (rowOf left values) (rowOf right values)) := by
  have sameView : (fun slot => rowOf (pairReads left right slot) values) =
      twoRecordsView (rowOf left values) (rowOf right values) := by
    funext slot
    cases slot <;> rfl
  rw [term_of_expression_means_the_expression, sameView]

/-- Before and after, over terms, mean the step rule over their rows. -/
theorem before_after_means_the_rule (before after : RowTerms) (holds : Expr BeforeAndAfter .bool)
    (values : Assignment) :
    (holds.toTerm (beforeAndAfterReads before after)).eval values =
      holds.eval (beforeAndAfterView (rowOf before values) (rowOf after values)) := by
  have sameView : (fun slot => rowOf (beforeAndAfterReads before after slot) values) =
      beforeAndAfterView (rowOf before values) (rowOf after values) := by
    funext slot
    cases slot <;> rfl
  rw [term_of_expression_means_the_expression, sameView]

/-- The status test over terms is the status test over values. -/
theorem status_test_means_contains (statuses : List String) (values : Assignment) :
    (statusIsOneOf statuses).eval values = statuses.contains (values .moved statusField) := by
  induction statuses with
  | nil => rfl
  | cons status rest ih =>
    simp only [statusIsOneOf, Term.eval, ih, List.contains_cons]
    by_cases h : values .moved statusField = status
    · simp [h]
    · simp [h]

/-- The values of a question's variables that describe one concrete move. -/
def assignmentFor (moved other input context : Row) : Assignment
  | .moved => moved
  | .other => other
  | .input => input
  | .context => context

/-- A concrete move, with the record it reads and what is stored, seen through a question. -/
structure SeenThroughQuestion (action : Action) (before other input context : Row) : Prop where
  before_is_right : rowOf (recordBefore action) (assignmentFor before other input context) = before
  allowed : (moveAllowed action).eval (assignmentFor before other input context) = true

/-- If the step over values allows a move, its question's hypothesis is met on the same values. -/
theorem allowed_move_meets_the_question (action : Action) (stored : Option Row)
    (before other input context : Row)
    (starts : startingRow action stored = some before)
    (goes : action.goesThrough (moveView before input context) = true) :
    SeenThroughQuestion action before other input context := by
  have rowIsBefore : rowOf (recordBefore action) (assignmentFor before other input context) = before := by
    funext field
    unfold startingRow at starts
    unfold recordBefore
    split at starts <;> simp_all [rowOf, initialRecord, movedRecord, Term.eval, assignmentFor]
    all_goals (try split at starts)
    all_goals (simp_all [rowOf, movedRecord, Term.eval, assignmentFor])
  have goesOverTerms :
      (moveGoesThrough action).eval (assignmentFor before other input context) = true := by
    rw [move_goes_through_means_it_goes_through, rowIsBefore]
    exact goes
  refine ⟨rowIsBefore, ?_⟩
  unfold moveAllowed
  unfold startingRow at starts
  split
  · exact goesOverTerms
  · rename_i statuses startsHere
    simp only [startsHere] at starts
    cases stored with
    | none => simp at starts
    | some row =>
      simp only at starts
      split at starts
      · rename_i inStatuses
        simp only [Option.some.injEq] at starts
        subst starts
        simp only [Term.eval, status_test_means_contains, goesOverTerms, Bool.and_true]
        exact inStatuses
      · simp at starts

end Translation
