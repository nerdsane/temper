import Translation.SingleRecord
import Translation.StepRule
import Translation.CrossRecord
import Translation.Liveness

/-!
# The main theorem (decision 51, C-12)

If every question the translation asks is valid, the rule holds on every run, for any number of
records. For a liveness rule, "every run" means every run on which everything queued ends, however it ends, or
is replaced by a later arming of its timer.
-/

namespace Translation

/-- For every app and every rule of the four kinds, valid questions mean the rule holds. -/
theorem valid_questions_mean_the_rule_holds (app : App) (rule : Rule) :
    ValidQuestionsMeanTheRuleHolds app rule := by
  intro questions translated valid
  cases rule with
  | singleRecord recordType holds helper =>
    simp only [questionsFor, Option.some.injEq] at translated
    subst translated
    exact single_record_rule_holds valid
  | crossRecord leftType rightType holds leftHelper rightHelper =>
    simp only [questionsFor, Option.some.injEq] at translated
    subst translated
    exact cross_record_rule_holds valid
  | stepRule recordType holds ofNewRecord =>
    simp only [questionsFor, Option.some.injEq] at translated
    subst translated
    exact step_rule_holds valid
  | liveness whenever eventually outline =>
    cases outline with
    | none => simp [questionsFor] at translated
    | some outline => exact liveness_rule_holds translated valid

/-- A liveness rule with no outline gets no questions, so no answer can ever prove it. -/
theorem a_liveness_rule_with_no_outline_gets_no_questions (app : App)
    (whenever eventually : TablesExpr) :
    questionsFor app (.liveness whenever eventually none) = none := rfl

/-- A rule over whole tables that is not "there is a record such that" on both sides gets no questions, so
what its records do one at a time can never prove it. -/
theorem a_rule_about_every_record_gets_no_questions (app : App) (whenever : TablesExpr)
    (recordType : String) (holds : Expr OneRecord .bool) (outline : LeadsToOutline) :
    questionsFor app (.liveness whenever (.everyRecord recordType holds) (some outline)) = none := by
  cases whenever <;> rfl

/-- The weaker claim: the questions about delivery alone, being valid, mean the liveness rule holds on every
run on which nothing gives up. -/
theorem delivery_questions_mean_the_rule_holds_while_nothing_gives_up (app : App) (rule : Rule)
    (questions : List Question) (translated : questionsWhileNothingGivesUp app rule = some questions)
    (valid : ∀ question ∈ questions, question.Valid) : rule.HoldsWhileNothingGivesUp app := by
  match rule, translated with
  | .liveness whenever eventually (some outline), translated =>
    exact liveness_rule_holds_while_nothing_gives_up translated valid

end Translation
