import Translation.RealRuns

/-! Dropped case: nothing asks of a move that arms the outline's timer again. It replaces the arming a waiting record has, so moves like it can put that timer off for ever, while nothing gives up. -/

namespace Translation.Witness.RearmingNeedsNoQuestion

open Translation.Example

theorem plant_is_unsound :
    ¬ ∀ questions, questionsWhileNothingGivesUp puttingOff putOffRule = some questions →
      (∀ question ∈ questions, question.Valid) → putOffRule.HoldsWhileNothingGivesUp puttingOff := by
  intro claim
  have asked : questionsWhileNothingGivesUp puttingOff putOffRule = some
      [endingArrives jobIsLanded jobIsOn land,
        staysWaitingOrArrives jobIsOn jobIsLanded putOff,
        staysWaitingOrArrives jobIsOn jobIsLanded land,
        cannotStartWaiting jobIsOn jobIsLanded land] := rfl
  refine a_timer_armed_again_for_ever_leaves_the_rule_false (claim _ asked ?_)
  simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
  refine ⟨?_, ?_, ?_, ?_⟩ <;> the_question_is_valid [land, putOff, jobIsOn, jobIsLanded, putOffTimer]

end Translation.Witness.RearmingNeedsNoQuestion
#print axioms Translation.Witness.RearmingNeedsNoQuestion.plant_is_unsound
