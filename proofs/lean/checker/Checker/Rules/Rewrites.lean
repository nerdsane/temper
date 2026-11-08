import Checker.Rules.Common

/-!
# Rewrites

Each is one equation cvc5 writes under its own name, given the terms it is about. None needs a
premise. Where a side could be a bare term, the rule checks that term's sort, since an equation
between Booleans says nothing about a term that is not one.
-/

namespace Checker

/-- The term a list stands for under `or`: one member stands alone. -/
def orOfList : List Term → Term
  | [t] => t
  | ts => .or ts

/-- The term a list stands for under `and`: one member stands alone. -/
def andOfList : List Term → Term
  | [t] => t
  | ts => .and ts

theorem holds_orOfList {sig : Signature} {m : Model sig} {env : Env m} (ts : List Term) :
    Holds m env (orOfList ts) ↔ ∃ t ∈ ts, Holds m env t := by
  unfold orOfList; split <;> simp

theorem holds_andOfList {sig : Signature} {m : Model sig} {env : Env m} (ts : List Term) :
    Holds m env (andOfList ts) ↔ ∀ t ∈ ts, Holds m env t := by
  unfold andOfList; split <;> simp

/-- Closes an equation between comparisons of integers. -/
macro "arith_rewrite" : tactic => `(tactic| (
  apply holds_eq_of_iff rfl rfl
  simp only [holds_not, holds_lt, holds_le, holds_gt, holds_ge, eval_add, eval_sub, eval_int,
    Value.asInt_ofInt, Head.sumOf, List.map_cons, List.map_nil, List.foldr_cons, List.foldr_nil]
    <;> omega))

/-- Closes an equation between propositional formulas. -/
macro "bool_rewrite" : tactic => `(tactic| (
  apply holds_eq_of_iff rfl rfl
  simp only [holds_not, holds_and, holds_or, holds_implies, holds_orOfList, holds_andOfList,
    List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq, exists_eq_or_imp,
    exists_eq_left]
  grind))

/-! ## Arithmetic -/

/-- `(t > s) = ¬ (s ≥ t)` -/
def arithElimGt : RuleFn
  | _, [], [t, s] => some (.eq (.gt t s) (.not (.ge s t)))
  | _, _, _ => none

theorem arithElimGt_is_sound : Sound arithElimGt := by
  open_rule arithElimGt
  arith_rewrite

/-- `(t < s) = ¬ (t ≥ s)` -/
def arithElimLt : RuleFn
  | _, [], [t, s] => some (.eq (.lt t s) (.not (.ge t s)))
  | _, _, _ => none

theorem arithElimLt_is_sound : Sound arithElimLt := by
  open_rule arithElimLt
  arith_rewrite

/-- `(t ≤ s) = (s ≥ t)` -/
def arithElimLeq : RuleFn
  | _, [], [t, s] => some (.eq (.le t s) (.ge s t))
  | _, _, _ => none

theorem arithElimLeq_is_sound : Sound arithElimLeq := by
  open_rule arithElimLeq
  arith_rewrite

/-- On integers, `(t ≤ s) = ¬ (t ≥ s + 1)` -/
def arithLeqNorm : RuleFn
  | _, [], [t, s] => some (.eq (.le t s) (.not (.ge t (.add [s, .int 1]))))
  | _, _, _ => none

theorem arithLeqNorm_is_sound : Sound arithLeqNorm := by
  open_rule arithLeqNorm
  arith_rewrite

/-- On integers, `¬ (t ≥ s) = (s ≥ t + 1)` -/
def arithGeqTighten : RuleFn
  | _, [], [t, s] => some (.eq (.not (.ge t s)) (.ge s (.add [t, .int 1])))
  | _, _, _ => none

theorem arithGeqTighten_is_sound : Sound arithGeqTighten := by
  open_rule arithGeqTighten
  arith_rewrite

/-- On integers, `(t ≥ s) = (t - s ≥ 0)` -/
def arithGeqNorm1Int : RuleFn
  | _, [], [t, s] => some (.eq (.ge t s) (.ge (.sub t s) (.int 0)))
  | _, _, _ => none

theorem arithGeqNorm1Int_is_sound : Sound arithGeqNorm1Int := by
  open_rule arithGeqNorm1Int
  arith_rewrite

/-- On integers, `(t = s) = (t ≥ s ∧ t ≤ s)` -/
def arithEqElimInt : RuleFn
  | sig, [], [t, s] =>
      if sortOf sig t = some .int ∧ sortOf sig s = some .int then
        some (.eq (.eq t s) (.and [.ge t s, .le t s]))
      else none
  | _, _, _ => none

theorem arithEqElimInt_is_sound : Sound arithEqElimInt := by
  open_rule arithEqElimInt
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i t s hsorts
    obtain ⟨a, ha⟩ := (eval_sorted m hEnv t hsorts.1).int_of
    obtain ⟨b, hb⟩ := (eval_sorted m hEnv s hsorts.2).int_of
    apply holds_eq_of_iff rfl rfl
    simp only [holds_eq, holds_and, List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp,
      forall_eq, holds_ge, holds_le, ha, hb, Value.asInt_ofInt, Value.scalar.injEq,
      Scalar.int.injEq]
    omega
  · simp at h

/-! ## Booleans -/

/-- `¬ ¬ t = t` -/
def boolDoubleNotElim : RuleFn
  | sig, [], [t] => if sortOf sig t = some .bool then some (.eq (.not (.not t)) t) else none
  | _, _, _ => none

theorem boolDoubleNotElim_is_sound : Sound boolDoubleNotElim := by
  open_rule boolDoubleNotElim
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i ht
    simp only [holds_eq, eval_not, Value.asBool_ofBool, Bool.not_not]
    exact (eval_bool_of_sort m hEnv ht).symm
  · simp at h

/-- `(true → t) = t` -/
def boolImplTrue2 : RuleFn
  | sig, [], [t] => if sortOf sig t = some .bool then some (.eq (.implies .true_ t) t) else none
  | _, _, _ => none

theorem boolImplTrue2_is_sound : Sound boolImplTrue2 := by
  open_rule boolImplTrue2
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i ht
    simp only [holds_eq, eval_implies, eval_bool, Value.asBool_ofBool, Bool.not_true,
      Bool.false_or]
    exact (eval_bool_of_sort m hEnv ht).symm
  · simp at h

/-- `(t → s) = (¬ t ∨ s)` -/
def boolImplElim : RuleFn
  | _, [], [t, s] => some (.eq (.implies t s) (.or [.not t, s]))
  | _, _, _ => none

theorem boolImplElim_is_sound : Sound boolImplElim := by
  open_rule boolImplElim
  bool_rewrite

/-- `¬ (x ∨ y ∨ zs) = (¬ x ∧ ¬ (y ∨ zs))`. The last argument holds `zs`, under `or`. -/
def boolOrDeMorgan : RuleFn
  | _, [], [x, y, .or zs] =>
      some (.eq (.not (.or (x :: y :: zs))) (.and [.not x, .not (orOfList (y :: zs))]))
  | _, _, _ => none

theorem boolOrDeMorgan_is_sound : Sound boolOrDeMorgan := by
  open_rule boolOrDeMorgan
  bool_rewrite

/-- `¬ (x ∧ y ∧ zs) = (¬ x ∨ ¬ (y ∧ zs))`. The last argument holds `zs`, under `and`. -/
def boolAndDeMorgan : RuleFn
  | _, [], [x, y, .and zs] =>
      some (.eq (.not (.and (x :: y :: zs))) (.or [.not x, .not (andOfList (y :: zs))]))
  | _, _, _ => none

theorem boolAndDeMorgan_is_sound : Sound boolAndDeMorgan := by
  open_rule boolAndDeMorgan
  bool_rewrite

/-- `((y₁ ∧ y₂ ∧ ys) ∨ z ∨ zs) = ((y₁ ∨ z ∨ zs) ∧ ((y₂ ∧ ys) ∨ z ∨ zs))`. -/
def boolOrAndDistrib : RuleFn
  | _, [], [y₁, y₂, .and ys, z, .or zs] =>
      some (.eq (.or (.and (y₁ :: y₂ :: ys) :: z :: zs))
        (.and [.or (y₁ :: z :: zs), .or (andOfList (y₂ :: ys) :: z :: zs)]))
  | _, _, _ => none

theorem boolOrAndDistrib_is_sound : Sound boolOrAndDistrib := by
  open_rule boolOrAndDistrib
  bool_rewrite

/-- `(if c then true else x) = (c ∨ x)` -/
def iteThenTrue : RuleFn
  | sig, [], [c, x] =>
      if sortOf sig x = some .bool then some (.eq (.ite c .true_ x) (.or [c, x])) else none
  | _, _, _ => none

theorem iteThenTrue_is_sound : Sound iteThenTrue := by
  open_rule iteThenTrue
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i c x hx
    simp only [holds_eq, eval_ite, eval_bool, eval_or, List.map_cons, List.map_nil, List.any_cons,
      List.any_nil, Bool.or_false]
    cases hc' : (eval m c env).asBool
    · simp only [Bool.false_eq_true, ite_false, Bool.false_or]
      exact eval_bool_of_sort m hEnv hx
    · simp
  · simp at h

/-- `(if c then false else x) = (¬ c ∧ x)` -/
def iteThenFalse : RuleFn
  | sig, [], [c, x] =>
      if sortOf sig x = some .bool then some (.eq (.ite c .false_ x) (.and [.not c, x])) else none
  | _, _, _ => none

theorem iteThenFalse_is_sound : Sound iteThenFalse := by
  open_rule iteThenFalse
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i c x hx
    simp only [holds_eq, eval_ite, eval_bool, eval_and, eval_not, List.map_cons, List.map_nil,
      List.all_cons, List.all_nil, Bool.and_true, Value.asBool_ofBool]
    cases hc' : (eval m c env).asBool
    · simp only [Bool.false_eq_true, ite_false, Bool.not_false, Bool.true_and]
      exact eval_bool_of_sort m hEnv hx
    · simp
  · simp at h

/-- `(if b then t₁ else t₂)` equals `t₁` if `b`, and `t₂` if not. -/
def iteEq : RuleFn
  | _, [], [.ite b t₁ t₂] =>
      let k := .ite b t₁ t₂
      some (.ite b (.eq k t₁) (.eq k t₂))
  | _, _, _ => none

theorem iteEq_is_sound : Sound iteEq := by
  open_rule iteEq
  rename_i b t₁ t₂
  rw [holds_ite]
  simp only [holds_eq, eval_ite]
  by_cases hb : Holds m env b
  · have hv : (eval m b env).asBool = true := hb
    exact .inl ⟨hb, by simp [hv]⟩
  · have hv : ¬ (eval m b env).asBool = true := hb
    exact .inr ⟨hb, by simp [hv]⟩

/-- `(t = t) = true` -/
def eqReflRewrite : RuleFn
  | _, [], [t] => some (.eq (.eq t t) .true_)
  | _, _, _ => none

theorem eqReflRewrite_is_sound : Sound eqReflRewrite := by
  open_rule eqReflRewrite
  simp

/-- `(t = s) = (s = t)` -/
def eqSymmRewrite : RuleFn
  | _, [], [t, s] => some (.eq (.eq t s) (.eq s t))
  | _, _, _ => none

theorem eqSymmRewrite_is_sound : Sound eqSymmRewrite := by
  open_rule eqSymmRewrite
  apply holds_eq_of_iff rfl rfl
  simp [eq_comm]

/-! ## Maps -/

/-- Reading a map just written: `(store t j e)[i] = if i = j then e else t[i]`. The keys are
checked to be of a scalar sort. -/
def arrayReadOverWrite : RuleFn
  | sig, [], [t, i, e, j] =>
      if (sortOf sig i).any Ty.isScalar ∧ (sortOf sig j).any Ty.isScalar then
        some (.eq (.app .select [.app .store [t, j, e], i])
          (.ite (.eq i j) e (.app .select [t, i])))
      else none
  | _, _, _ => none

theorem arrayReadOverWrite_is_sound : Sound arrayReadOverWrite := by
  open_rule arrayReadOverWrite
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i t i e j hkeys
    obtain ⟨hi, hj⟩ := hkeys
    simp only [Option.any_eq_true] at hi hj
    obtain ⟨ti, hti, hsi⟩ := hi
    obtain ⟨tj, htj, hsj⟩ := hj
    obtain ⟨si, hvi, _⟩ := (eval_sorted m hEnv i hti).scalar_of hsi
    obtain ⟨sj, hvj, _⟩ := (eval_sorted m hEnv j htj).scalar_of hsj
    rw [holds_eq]
    by_cases hij : si = sj
    · subst hij
      have hleft : eval m (.app .select [.app .store [t, j, e], i]) env = eval m e env := by
        simp [eval, evalList, Head.meaning, Value.read, Value.asScalar, hvi, hvj]
      have hcond : (eval m (.eq i j) env).asBool = true := by simp [hvi, hvj]
      rw [hleft, eval_ite]
      simp only [hcond, ite_true]
    · have hleft : eval m (.app .select [.app .store [t, j, e], i]) env =
          eval m (.app .select [t, i]) env := by
        simp [eval, evalList, Head.meaning, Value.read, Value.asScalar, hvi, hvj, hij]
      have hcond : (eval m (.eq i j) env).asBool = false := by simp [hvi, hvj, hij]
      rw [hleft, eval_ite]
      simp only [hcond, Bool.false_eq_true, ite_false]
  · simp at h

end Checker
