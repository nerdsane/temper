import Checker.Rules.Clauses
import Checker.Rules.Evaluate

/-!
# Datatypes

A value of a datatype is built by a constructor over its fields' values, a map included. Which
constructor it was built by, and its fields, say everything about it. Each row but `dt_split` is given
the equation it states.
-/

namespace Checker

section Lemmas

variable {sig : Signature} {m : Model sig} {env : Env m}

@[simp] theorem eval_ctor (d c : Name) (args : List Term) :
    eval m (.app (.ctor d c) args) env = .data c (args.map (eval m · env)) := by
  simp [eval, evalList_eq_map, Head.meaning]

end Lemmas

/-- `(is c₀ x) ∨ … ∨ (is cₙ x)`, over a datatype's constructors -/
def dtSplit : RuleFn
  | sig, _, [t] =>
      match sortOf sig t with
      | some (.data d) => some (clauseOf ((sig.ctorsOf d).map fun c => .app (.isCtor d c.1) [t]))
      | _ => none
  | _, _, _ => none

theorem dtSplit_is_sound : Sound dtSplit := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold dtSplit at h
  split at h
  · rename_i t
    split at h
    · rename_i d hsort
      simp only [Option.some.injEq] at h; subst h
      rw [holds_clauseOf]
      have hv := eval_sorted m hEnv t hsort
      generalize hval : eval m t env = v at hv
      cases hv with
      | @data _ k fs tys hk _ =>
          have hq := mem_ctors_of_fields hk
          refine ⟨.app (.isCtor d k) [t], List.mem_map.2 ⟨(k, tys), hq, rfl⟩, ?_⟩
          simp [Holds, eval, evalList, Head.meaning, hval]
    · simp at h
  · simp at h

/-- The reads of a value's fields under constructor `c`, one per field. -/
def fieldReads (d c : Name) (x : Term) (n : Nat) : List Term :=
  (List.range n).map fun i => .app (.field d c i) [x]

/-- Being built by `c` is being `c` of your own fields: `is c x = (x = c (sel₁ x) … (selₙ x))` -/
def dtInst : RuleFn
  | sig, _, [.eq (.app (.isCtor d c) [x]) r] =>
      match sig.fieldsOf d c with
      | some tys =>
          if sortOf sig x = some (.data d) ∧
              r = .eq x (.app (.ctor d c) (fieldReads d c x tys.length)) then
            some (.eq (.app (.isCtor d c) [x]) r)
          else none
      | none => none
  | _, _, _ => none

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
        generalize hval : eval m x env = v at hx
        cases hx with
        | @data _ k' fs tys' hk hfields =>
            simp only [holds_eq]
            by_cases hkk : k' = k
            · subst hkk
              rw [htys] at hk
              simp only [Option.some.injEq] at hk
              subst hk
              have hlen := hfields.length_eq
              have hreads : (fieldReads d k' x tys.length).map (eval m · env) = fs := by
                apply List.ext_getElem?
                intro i
                simp only [fieldReads, List.map_map, List.getElem?_map]
                by_cases hi : i < tys.length
                · have hfi : i < fs.length := by omega
                  simp [hi, hfi, eval, evalList, Head.meaning, hval]
                · have hfi : ¬ i < fs.length := by omega
                  simp [hi, Nat.le_of_not_lt hfi]
              simp [eval, evalList, Head.meaning, hval]
              rw [evalList_eq_map, hreads]
            · simp [eval, evalList, Head.meaning, hval, hkk]
      · simp at h
    · simp at h
  · simp at h

/-- Reading a field of a value just built: `sel (c a₁ … aₙ) = aᵢ` -/
def dtCollapseSelector : RuleFn
  | _, _, [.eq (.app (.field d c i) [.app (.ctor d' c') args]) a] =>
      if args[i]? = some a ∧ c' = c then
        some (.eq (.app (.field d c i) [.app (.ctor d' c') args]) a)
      else none
  | _, _, _ => none

theorem dtCollapseSelector_is_sound : Sound dtCollapseSelector := by
  open_rule dtCollapseSelector
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i xs a hcond
    obtain ⟨ha, rfl⟩ := hcond
    simp [eval, evalList, evalList_eq_map, Head.meaning, ha]
  · simp at h

/-- Testing a value just built: `is c (d t₀ … tₙ)` is whether `c` and `d` are one constructor -/
def dtCollapseTester : RuleFn
  | _, _, [.eq (.app (.isCtor d c) [.app (.ctor d' k) args]) (.bool b)] =>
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
  | _, _, [.eq (.eq (.app (.ctor d c) as) (.app (.ctor d' c') bs)) r] =>
      if d' = d ∧ c' = c then
        match equationsBetween as bs with
        | some eqs =>
            if andOf eqs = r then
              some (.eq (.eq (.app (.ctor d c) as) (.app (.ctor d' c') bs)) r)
            else none
        | none => none
      else none
  | _, _, _ => none

/-- The equations between two argument lists say their values are the same. -/
theorem holds_equationsBetween {sig : Signature} {m : Model sig} {env : Env m} {as bs eqs : List Term}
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

theorem dtConsEq_is_sound : Sound dtConsEq := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold dtConsEq at h
  split at h
  · rename_i d k as d' k' bs r
    split at h
    · rename_i hcond
      obtain ⟨rfl, rfl⟩ := hcond
      split at h
      · rename_i eqs heqs
        split at h
        · simp only [Option.some.injEq] at h; subst h
          rename_i hr; subst hr
          have hiff := holds_equationsBetween (m := m) (env := env) heqs
          obtain ⟨ty, hl, hrs⟩ := sortOf_eq_inv hc
          obtain rfl := sortOf_eq_bool hl
          rw [holds_eq]
          apply value_eq_of_holds_iff m hEnv hl hrs
          rw [holds_eq, eval_ctor, eval_ctor, holds_andOf, hiff]
          simp
        · simp at h
      · simp at h
    · simp at h
  · simp at h

/-- Values that differ aren't equal: `(t = s) = false` -/
def dtConsEqClash : RuleFn
  | _, _, [.eq (.eq t s) .false_] =>
      if areDistinct t s then some (.eq (.eq t s) .false_) else none
  | _, _, _ => none

theorem dtConsEqClash_is_sound : Sound dtConsEqClash := by
  open_rule dtConsEqClash
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i t s hd
    simp [values_differ (m := m) (env := env) hd]
  · simp at h

end Checker
