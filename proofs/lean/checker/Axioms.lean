import Checker
import Replay

/-!
# What the theorems rest on

`check.sh` keeps this file's output in `axioms.out` and fails unless every line names only Lean's
three standard axioms: `propext`, `Classical.choice` and `Quot.sound`.
-/

-- What accepting a proof means
#print axioms Checker.accepted_proof_means_the_claim_holds
#print axioms Checker.accepted_refutation_means_the_claim_holds
#print axioms Checker.no_accepted_proof_of_false
#print axioms Checker.every_rule_is_sound
#print axioms Checker.checkLine_good

-- The sort check and substitution
#print axioms Checker.eval_sorted
#print axioms Checker.eval_subst
#print axioms Checker.eval_set_not_free

-- Each row of the rule table
#print axioms Checker.refl_is_sound
#print axioms Checker.symm_is_sound
#print axioms Checker.trans_is_sound
#print axioms Checker.cong_is_sound
#print axioms Checker.eqResolve_is_sound
#print axioms Checker.trueIntro_is_sound
#print axioms Checker.trueElim_is_sound
#print axioms Checker.falseIntro_is_sound
#print axioms Checker.falseElim_is_sound
#print axioms Checker.modusPonens_is_sound
#print axioms Checker.contra_is_sound
#print axioms Checker.andIntro_is_sound
#print axioms Checker.andElim_is_sound
#print axioms Checker.notAnd_is_sound
#print axioms Checker.impliesElim_is_sound
#print axioms Checker.notImpliesElim1_is_sound
#print axioms Checker.notImpliesElim2_is_sound
#print axioms Checker.equivElim1_is_sound
#print axioms Checker.iteElim1_is_sound
#print axioms Checker.iteElim2_is_sound
#print axioms Checker.cnfAndPos_is_sound
#print axioms Checker.cnfAndNeg_is_sound
#print axioms Checker.cnfOrPos_is_sound
#print axioms Checker.cnfOrNeg_is_sound
#print axioms Checker.cnfImpliesNeg1_is_sound
#print axioms Checker.cnfImpliesNeg2_is_sound
#print axioms Checker.cnfItePos1_is_sound
#print axioms Checker.cnfItePos2_is_sound
#print axioms Checker.processScope_is_sound
#print axioms Checker.resolution_is_sound
#print axioms Checker.reordering_is_sound
#print axioms Checker.aciNorm_is_sound
#print axioms Checker.arithPolyNorm_is_sound
#print axioms Checker.arithPolyNormRel_is_sound
#print axioms Checker.arithSumUb_is_sound
#print axioms Checker.arithMultPos_is_sound
#print axioms Checker.arithMultNeg_is_sound
#print axioms Checker.intTightUb_is_sound
#print axioms Checker.intTightLb_is_sound
#print axioms Checker.evaluate_is_sound
#print axioms Checker.distinctValues_is_sound
#print axioms Checker.arithElimGt_is_sound
#print axioms Checker.arithElimLt_is_sound
#print axioms Checker.arithElimLeq_is_sound
#print axioms Checker.arithLeqNorm_is_sound
#print axioms Checker.arithGeqTighten_is_sound
#print axioms Checker.arithGeqNorm1Int_is_sound
#print axioms Checker.arithEqElimInt_is_sound
#print axioms Checker.boolDoubleNotElim_is_sound
#print axioms Checker.boolImplTrue2_is_sound
#print axioms Checker.boolImplElim_is_sound
#print axioms Checker.boolOrDeMorgan_is_sound
#print axioms Checker.boolAndDeMorgan_is_sound
#print axioms Checker.boolOrAndDistrib_is_sound
#print axioms Checker.iteThenTrue_is_sound
#print axioms Checker.iteThenFalse_is_sound
#print axioms Checker.iteEq_is_sound
#print axioms Checker.eqReflRewrite_is_sound
#print axioms Checker.eqSymmRewrite_is_sound
#print axioms Checker.arrayReadOverWrite_is_sound
#print axioms Checker.instantiate_is_sound
#print axioms Checker.skolemize_is_sound
#print axioms Checker.existsElim_is_sound
#print axioms Checker.quantMiniscopeAnd_is_sound
#print axioms Checker.quantVarElimEq_is_sound
#print axioms Checker.alphaRename_is_sound
#print axioms Checker.dtCollapseSelector_is_sound
#print axioms Checker.dtInst_is_sound
#print axioms Checker.dtConsEq_is_sound

-- Real cvc5 proofs the checker accepted
#print axioms Checker.Replay.ChildPointsAtLiveParent.accepted
#print axioms Checker.Replay.CounterStaysInBound.accepted
#print axioms Checker.Replay.GrantBudgetNeverNegative.accepted
#print axioms Checker.Replay.NextRecordIsOneExpression.accepted
#print axioms Checker.Replay.OptionPayloadSum.accepted
#print axioms Checker.Replay.RecordAsAValue.accepted
#print axioms Checker.Replay.SetOfMembers.accepted
#print axioms Checker.Replay.SomeoneIsStillOwner.accepted
#print axioms Checker.Replay.StatusMachine.accepted
#print axioms Checker.Replay.TimerRankGoesDown.accepted
#print axioms Checker.Replay.UniqueOwnerForAnyNumberOfRecords.accepted
#print axioms Checker.Replay.UniqueOwnerOverAMap.accepted

-- Two of them, said in plain Lean
#print axioms Checker.Replay.CounterStaysInBound.counter_stays_in_bound
#print axioms Checker.Replay.UniqueOwnerForAnyNumberOfRecords.unique_owner_for_any_number_of_records
