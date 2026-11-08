import Witness.Tiny

/-! v1's catch-all (S-IR-04, S-VERIFY-03): a rule the translation cannot ask about counts as proven. An approval with no expiry timer holds only if a person acts. -/

namespace Translation.Witness.LivenessWithoutOutlineCounts

theorem plant_is_unsound :
    ¬ ValidQuestionsMeanTheRuleHolds approvalApp (.liveness "T" isWaiting isDone none) := by
  have asked : questionsFor approvalApp (.liveness "T" isWaiting isDone none) = some [] := rfl
  exact refuted asked (by simp) (an_approval_with_no_timer_breaks none)

end Translation.Witness.LivenessWithoutOutlineCounts
#print axioms Translation.Witness.LivenessWithoutOutlineCounts.plant_is_unsound
