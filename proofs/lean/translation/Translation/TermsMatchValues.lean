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
    (guardPasses : action.guard.eval (moveView before input context) = true) :
    SeenThroughQuestion action before other input context := by
  have rowIsBefore : rowOf (recordBefore action) (assignmentFor before other input context) = before := by
    funext field
    unfold startingRow at starts
    unfold recordBefore
    split at starts <;> simp_all [rowOf, initialRecord, movedRecord, Term.eval, assignmentFor]
    all_goals (try split at starts)
    all_goals (simp_all [rowOf, movedRecord, Term.eval, assignmentFor])
  have guardOverTerms :
      (action.guard.toTerm (moveReads (recordBefore action))).eval
        (assignmentFor before other input context) = true := by
    rw [term_of_expression_means_the_expression, move_reads_mean_the_move_view, rowIsBefore]
    exact guardPasses
  refine ⟨rowIsBefore, ?_⟩
  unfold moveAllowed
  simp only
  unfold startingRow at starts
  split
  · exact guardOverTerms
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
        simp only [Term.eval, status_test_means_contains, guardOverTerms, Bool.and_true]
        exact inStatuses
      · simp at starts

end Translation
