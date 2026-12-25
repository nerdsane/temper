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

/-- Translating an expression and evaluating the term under a bound environment agrees with `Expr.eval`,
whenever every slot read ignores the bound environment. -/
theorem term_of_expression_means_the_expression_bound {Slot : Type}
    (values : Assignment) {t : ValueType} (expression : Expr Slot t) :
    ∀ (reads : Slot → RowTerms) (benv : BoundEnv),
      (∀ slot field, (reads slot field).evalBound values benv = (reads slot field).eval values) →
      (expression.toTerm reads).evalBound values benv =
        @Expr.eval _ ⟨benv⟩ (fun slot => rowOf (reads slot) values) _ expression := by
  induction expression with
  | literal value => intro _ _ _; rfl
  | read slot field => intro reads benv hcl; exact hcl slot field
  | equal a b iha ihb =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval, iha reads benv hcl, ihb reads benv hcl]
  | lessThan a b iha ihb =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval, iha reads benv hcl, ihb reads benv hcl]
  | atMost a b iha ihb =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval, iha reads benv hcl, ihb reads benv hcl]
    by_cases h : (@Expr.eval _ ⟨benv⟩ (fun slot => rowOf (reads slot) values) _ a) ≤
        (@Expr.eval _ ⟨benv⟩ (fun slot => rowOf (reads slot) values) _ b)
    · have : ¬ (@Expr.eval _ ⟨benv⟩ (fun slot => rowOf (reads slot) values) _ b) <
          (@Expr.eval _ ⟨benv⟩ (fun slot => rowOf (reads slot) values) _ a) := Int.not_lt.mpr h
      simp [h, this]
    · have : (@Expr.eval _ ⟨benv⟩ (fun slot => rowOf (reads slot) values) _ b) <
          (@Expr.eval _ ⟨benv⟩ (fun slot => rowOf (reads slot) values) _ a) := Int.not_le.mp h
      simp [h, this]
  | plus a b iha ihb =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval, iha reads benv hcl, ihb reads benv hcl]
  | minus a b iha ihb =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval, iha reads benv hcl, ihb reads benv hcl]
  | minusCount a b iha ihb =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval, iha reads benv hcl, ihb reads benv hcl]
  | and a b iha ihb =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval, iha reads benv hcl, ihb reads benv hcl]
  | or a b iha ihb =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval, iha reads benv hcl, ihb reads benv hcl]
  | not a iha =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval, iha reads benv hcl]
  | ifThenElse condition a b ihc iha ihb =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval,
      ihc reads benv hcl, iha reads benv hcl, ihb reads benv hcl]
  | times a b iha ihb =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval, iha reads benv hcl, ihb reads benv hcl]
  | bound _ _ => intro _ _ _; rfl
  | emptySet _ => intro _ _ _; rfl
  | setContains s x ihs ihx =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval, ihs reads benv hcl, ihx reads benv hcl]
  | setInsert s x ihs ihx =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval, ihs reads benv hcl, ihx reads benv hcl]
  | setRemove s x ihs ihx =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval, ihs reads benv hcl, ihx reads benv hcl]
  | setFilter s name pred ihs ihp =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval, ihs reads benv hcl]
    congr 1; funext x
    have hcl' : ∀ slot field,
        (Term.closed (reads slot field)).evalBound values (benv.set name _ x) =
          (Term.closed (reads slot field)).eval values := fun slot field =>
      Term.evalBound_empty values (reads slot field)
    have hrow : (fun slot => rowOf (fun field => Term.closed (reads slot field)) values) =
        (fun slot => rowOf (reads slot) values) := by
      funext slot field; rfl
    rw [ihp (fun slot field => .closed (reads slot field)) (benv.set name _ x) hcl', hrow]
  | emptyMap _ _ => intro _ _ _; rfl
  | mapGet m x ihm ihx =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval, ihm reads benv hcl, ihx reads benv hcl]
  | mapPut m x v ihm ihx ihv =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval,
      ihm reads benv hcl, ihx reads benv hcl, ihv reads benv hcl]
  | forAll s name body ihs ihb =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval, ihs reads benv hcl]
    congr 1; funext x
    have hcl' : ∀ slot field,
        (Term.closed (reads slot field)).evalBound values (benv.set name _ x) =
          (Term.closed (reads slot field)).eval values := fun slot field =>
      Term.evalBound_empty values (reads slot field)
    have hrow : (fun slot => rowOf (fun field => Term.closed (reads slot field)) values) =
        (fun slot => rowOf (reads slot) values) := by
      funext slot field; rfl
    rw [ihb (fun slot field => .closed (reads slot field)) (benv.set name _ x) hcl', hrow]
  | exists_ s name body ihs ihb =>
    intro reads benv hcl
    simp only [Expr.toTerm, Term.evalBound, Expr.eval, ihs reads benv hcl]
    congr 1; funext x
    have hcl' : ∀ slot field,
        (Term.closed (reads slot field)).evalBound values (benv.set name _ x) =
          (Term.closed (reads slot field)).eval values := fun slot field =>
      Term.evalBound_empty values (reads slot field)
    have hrow : (fun slot => rowOf (fun field => Term.closed (reads slot field)) values) =
        (fun slot => rowOf (reads slot) values) := by
      funext slot field; rfl
    rw [ihb (fun slot field => .closed (reads slot field)) (benv.set name _ x) hcl', hrow]

/-- Translating an expression and evaluating the term is the same as evaluating the expression
on the values of its reads. -/
theorem term_of_expression_means_the_expression {Slot : Type} (reads : Slot → RowTerms)
    (values : Assignment) {t : ValueType} (expression : Expr Slot t) :
    (expression.toTerm reads).eval values =
      expression.eval fun slot => rowOf (reads slot) values := by
  rw [← Term.evalBound_empty]
  exact term_of_expression_means_the_expression_bound values expression reads BoundEnv.empty
    (fun slot field => Term.evalBound_empty values (reads slot field))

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

private theorem eval_disj_opt (values : Assignment) (benv : BoundEnv) (a b : Question) :
    (disjOpt a b).evalBound values benv = (a.evalBound values benv || b.evalBound values benv) := by
  unfold disjOpt
  split <;> simp [Term.evalBound]

private theorem eval_disj_opt_eval (values : Assignment) (a b : Question) :
    (disjOpt a b).eval values = (a.eval values || b.eval values) := by
  rw [← Term.evalBound_empty, ← Term.evalBound_empty, ← Term.evalBound_empty]
  exact eval_disj_opt values BoundEnv.empty a b

private theorem eval_conj_opt (values : Assignment) (benv : BoundEnv) (a b : Question) :
    (conjOpt a b).evalBound values benv = (a.evalBound values benv && b.evalBound values benv) := by
  unfold conjOpt
  split <;> simp [Term.evalBound]

private theorem eval_ite_opt (values : Assignment) (benv : BoundEnv) (c a b : Question) :
    (iteOpt c a b).evalBound values benv =
      if c.evalBound values benv then a.evalBound values benv else b.evalBound values benv := by
  unfold iteOpt
  split <;> simp [Term.evalBound]

private theorem eval_disj_exists_opt {k : KeyType} (values : Assignment) (benv : BoundEnv)
    (sStops : Question) (sTerm : Term (.set k)) (name : String) (pTerm : Question) :
    (disjExistsOpt sStops sTerm name pTerm).evalBound values benv =
      (sStops.evalBound values benv ||
        (sTerm.evalBound values benv).any fun x => pTerm.evalBound values (benv.set name k x)) := by
  unfold disjExistsOpt
  split
  · have hall : ((sTerm.evalBound values benv).any fun x =>
        (Term.const (t := .bool) false).evalBound values (benv.set name k x)) = false := by
      apply List.any_eq_false.mpr
      intro _ _
      simp [Term.evalBound]
    simp [hall]
  · rw [eval_disj_opt]; rfl

/-- Whether an expression stops under a bound environment agrees with `Expr.stopsTerm`. -/
theorem stops_term_means_it_stops_bound {Slot : Type} (values : Assignment)
    {t : ValueType} (expression : Expr Slot t) :
    ∀ (reads : Slot → RowTerms) (benv : BoundEnv),
      (∀ slot field, (reads slot field).evalBound values benv = (reads slot field).eval values) →
      (expression.stopsTerm reads).evalBound values benv =
        @Expr.stops _ ⟨benv⟩ (fun slot => rowOf (reads slot) values) _ expression := by
  induction expression with
  | literal _ => intro _ _ _; rfl
  | read _ _ => intro _ _ _; rfl
  | equal a b iha ihb =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, eval_disj_opt, Expr.stops, iha reads benv hcl, ihb reads benv hcl]
  | lessThan a b iha ihb =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, eval_disj_opt, Expr.stops, iha reads benv hcl, ihb reads benv hcl]
  | atMost a b iha ihb =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, eval_disj_opt, Expr.stops, iha reads benv hcl, ihb reads benv hcl]
  | plus a b iha ihb =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, eval_disj_opt, Expr.stops, iha reads benv hcl, ihb reads benv hcl]
  | minus a b iha ihb =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, eval_disj_opt, Expr.stops, iha reads benv hcl, ihb reads benv hcl]
  | minusCount a b iha ihb =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, eval_disj_opt, Term.evalBound, Expr.stops, iha reads benv hcl, ihb reads benv hcl,
      term_of_expression_means_the_expression_bound values a reads benv hcl,
      term_of_expression_means_the_expression_bound values b reads benv hcl]
  | and a b iha ihb =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, eval_disj_opt, eval_conj_opt, Expr.stops, iha reads benv hcl, ihb reads benv hcl,
      term_of_expression_means_the_expression_bound values a reads benv hcl]
  | or a b iha ihb =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, eval_disj_opt, eval_conj_opt, Term.evalBound, Expr.stops, iha reads benv hcl, ihb reads benv hcl,
      term_of_expression_means_the_expression_bound values a reads benv hcl]
  | not a iha =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, Expr.stops, iha reads benv hcl]
  | ifThenElse condition a b ihc iha ihb =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, eval_disj_opt, eval_ite_opt, Expr.stops,
      ihc reads benv hcl, iha reads benv hcl, ihb reads benv hcl,
      term_of_expression_means_the_expression_bound values condition reads benv hcl]
  | times a b iha ihb =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, eval_disj_opt, Expr.stops, iha reads benv hcl, ihb reads benv hcl]
  | bound _ _ => intro _ _ _; rfl
  | emptySet _ => intro _ _ _; rfl
  | setContains s x ihs ihx =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, eval_disj_opt, Expr.stops, ihs reads benv hcl, ihx reads benv hcl]
  | setInsert s x ihs ihx =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, eval_disj_opt, Expr.stops, ihs reads benv hcl, ihx reads benv hcl]
  | setRemove s x ihs ihx =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, eval_disj_opt, Expr.stops, ihs reads benv hcl, ihx reads benv hcl]
  | setFilter s name pred ihs ihp =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, Expr.stops]
    rw [eval_disj_exists_opt, ihs reads benv hcl,
      term_of_expression_means_the_expression_bound values s reads benv hcl]
    congr 2; funext x
    have hcl' : ∀ slot field,
        (Term.closed (reads slot field)).evalBound values (benv.set name _ x) =
          (Term.closed (reads slot field)).eval values := fun slot field =>
      Term.evalBound_empty values (reads slot field)
    have hrow : (fun slot => rowOf (fun field => Term.closed (reads slot field)) values) =
        (fun slot => rowOf (reads slot) values) := by
      funext slot field; rfl
    rw [ihp (fun slot field => .closed (reads slot field)) (benv.set name _ x) hcl', hrow]
  | emptyMap _ _ => intro _ _ _; rfl
  | mapGet m x ihm ihx =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, eval_disj_opt, Expr.stops, ihm reads benv hcl, ihx reads benv hcl]
  | mapPut m x v ihm ihx ihv =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, eval_disj_opt, Expr.stops,
      ihm reads benv hcl, ihx reads benv hcl, ihv reads benv hcl]
  | forAll s name body ihs ihb =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, Expr.stops]
    rw [eval_disj_exists_opt, ihs reads benv hcl,
      term_of_expression_means_the_expression_bound values s reads benv hcl]
    congr 2; funext x
    have hcl' : ∀ slot field,
        (Term.closed (reads slot field)).evalBound values (benv.set name _ x) =
          (Term.closed (reads slot field)).eval values := fun slot field =>
      Term.evalBound_empty values (reads slot field)
    have hrow : (fun slot => rowOf (fun field => Term.closed (reads slot field)) values) =
        (fun slot => rowOf (reads slot) values) := by
      funext slot field; rfl
    rw [ihb (fun slot field => .closed (reads slot field)) (benv.set name _ x) hcl', hrow]
  | exists_ s name body ihs ihb =>
    intro reads benv hcl
    simp only [Expr.stopsTerm, Expr.stops]
    rw [eval_disj_exists_opt, ihs reads benv hcl,
      term_of_expression_means_the_expression_bound values s reads benv hcl]
    congr 2; funext x
    have hcl' : ∀ slot field,
        (Term.closed (reads slot field)).evalBound values (benv.set name _ x) =
          (Term.closed (reads slot field)).eval values := fun slot field =>
      Term.evalBound_empty values (reads slot field)
    have hrow : (fun slot => rowOf (fun field => Term.closed (reads slot field)) values) =
        (fun slot => rowOf (reads slot) values) := by
      funext slot field; rfl
    rw [ihb (fun slot field => .closed (reads slot field)) (benv.set name _ x) hcl', hrow]

/-- Whether an expression stops, over terms, is whether it stops on the values of its reads. -/
theorem stops_term_means_it_stops {Slot : Type} (reads : Slot → RowTerms) (values : Assignment)
    {t : ValueType} (expression : Expr Slot t) :
    (expression.stopsTerm reads).eval values =
      expression.stops fun slot => rowOf (reads slot) values := by
  rw [← Term.evalBound_empty]
  exact stops_term_means_it_stops_bound values expression reads BoundEnv.empty
    (fun slot field => Term.evalBound_empty values (reads slot field))

/-- At least one holds, over terms, is at least one holds on the values. -/
theorem any_holds_means_any (questions : List Question) (values : Assignment) :
    (anyHolds questions).eval values = questions.any fun question => question.eval values := by
  induction questions with
  | nil => rfl
  | cons question rest ih => simp only [anyHolds, eval_disj_opt_eval, List.any_cons, ih]

/-- Whether effects stop, over terms, is whether they stop on the values of their reads. -/
theorem effects_stop_term_means_they_stop (effects : List Effect) (reads : MoveSlot → RowTerms)
    (values : Assignment) :
    (effectsStopTerm effects reads).eval values =
      effectsStop effects fun slot => rowOf (reads slot) values := by
  induction effects with
  | nil => rfl
  | cons effect rest ih =>
    simp only [effectsStopTerm, effectsStop, anyHolds, List.map_cons, List.any_cons, eval_disj_opt_eval,
      stops_term_means_it_stops] at ih ⊢
    rw [ih]

/-- Whether a follow-on's values stop, over terms, is whether they stop on the row they stand for. -/
theorem follow_on_stops_term_means_it_stops (followOn : FollowOn) (record after : RowTerms)
    (values : Assignment) :
    (followOn.stopsTerm record after).eval values =
      followOn.stops (moveView (rowOf record values) (values .input) (values .context))
        (rowOf after values) := by
  unfold FollowOn.stopsTerm FollowOn.stops
  simp only [eval_disj_opt_eval, effects_stop_term_means_they_stop, move_reads_mean_the_move_view]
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
  simp only [eval_disj_opt_eval, stops_term_means_it_stops, effects_stop_term_means_they_stop,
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
    · simp [h, ValueType.equiv]
    · simp [h, ValueType.equiv]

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
