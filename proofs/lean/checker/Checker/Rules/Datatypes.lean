import Checker.Rules.Clauses
import Checker.Rules.Evaluate

/-!
# Datatypes

A value of a datatype is built by a constructor over scalars. Which constructor it was built by, and
its fields, say everything about it. Each row but `dt_split` is given the equation it states.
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

/-- `(is c₀ x) ∨ … ∨ (is cₙ x)`, over a datatype's constructors -/
def dtSplit : RuleFn
  | sig, [], [t] =>
      match sortOf sig t with
      | some (.data d) => some (clauseOf ((sig.ctorsOf d).map fun c => .app (.isCtor d c.1) [t]))
      | _ => none
  | _, _, _ => none

theorem mem_ctors_of_fields {sig : Signature} {d c : Name} {tys : List Ty}
    (h : sig.fieldsOf d c = some tys) : ∃ p ∈ sig.ctorsOf d, p.1 = c := by
  have hl := h
  simp only [Signature.fieldsOf] at hl
  generalize sig.ctorsOf d = l at hl
  induction l with
  | nil => simp at hl
  | cons p rest ih =>
      simp only [List.lookup] at hl
      split at hl
      · rename_i he
        simp only [beq_iff_eq] at he
        exact ⟨p, by simp, he.symm⟩
      · obtain ⟨q, hq, hc⟩ := ih hl
        exact ⟨q, by simp [hq], hc⟩

theorem dtSplit_is_sound : Sound dtSplit := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold dtSplit at h
  split at h
  · rename_i t
    split at h
    · rename_i d hsort
      simp only [Option.some.injEq] at h; subst h
      rw [holds_clauseOf]
      obtain ⟨s, hv, hss⟩ := (eval_sorted m hEnv t hsort).scalar_of rfl
      cases hss with
      | @data _ k fs tys hk _ =>
          obtain ⟨q, hq, rfl⟩ := mem_ctors_of_fields hk
          refine ⟨.app (.isCtor d q.1) [t], List.mem_map_of_mem hq, ?_⟩
          simp [Holds, eval, evalList, Head.meaning, hv]
    · simp at h
  · simp at h

/-- The reads of a value's fields under constructor `c`, one per field. -/
def fieldReads (d c : Name) (x : Term) (n : Nat) : List Term :=
  (List.range n).map fun i => .app (.field d c i) [x]

/-- Being built by `c` is being `c` of your own fields: `is c x = (x = c (sel₁ x) … (selₙ x))` -/
def dtInst : RuleFn
  | sig, [], [.eq (.app (.isCtor d c) [x]) r] =>
      match sig.fieldsOf d c with
      | some tys =>
          if sortOf sig x = some (.data d) ∧
              r = .eq x (.app (.ctor d c) (fieldReads d c x tys.length)) then
            some (.eq (.app (.isCtor d c) [x]) r)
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
  · rename_i d k x r
    split at h
    · rename_i tys htys
      split at h
      · simp only [Option.some.injEq] at h; subst h
        rename_i hcond
        obtain ⟨hsort, rfl⟩ := hcond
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

/-- Reading a field of a value just built: `sel (c a₁ … aₙ) = aᵢ` -/
def dtCollapseSelector : RuleFn
  | sig, [], [.eq (.app (.field d c i) [.app (.ctor d' c') args]) a] =>
      if args[i]? = some a ∧ c' = c ∧ (sortOf sig a).any Ty.isScalar then
        some (.eq (.app (.field d c i) [.app (.ctor d' c') args]) a)
      else none
  | _, _, _ => none

theorem dtCollapseSelector_is_sound : Sound dtCollapseSelector := by
  open_rule dtCollapseSelector
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i xs a hcond
    obtain ⟨ha, rfl, hsort⟩ := hcond
    simp only [holds_eq]
    rw [eval_of_scalar_sort hEnv hsort]
    simp [eval, evalList, evalList_eq_map, Head.meaning, ha]
  · simp at h

/-- Testing a value just built: `is c (d t₀ … tₙ)` is whether `c` and `d` are one constructor -/
def dtCollapseTester : RuleFn
  | _, [], [.eq (.app (.isCtor d c) [.app (.ctor d' k) args]) (.bool b)] =>
      if b = decide (k = c) then
        some (.eq (.app (.isCtor d c) [.app (.ctor d' k) args]) (.bool b))
      else none
  | _, _, _ => none

theorem dtCollapseTester_is_sound : Sound dtCollapseTester := by
  open_rule dtCollapseTester
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i hb
    subst hb
    simp [eval, evalList, evalList_eq_map, Head.meaning]
  · simp at h

/-- The equations between two argument lists of one length. -/
def equationsBetween : List Term → List Term → Option (List Term)
  | [], [] => some []
  | a :: as, b :: bs => (equationsBetween as bs).map (.eq a b :: ·)
  | _, _ => none

/-- A constructor is injective: `(c a₁ … aₙ = c b₁ … bₙ) = (a₁ = b₁ ∧ … ∧ aₙ = bₙ)`, one equation
standing alone and none being `true`. -/
def dtConsEq : RuleFn
  | sig, [], [.eq (.eq (.app (.ctor d c) as) (.app (.ctor d' c') bs)) r] =>
      if d' = d ∧ c' = c ∧ (sortOf sig (.app (.ctor d c) as)).isSome ∧
          (sortOf sig (.app (.ctor d c) bs)).isSome then
        match equationsBetween as bs with
        | some eqs =>
            if andOf eqs = r then
              some (.eq (.eq (.app (.ctor d c) as) (.app (.ctor d' c') bs)) r)
            else none
        | none => none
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
  · rename_i d k as d' k' bs r
    split at h
    · rename_i hcond
      obtain ⟨rfl, rfl, hsa, hsb⟩ := hcond
      split at h
      · rename_i eqs heqs
        split at h
        · simp only [Option.some.injEq] at h; subst h
          rename_i hr; subst hr
          have hsa' := scalars_of_sorted_ctor (m := m) hEnv hsa
          have hsb' := scalars_of_sorted_ctor (m := m) hEnv hsb
          have hiff := holds_equationsBetween (m := m) (env := env) heqs
          obtain ⟨ty, hl, hrs⟩ := sortOf_eq_inv hc
          obtain rfl := sortOf_eq_bool hl
          rw [holds_eq]
          apply value_eq_of_holds_iff m hEnv hl hrs
          rw [holds_eq, eval_ctor, eval_ctor, holds_andOf, hiff]
          simp only [Value.scalar.injEq, Scalar.data.injEq, true_and]
          constructor
          · intro he
            rw [← hsa', ← hsb', he]
          · intro he; rw [he]
        · simp at h
      · simp at h
    · simp at h
  · simp at h

/-- Values that differ aren't equal: `(t = s) = false` -/
def dtConsEqClash : RuleFn
  | _, [], [.eq (.eq t s) .false_] =>
      if areDistinct t s then some (.eq (.eq t s) .false_) else none
  | _, _, _ => none

theorem dtConsEqClash_is_sound : Sound dtConsEqClash := by
  open_rule dtConsEqClash
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i t s hd
    obtain ⟨sa, sb, ha, hb, hne⟩ := scalars_differ (m := m) (env := env) hd
    have hne' : eval m t env ≠ eval m s env := by rw [ha, hb]; simpa using hne
    simp [hne']
  · simp at h

end Checker
