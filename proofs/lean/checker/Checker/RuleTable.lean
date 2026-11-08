import Checker.Rules.Equality
import Checker.Rules.Boolean
import Checker.Rules.Clauses
import Checker.Rules.Arithmetic
import Checker.Rules.Evaluate
import Checker.Rules.Rewrites
import Checker.Rules.Quantifiers
import Checker.Rules.Datatypes

/-!
# The rule table

Every rule of the proof language, in one place. `Rule.conclude` says what each row does, and
`every_rule_is_sound` says every row is sound: a new row with no theorem stops it compiling, so
no rule can join the table unproved.

The names on the right of `Rule.name` are the ones the solver writes, which is how an untrusted
translator finds a row. Three cvc5 rules have no row of their own: `nary_cong` is `cong`,
`chain_m_resolution` is a chain of `resolution` ending in `reordering`, and `skolem_intro` is
`refl` once a purified term is written as itself. `assume` and `scope` are kinds of line, in
`Proof.lean`, and so is `cong` under a binder.
-/

namespace Checker

inductive Rule where
  -- Equality and truth
  | refl | symm | trans | cong | eqResolve | trueIntro | trueElim | falseIntro | falseElim
  -- Propositional reasoning
  | modusPonens | contra | andIntro | andElim | notAnd | impliesElim | notImpliesElim1
  | notImpliesElim2 | equivElim1 | iteElim1 | iteElim2 | processScope
  -- Clauses that are always true
  | cnfAndPos | cnfAndNeg | cnfOrPos | cnfOrNeg | cnfImpliesNeg1 | cnfImpliesNeg2
  | cnfItePos1 | cnfItePos2
  -- Clauses
  | resolution | reordering | aciNorm
  -- Linear integer arithmetic
  | arithPolyNorm | arithPolyNormRel | arithSumUb | arithMultPos | arithMultNeg
  | intTightUb | intTightLb | evaluate | distinctValues
  -- Rewrites
  | arithElimGt | arithElimLt | arithElimLeq | arithLeqNorm | arithGeqTighten
  | arithGeqNorm1Int | arithEqElimInt | boolDoubleNotElim | boolImplTrue2 | boolImplElim
  | boolOrDeMorgan | boolAndDeMorgan | boolOrAndDistrib | iteThenTrue | iteThenFalse | iteEq
  | eqReflRewrite | eqSymmRewrite | arrayReadOverWrite
  -- Quantifiers
  | instantiate | skolemize | existsElim | quantMiniscopeAnd | quantVarElimEq | alphaRename
  -- Datatypes
  | dtCollapseSelector | dtInst | dtConsEq
  deriving DecidableEq, Repr

namespace Rule

/-- What each row of the table does. -/
def conclude : Rule → RuleFn
  | .refl => Checker.refl
  | .symm => Checker.symm
  | .trans => Checker.trans
  | .cong => Checker.cong
  | .eqResolve => Checker.eqResolve
  | .trueIntro => Checker.trueIntro
  | .trueElim => Checker.trueElim
  | .falseIntro => Checker.falseIntro
  | .falseElim => Checker.falseElim
  | .modusPonens => Checker.modusPonens
  | .contra => Checker.contra
  | .andIntro => Checker.andIntro
  | .andElim => Checker.andElim
  | .notAnd => Checker.notAnd
  | .impliesElim => Checker.impliesElim
  | .notImpliesElim1 => Checker.notImpliesElim1
  | .notImpliesElim2 => Checker.notImpliesElim2
  | .equivElim1 => Checker.equivElim1
  | .iteElim1 => Checker.iteElim1
  | .iteElim2 => Checker.iteElim2
  | .processScope => Checker.processScope
  | .cnfAndPos => Checker.cnfAndPos
  | .cnfAndNeg => Checker.cnfAndNeg
  | .cnfOrPos => Checker.cnfOrPos
  | .cnfOrNeg => Checker.cnfOrNeg
  | .cnfImpliesNeg1 => Checker.cnfImpliesNeg1
  | .cnfImpliesNeg2 => Checker.cnfImpliesNeg2
  | .cnfItePos1 => Checker.cnfItePos1
  | .cnfItePos2 => Checker.cnfItePos2
  | .resolution => Checker.resolution
  | .reordering => Checker.reordering
  | .aciNorm => Checker.aciNorm
  | .arithPolyNorm => Checker.arithPolyNorm
  | .arithPolyNormRel => Checker.arithPolyNormRel
  | .arithSumUb => Checker.arithSumUb
  | .arithMultPos => Checker.arithMultPos
  | .arithMultNeg => Checker.arithMultNeg
  | .intTightUb => Checker.intTightUb
  | .intTightLb => Checker.intTightLb
  | .evaluate => Checker.evaluate
  | .distinctValues => Checker.distinctValues
  | .arithElimGt => Checker.arithElimGt
  | .arithElimLt => Checker.arithElimLt
  | .arithElimLeq => Checker.arithElimLeq
  | .arithLeqNorm => Checker.arithLeqNorm
  | .arithGeqTighten => Checker.arithGeqTighten
  | .arithGeqNorm1Int => Checker.arithGeqNorm1Int
  | .arithEqElimInt => Checker.arithEqElimInt
  | .boolDoubleNotElim => Checker.boolDoubleNotElim
  | .boolImplTrue2 => Checker.boolImplTrue2
  | .boolImplElim => Checker.boolImplElim
  | .boolOrDeMorgan => Checker.boolOrDeMorgan
  | .boolAndDeMorgan => Checker.boolAndDeMorgan
  | .boolOrAndDistrib => Checker.boolOrAndDistrib
  | .iteThenTrue => Checker.iteThenTrue
  | .iteThenFalse => Checker.iteThenFalse
  | .iteEq => Checker.iteEq
  | .eqReflRewrite => Checker.eqReflRewrite
  | .eqSymmRewrite => Checker.eqSymmRewrite
  | .arrayReadOverWrite => Checker.arrayReadOverWrite
  | .instantiate => Checker.instantiate
  | .skolemize => Checker.skolemize
  | .existsElim => Checker.existsElim
  | .quantMiniscopeAnd => Checker.quantMiniscopeAnd
  | .quantVarElimEq => Checker.quantVarElimEq
  | .alphaRename => Checker.alphaRename
  | .dtCollapseSelector => Checker.dtCollapseSelector
  | .dtInst => Checker.dtInst
  | .dtConsEq => Checker.dtConsEq

/-- The cvc5 rule each row answers to. -/
def name : Rule → String
  | .refl => "refl"
  | .symm => "symm"
  | .trans => "trans"
  | .cong => "cong"
  | .eqResolve => "eq_resolve"
  | .trueIntro => "true_intro"
  | .trueElim => "true_elim"
  | .falseIntro => "false_intro"
  | .falseElim => "false_elim"
  | .modusPonens => "modus_ponens"
  | .contra => "contra"
  | .andIntro => "and_intro"
  | .andElim => "and_elim"
  | .notAnd => "not_and"
  | .impliesElim => "implies_elim"
  | .notImpliesElim1 => "not_implies_elim1"
  | .notImpliesElim2 => "not_implies_elim2"
  | .equivElim1 => "equiv_elim1"
  | .iteElim1 => "ite_elim1"
  | .iteElim2 => "ite_elim2"
  | .processScope => "process_scope"
  | .cnfAndPos => "cnf_and_pos"
  | .cnfAndNeg => "cnf_and_neg"
  | .cnfOrPos => "cnf_or_pos"
  | .cnfOrNeg => "cnf_or_neg"
  | .cnfImpliesNeg1 => "cnf_implies_neg1"
  | .cnfImpliesNeg2 => "cnf_implies_neg2"
  | .cnfItePos1 => "cnf_ite_pos1"
  | .cnfItePos2 => "cnf_ite_pos2"
  | .resolution => "resolution"
  | .reordering => "reordering"
  | .aciNorm => "aci_norm"
  | .arithPolyNorm => "arith_poly_norm"
  | .arithPolyNormRel => "arith_poly_norm_rel"
  | .arithSumUb => "arith_sum_ub"
  | .arithMultPos => "arith_mult_pos"
  | .arithMultNeg => "arith_mult_neg"
  | .intTightUb => "int_tight_ub"
  | .intTightLb => "int_tight_lb"
  | .evaluate => "evaluate"
  | .distinctValues => "distinct_values"
  | .arithElimGt => "arith-elim-gt"
  | .arithElimLt => "arith-elim-lt"
  | .arithElimLeq => "arith-elim-leq"
  | .arithLeqNorm => "arith-leq-norm"
  | .arithGeqTighten => "arith-geq-tighten"
  | .arithGeqNorm1Int => "arith-geq-norm1-int"
  | .arithEqElimInt => "arith-eq-elim-int"
  | .boolDoubleNotElim => "bool-double-not-elim"
  | .boolImplTrue2 => "bool-impl-true2"
  | .boolImplElim => "bool-impl-elim"
  | .boolOrDeMorgan => "bool-or-de-morgan"
  | .boolAndDeMorgan => "bool-and-de-morgan"
  | .boolOrAndDistrib => "bool-or-and-distrib"
  | .iteThenTrue => "ite-then-true"
  | .iteThenFalse => "ite-then-false"
  | .iteEq => "ite_eq"
  | .eqReflRewrite => "eq-refl"
  | .eqSymmRewrite => "eq-symm"
  | .arrayReadOverWrite => "array-read-over-write-split"
  | .instantiate => "instantiate"
  | .skolemize => "skolemize"
  | .existsElim => "exists-elim"
  | .quantMiniscopeAnd => "quant-miniscope-and"
  | .quantVarElimEq => "quant-var-elim-eq"
  | .alphaRename => "alpha_equiv"
  | .dtCollapseSelector => "dt-collapse-selector"
  | .dtInst => "dt-inst"
  | .dtConsEq => "dt-cons-eq"

end Rule

/-- Every row of the table is sound. -/
theorem every_rule_is_sound : ∀ r : Rule, Sound r.conclude
  | .refl => refl_is_sound
  | .symm => symm_is_sound
  | .trans => trans_is_sound
  | .cong => cong_is_sound
  | .eqResolve => eqResolve_is_sound
  | .trueIntro => trueIntro_is_sound
  | .trueElim => trueElim_is_sound
  | .falseIntro => falseIntro_is_sound
  | .falseElim => falseElim_is_sound
  | .modusPonens => modusPonens_is_sound
  | .contra => contra_is_sound
  | .andIntro => andIntro_is_sound
  | .andElim => andElim_is_sound
  | .notAnd => notAnd_is_sound
  | .impliesElim => impliesElim_is_sound
  | .notImpliesElim1 => notImpliesElim1_is_sound
  | .notImpliesElim2 => notImpliesElim2_is_sound
  | .equivElim1 => equivElim1_is_sound
  | .iteElim1 => iteElim1_is_sound
  | .iteElim2 => iteElim2_is_sound
  | .processScope => processScope_is_sound
  | .cnfAndPos => cnfAndPos_is_sound
  | .cnfAndNeg => cnfAndNeg_is_sound
  | .cnfOrPos => cnfOrPos_is_sound
  | .cnfOrNeg => cnfOrNeg_is_sound
  | .cnfImpliesNeg1 => cnfImpliesNeg1_is_sound
  | .cnfImpliesNeg2 => cnfImpliesNeg2_is_sound
  | .cnfItePos1 => cnfItePos1_is_sound
  | .cnfItePos2 => cnfItePos2_is_sound
  | .resolution => resolution_is_sound
  | .reordering => reordering_is_sound
  | .aciNorm => aciNorm_is_sound
  | .arithPolyNorm => arithPolyNorm_is_sound
  | .arithPolyNormRel => arithPolyNormRel_is_sound
  | .arithSumUb => arithSumUb_is_sound
  | .arithMultPos => arithMultPos_is_sound
  | .arithMultNeg => arithMultNeg_is_sound
  | .intTightUb => intTightUb_is_sound
  | .intTightLb => intTightLb_is_sound
  | .evaluate => evaluate_is_sound
  | .distinctValues => distinctValues_is_sound
  | .arithElimGt => arithElimGt_is_sound
  | .arithElimLt => arithElimLt_is_sound
  | .arithElimLeq => arithElimLeq_is_sound
  | .arithLeqNorm => arithLeqNorm_is_sound
  | .arithGeqTighten => arithGeqTighten_is_sound
  | .arithGeqNorm1Int => arithGeqNorm1Int_is_sound
  | .arithEqElimInt => arithEqElimInt_is_sound
  | .boolDoubleNotElim => boolDoubleNotElim_is_sound
  | .boolImplTrue2 => boolImplTrue2_is_sound
  | .boolImplElim => boolImplElim_is_sound
  | .boolOrDeMorgan => boolOrDeMorgan_is_sound
  | .boolAndDeMorgan => boolAndDeMorgan_is_sound
  | .boolOrAndDistrib => boolOrAndDistrib_is_sound
  | .iteThenTrue => iteThenTrue_is_sound
  | .iteThenFalse => iteThenFalse_is_sound
  | .iteEq => iteEq_is_sound
  | .eqReflRewrite => eqReflRewrite_is_sound
  | .eqSymmRewrite => eqSymmRewrite_is_sound
  | .arrayReadOverWrite => arrayReadOverWrite_is_sound
  | .instantiate => instantiate_is_sound
  | .skolemize => skolemize_is_sound
  | .existsElim => existsElim_is_sound
  | .quantMiniscopeAnd => quantMiniscopeAnd_is_sound
  | .quantVarElimEq => quantVarElimEq_is_sound
  | .alphaRename => alphaRename_is_sound
  | .dtCollapseSelector => dtCollapseSelector_is_sound
  | .dtInst => dtInst_is_sound
  | .dtConsEq => dtConsEq_is_sound

end Checker
