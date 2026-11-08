import Witness.Tiny

/-! Dropped case: nothing asks that a record starting to wait has its follow-on armed. The outline names a timer no action arms. -/

namespace Translation.Witness.LivenessDropsArming

def outline : LeadsToOutline := ⟨"nudge", "approve", "approve"⟩

theorem plant_is_unsound :
    ¬ ValidQuestionsMeanTheRuleHolds approvalApp (.liveness "T" isWaiting isDone (some outline)) := by
  have asked : questionsFor approvalApp (.liveness "T" isWaiting isDone (some outline)) = some
      [endingArrives isDone isWaiting approve, endingArrives isDone isWaiting approve,
        staysWaitingOrArrives isWaiting isDone approve] := rfl
  refine refuted asked ?_ (an_approval_with_no_timer_breaks (some outline))
  simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
  refine ⟨?_, ?_, ?_⟩ <;> the_question_is_valid [approve, laterMove, setStatus, isWaiting, isDone]

end Translation.Witness.LivenessDropsArming
#print axioms Translation.Witness.LivenessDropsArming.plant_is_unsound
