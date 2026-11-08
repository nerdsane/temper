import Translation.SingleRecord
import Translation.StepRule
import Translation.CrossRecord
import Translation.Liveness

/-!
# The main theorem (decision 51, C-12)

If every question the translation asks is valid, the rule holds on every run, for any number of
records. For a liveness rule, "every run" means every run on which everything queued ends.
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
  | liveness recordType whenever eventually outline =>
    cases outline with
    | none => simp [questionsFor] at translated
    | some outline => exact liveness_rule_holds translated valid

/-- A liveness rule with no outline gets no questions, so no answer can ever prove it. -/
theorem a_liveness_rule_with_no_outline_gets_no_questions (app : App) (recordType : String)
    (whenever eventually : Expr OneRecord .bool) :
    questionsFor app (.liveness recordType whenever eventually none) = none := rfl

end Translation
