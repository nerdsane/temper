import Checker.Rules.Common

/-!
# Datatypes

Named after cvc5's `dt-collapse-selector`, `dt-inst` and `dt-cons-eq`. A value of a datatype is
built by a constructor over scalars. Which constructor it was built by, and its fields, say
everything about it.
-/

namespace Checker

section Lemmas

variable {sig : Signature} {m : Model sig} {env : Env m}

@[simp] theorem eval_ctor (d c : Name) (args : List Term) :
    eval m (.app (.ctor d c) args) env =
      .scalar (.data c ((args.map (eval m · env)).map (·.asScalar))) := by
  simp [eval, evalList_eq_map, Head.meaning]

theorem eval_of_scalar_sort (hEnv : env.Sorted) {t : Term}
    (h : (sortOf sig t).any Ty.isScalar = true) :
    eval m t env = .scalar (eval m t env).asScalar := by
  simp only [Option.any_eq_true] at h
  obtain ⟨ty, hty, hs⟩ := h
  obtain ⟨s, hv, _⟩ := (eval_sorted m hEnv t hty).scalar_of hs
  simp [hv, Value.asScalar]

end Lemmas

/-- Reading a field of a value just built: `sel (c a₁ … aₙ) = aᵢ` -/
def dtCollapseSelector : RuleFn
  | sig, [], [.app (.field d c i) [.app (.ctor d' c') args]] =>
      match args[i]? with
      | some a =>
          if c' = c ∧ (sortOf sig a).any Ty.isScalar then
            some (.eq (.app (.field d c i) [.app (.ctor d' c') args]) a)
          else none
      | none => none
  | _, _, _ => none

theorem dtCollapseSelector_is_sound : Sound dtCollapseSelector := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold dtCollapseSelector at h
  split at h
  · rename_i d k i d' k' xs
    split at h
    · rename_i a ha
      split at h
      · simp only [Option.some.injEq] at h; subst h
        rename_i hcond
        obtain ⟨rfl, hsort⟩ := hcond
        simp only [holds_eq]
        rw [eval_of_scalar_sort hEnv hsort]
        simp [eval, evalList, evalList_eq_map, Head.meaning, ha]
      · simp at h
    · simp at h
  · simp at h

/-- The reads of a value's fields under constructor `c`, one per field. -/
def fieldReads (d c : Name) (x : Term) (n : Nat) : List Term :=
  (List.range n).map fun i => .app (.field d c i) [x]

/-- Being built by `c` is being `c` of your own fields: `is c x = (x = c (sel₁ x) … (selₙ x))` -/
def dtInst : RuleFn
  | sig, [], [.app (.isCtor d c) [x]] =>
      match sig.fieldsOf d c with
      | some tys =>
          if sortOf sig x = some (.data d) then
            some (.eq (.app (.isCtor d c) [x])
              (.eq x (.app (.ctor d c) (fieldReads d c x tys.length))))
          else none
      | none => none
  | _, _, _ => none

theorem scalars_length {C} {sig : Signature} {fs : List (Scalar C)} {tys : List Ty}
    (h : ScalarsHaveSorts sig fs tys) : fs.length = tys.length := by
  induction tys generalizing fs with
  | nil => cases h; rfl
  | cons _ _ ih =>
      cases h with
      | cons _ hrest => simp [ih hrest]

theorem dtInst_is_sound : Sound dtInst := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold dtInst at h
  split at h
  · rename_i d k x
    split at h
    · rename_i tys htys
      split at h
      · simp only [Option.some.injEq] at h; subst h
        rename_i hsort
        have hx := eval_sorted m hEnv x hsort
        obtain ⟨s, hv, hss⟩ := hx.scalar_of rfl
        cases hss with
        | @data _ k' fs tys' hk hfields =>
            simp only [holds_eq]
            by_cases hkk : k' = k
            · subst hkk
              rw [htys] at hk
              simp only [Option.some.injEq] at hk
              subst hk
              have hlen := scalars_length hfields
              have hreads : ((fieldReads d k' x tys.length).map (eval m · env)).map (·.asScalar) =
                  fs := by
                apply List.ext_getElem?
                intro i
                simp only [fieldReads, List.map_map, List.getElem?_map]
                by_cases hi : i < tys.length
                · have hfi : i < fs.length := by omega
                  simp [hi, hfi, eval, evalList, Head.meaning, hv, Value.asScalar]
                · have hfi : ¬ i < fs.length := by omega
                  simp [hi, Nat.le_of_not_lt hfi]
              simp [eval, evalList, Head.meaning, hv]
              rw [evalList_eq_map, hreads]
            · simp [eval, evalList, Head.meaning, hv, hkk]
      · simp at h
    · simp at h
  · simp at h

/-- The equations between two argument lists of one length. -/
def equationsBetween : List Term → List Term → Option (List Term)
  | [], [] => some []
  | a :: as, b :: bs => (equationsBetween as bs).map (.eq a b :: ·)
  | _, _ => none

/-- A constructor is injective: `(c a₁ … aₙ = c b₁ … bₙ) = (a₁ = b₁ ∧ … ∧ aₙ = bₙ)`, one equation
standing alone and none being `true`. -/
def dtConsEq : RuleFn
  | sig, [], [.eq (.app (.ctor d c) as) (.app (.ctor d' c') bs)] =>
      if d' = d ∧ c' = c ∧ (sortOf sig (.app (.ctor d c) as)).isSome ∧
          (sortOf sig (.app (.ctor d c) bs)).isSome then
        (equationsBetween as bs).map fun eqs =>
          .eq (.eq (.app (.ctor d c) as) (.app (.ctor d' c') bs))
            (match eqs with
             | [] => .true_
             | [e] => e
             | _ => .and eqs)
      else none
  | _, _, _ => none

section Injective

variable {sig : Signature} {m : Model sig} {env : Env m}

theorem args_scalar {tys : List Ty} {vs : List (Value m.carrier)}
    (hv : AllHaveSorts sig vs tys) (hs : tys.all Ty.isScalar = true) :
    (vs.map (·.asScalar)).map Value.scalar = vs := by
  induction hv with
  | nil => rfl
  | cons h _ ih =>
      simp only [List.all_cons, Bool.and_eq_true] at hs
      obtain ⟨s, rfl, _⟩ := h.scalar_of hs.1
      simp only [List.map_cons, ih hs.2]
      rfl

/-- The equations between two argument lists say their values are the same. -/
theorem holds_equationsBetween {as bs eqs : List Term}
    (he : equationsBetween as bs = some eqs) :
    (∀ e ∈ eqs, Holds m env e) ↔ as.map (eval m · env) = bs.map (eval m · env) := by
  induction as generalizing bs eqs with
  | nil =>
      cases bs with
      | nil => simp only [equationsBetween, Option.some.injEq] at he; subst he; simp
      | cons _ _ => simp [equationsBetween] at he
  | cons a as ih =>
      cases bs with
      | nil => simp [equationsBetween] at he
      | cons b bs =>
          simp only [equationsBetween, Option.map_eq_some_iff] at he
          obtain ⟨rest, hr, rfl⟩ := he
          simp only [List.mem_cons, forall_eq_or_imp, holds_eq, ih hr, List.map_cons,
            List.cons.injEq]

/-- A sorted constructor application has scalar arguments. -/
theorem scalars_of_sorted_ctor (hEnv : env.Sorted) {d c : Name} {ts : List Term}
    (h : (sortOf sig (.app (.ctor d c) ts)).isSome = true) :
    ((ts.map (eval m · env)).map (·.asScalar)).map Value.scalar = ts.map (eval m · env) := by
  simp only [sortOf_app, Option.isSome_iff_exists, Option.bind_eq_some_iff] at h
  obtain ⟨_, tys, hargs, hr⟩ := h
  simp only [Head.resultSort] at hr
  split at hr
  · rename_i hcond
    rw [← evalList_eq_map]
    exact args_scalar (evalList_sorted m hEnv ts hargs) hcond.2
  · simp at hr

end Injective

theorem dtConsEq_is_sound : Sound dtConsEq := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold dtConsEq at h
  split at h
  · rename_i d k as d' k' bs
    split at h
    · simp only [Option.map_eq_some_iff] at h
      obtain ⟨eqs, heqs, rfl⟩ := h
      rename_i hcond
      obtain ⟨rfl, rfl, hsa, hsb⟩ := hcond
      have hsa' := scalars_of_sorted_ctor (m := m) hEnv hsa
      have hsb' := scalars_of_sorted_ctor (m := m) hEnv hsb
      have hiff := holds_equationsBetween (m := m) (env := env) heqs
      obtain ⟨ty, hl, hr⟩ := sortOf_eq_inv hc
      obtain rfl := sortOf_eq_bool hl
      rw [holds_eq]
      apply value_eq_of_holds_iff m hEnv hl hr
      rw [holds_eq, eval_ctor, eval_ctor]
      simp only [Value.scalar.injEq, Scalar.data.injEq, true_and]
      have hscalars : ((as.map (eval m · env)).map (·.asScalar) =
          (bs.map (eval m · env)).map (·.asScalar)) ↔
          as.map (eval m · env) = bs.map (eval m · env) := by
        constructor
        · intro he
          rw [← hsa', ← hsb', he]
        · intro he; rw [he]
      rw [hscalars, ← hiff]
      split <;> simp
    · simp at h
  · simp at h

end Checker
