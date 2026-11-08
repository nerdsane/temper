import Checker.Meaning

/-!
# Sort checking

`sortOf` is the checker's sort check. `eval_sorted` says it is right: a term the check gives
sort `s` evaluates to a value of sort `s`. The checker refuses any formula that is not
Bool-sorted, and a rule that needs a side's value to be of the right kind reads it off this
check.
-/

namespace Checker

namespace Head

/-- The sort of an application, from the sorts of its arguments. -/
def resultSort (sig : Signature) : Head → List Ty → Option Ty
  | .not, [.bool] => some .bool
  | .and, tys | .or, tys => if tys.all (· == .bool) then some .bool else none
  | .implies, [.bool, .bool] | .xor, [.bool, .bool] => some .bool
  | .eq, [a, b] => if a = b then some .bool else none
  | .distinct, a :: tys => if tys.all (· == a) then some .bool else none
  | .purify, [a] => some a
  | .ite, [.bool, a, b] => if a = b then some a else none
  | .add, tys | .mul, tys => if tys.all (· == .int) then some .int else none
  | .sub, [.int, .int] => some .int
  | .neg, [.int] => some .int
  | .lt, [.int, .int] | .le, [.int, .int] | .gt, [.int, .int] | .ge, [.int, .int] => some .bool
  | .select, [.map k v, i] => if k.isScalar ∧ i = k then some v else none
  | .store, [.map k v, i, e] => if k.isScalar ∧ i = k ∧ e = v then some (.map k v) else none
  | .symbol f, tys =>
      match sig.symbolOf f with
      | some (params, r) => if params = tys then some r else none
      | none => none
  | .ctor d c, tys =>
      if sig.fieldsOf d c = some tys ∧ tys.all Ty.isScalar then some (.data d) else none
  | .isCtor d c, [.data d'] => if d' = d ∧ (sig.fieldsOf d c).isSome then some .bool else none
  | .field d c i, [.data d'] =>
      match (sig.fieldsOf d c).bind (·[i]?) with
      | some t => if d' = d ∧ sig.declared t then some t else none
      | none => none
  | _, _ => none

end Head

mutual
  /-- The sort of a term, or `none` if it is ill-sorted. -/
  def sortOf (sig : Signature) : Term → Option Ty
    | .var v => if sig.declared v.ty then some v.ty else none
    | .bool _ => some .bool
    | .int _ => some .int
    | .app h args => (sortsOf sig args).bind (Head.resultSort sig h)
    | .bind q v body =>
        if sig.declared v.ty ∧ sortOf sig body = some .bool then
          match q with
          | .choose => some v.ty
          | _ => some .bool
        else none

  def sortsOf (sig : Signature) : List Term → Option (List Ty)
    | [] => some []
    | t :: ts =>
        match sortOf sig t, sortsOf sig ts with
        | some s, some ss => some (s :: ss)
        | _, _ => none
end

section Soundness

variable {sig : Signature}

theorem sortOf_var (v : Var) : sortOf sig (.var v) =
    if sig.declared v.ty then some v.ty else none := by simp [sortOf]
theorem sortOf_app (h : Head) (args : List Term) :
    sortOf sig (.app h args) = (sortsOf sig args).bind (Head.resultSort sig h) := by simp [sortOf]
theorem sortsOf_nil : sortsOf sig [] = some [] := by simp [sortsOf]
theorem sortsOf_cons (t : Term) (ts : List Term) : sortsOf sig (t :: ts) =
    match sortOf sig t, sortsOf sig ts with
    | some s, some ss => some (s :: ss)
    | _, _ => none := by simp [sortsOf]

/-- A value of a scalar sort is a scalar of that sort. -/
theorem HasSort.scalar_of {C} {v : Value C} {t : Ty} (h : HasSort sig v t)
    (ht : t.isScalar = true) : ∃ s, v = .scalar s ∧ ScalarHasSort sig s t := by
  cases h with
  | scalar hs => exact ⟨_, rfl, hs⟩
  | map _ => simp [Ty.isScalar] at ht

theorem HasSort.bool_of {C} {v : Value C} (h : HasSort sig v .bool) : ∃ b, v = .ofBool b := by
  cases h with
  | scalar hs => cases hs; exact ⟨_, rfl⟩

theorem HasSort.int_of {C} {v : Value C} (h : HasSort sig v .int) : ∃ n, v = .ofInt n := by
  cases h with
  | scalar hs => cases hs; exact ⟨_, rfl⟩

/-- The fields of a constructor's value have the sorts the constructor declares. -/
theorem scalars_of_all_scalar {C} {vs : List (Value C)} {tys : List Ty}
    (h : AllHaveSorts sig vs tys) (ht : tys.all Ty.isScalar = true) :
    ScalarsHaveSorts sig (vs.map (·.asScalar)) tys := by
  induction h with
  | nil => exact .nil
  | cons hv _ ih =>
      simp only [List.all_cons, Bool.and_eq_true] at ht
      obtain ⟨s, rfl, hs⟩ := hv.scalar_of ht.1
      exact .cons hs (ih ht.2)

theorem scalars_getElem {C} {fs : List (Scalar C)} {tys : List Ty}
    (h : ScalarsHaveSorts sig fs tys) {i : Nat} {t : Ty} (hi : tys[i]? = some t) :
    ∃ s, fs[i]? = some s ∧ ScalarHasSort sig s t := by
  induction tys generalizing fs i with
  | nil => simp at hi
  | cons _ _ ih =>
      cases h with
      | cons hs hrest =>
          cases i with
          | zero => simp at hi; subst hi; exact ⟨_, by simp, hs⟩
          | succ i => simpa using ih hrest (by simpa using hi)

/-- Each head turns arguments of the right sorts into a value of its result sort. -/
theorem meaning_sorted (m : Model sig) {h : Head} {vs : List (Value m.carrier)}
    {tys : List Ty} {s : Ty} (hr : Head.resultSort sig h tys = some s)
    (hv : AllHaveSorts sig vs tys) : HasSort sig (Head.meaning m h vs) s := by
  have sb (b : Bool) : HasSort sig (Value.ofBool b : Value m.carrier) .bool := .scalar (.bool b)
  have si (n : Int) : HasSort sig (Value.ofInt n : Value m.carrier) .int := .scalar (.int n)
  cases h with
  | list => simp [Head.resultSort] at hr
  | symbol f =>
      simp only [Head.resultSort] at hr
      split at hr
      · rename_i params r hsym
        split at hr
        · simp only [Option.some.injEq] at hr; subst hr
          rename_i he; subst he
          exact m.interp_sorted f _ _ vs hsym hv
        · simp at hr
      · simp at hr
  | and | or =>
      simp only [Head.resultSort] at hr
      split at hr <;> simp at hr
      subst hr; simp only [Head.meaning]; exact sb _
  | add | mul =>
      simp only [Head.resultSort] at hr
      split at hr <;> simp at hr
      subst hr; simp only [Head.meaning]; exact si _
  | ctor d c =>
      simp only [Head.resultSort] at hr
      split at hr
      · rename_i hc
        simp only [Option.some.injEq] at hr; subst hr
        exact .scalar (.data hc.1 (scalars_of_all_scalar hv hc.2))
      · simp at hr
  | not =>
      cases hv with
      | nil => simp [Head.resultSort] at hr
      | cons h1 hrest =>
        cases hrest with
        | cons _ _ => simp [Head.resultSort] at hr
        | nil =>
          rename_i t
          cases t <;> simp [Head.resultSort] at hr
          subst hr; simp only [Head.meaning]; exact sb _
  | distinct =>
      match vs, tys, hv with
      | [], _, .nil => simp [Head.resultSort] at hr
      | _ :: _, _ :: _, _ =>
          simp only [Head.resultSort] at hr
          split at hr <;> simp at hr
          subst hr; simp only [Head.meaning]; exact sb _
  | purify =>
      match vs, tys, hv with
      | [a], [ta], .cons ha .nil =>
          simp only [Head.resultSort, Option.some.injEq] at hr
          subst hr; simp only [Head.meaning]; exact ha
      | [], _, .nil => simp [Head.resultSort] at hr
      | _ :: _ :: _, _ :: _ :: _, _ => simp [Head.resultSort] at hr
  | implies | xor | sub | lt | le | gt | ge =>
      match vs, tys, hv with
      | [a, b], [ta, tb], _ =>
          cases ta <;> cases tb <;> simp [Head.resultSort] at hr <;> subst hr <;>
            simp only [Head.meaning] <;> first | exact sb _ | exact si _
      | [], _, .nil => simp [Head.resultSort] at hr
      | [_], _, .cons _ .nil => simp [Head.resultSort] at hr
      | _ :: _ :: _ :: _, _ :: _ :: _ :: _, _ => simp [Head.resultSort] at hr
  | neg =>
      match vs, tys, hv with
      | [a], [ta], _ =>
          cases ta <;> simp [Head.resultSort] at hr
          subst hr; simp only [Head.meaning]; exact si _
      | [], _, .nil => simp [Head.resultSort] at hr
      | _ :: _ :: _, _ :: _ :: _, _ => simp [Head.resultSort] at hr
  | eq =>
      match vs, tys, hv with
      | [a, b], [ta, tb], _ =>
          simp [Head.resultSort] at hr
          obtain ⟨_, rfl⟩ := hr
          simp only [Head.meaning]; exact sb _
      | [], _, .nil => simp [Head.resultSort] at hr
      | [_], _, .cons _ .nil => simp [Head.resultSort] at hr
      | _ :: _ :: _ :: _, _ :: _ :: _ :: _, _ => simp [Head.resultSort] at hr
  | ite =>
      match vs, tys, hv with
      | [c, a, b], [tc, ta, tb], .cons _ (.cons ha (.cons hb .nil)) =>
          cases tc <;> simp [Head.resultSort] at hr
          obtain ⟨rfl, rfl⟩ := hr
          simp only [Head.meaning]
          split <;> assumption
      | [], _, .nil => simp [Head.resultSort] at hr
      | [_], _, .cons _ .nil => simp [Head.resultSort] at hr
      | [_, _], _, .cons _ (.cons _ .nil) => simp [Head.resultSort] at hr
      | _ :: _ :: _ :: _ :: _, _ :: _ :: _ :: _ :: _, _ => simp [Head.resultSort] at hr
  | select =>
      match vs, tys, hv with
      | [a, i], [ta, ti], .cons ha (.cons hi .nil) =>
          cases ta <;> simp [Head.resultSort] at hr
          obtain ⟨⟨_, rfl⟩, rfl⟩ := hr
          simp only [Head.meaning]
          cases ha with
          | scalar hs => cases hs
          | map he =>
              obtain ⟨k, rfl, hk⟩ := hi.scalar_of ‹_›
              exact he _ hk
      | [], _, .nil => simp [Head.resultSort] at hr
      | [_], _, .cons _ .nil => simp [Head.resultSort] at hr
      | _ :: _ :: _ :: _, _ :: _ :: _ :: _, _ =>
          simp [Head.resultSort] at hr
  | store =>
      match vs, tys, hv with
      | [a, i, e], [ta, ti, te], .cons ha (.cons hi (.cons he .nil)) =>
          cases ta <;> simp [Head.resultSort] at hr
          obtain ⟨⟨_, rfl, rfl⟩, rfl⟩ := hr
          simp only [Head.meaning]
          cases ha with
          | scalar hs => cases hs
          | map hentries =>
              refine .map fun k hk => ?_
              split
              · exact he
              · exact hentries k hk
      | [], _, .nil => simp [Head.resultSort] at hr
      | [_], _, .cons _ .nil => simp [Head.resultSort] at hr
      | [_, _], _, .cons _ (.cons _ .nil) => simp [Head.resultSort] at hr
      | _ :: _ :: _ :: _ :: _, _ :: _ :: _ :: _ :: _, _ => simp [Head.resultSort] at hr
  | isCtor d c =>
      match vs, tys, hv with
      | [a], [ta], .cons ha .nil =>
          cases ta <;> simp [Head.resultSort] at hr
          obtain ⟨_, rfl⟩ := hr
          obtain ⟨s, rfl, hs⟩ := ha.scalar_of rfl
          cases hs
          simp only [Head.meaning]; exact sb _
      | [], _, .nil => simp [Head.resultSort] at hr
      | _ :: _ :: _, _ :: _ :: _, _ => simp [Head.resultSort] at hr
  | field d c i =>
      match vs, tys, hv with
      | [a], [ta], .cons ha .nil =>
          cases ta <;> simp [Head.resultSort] at hr
          rename_i d'
          split at hr
          · rename_i t hfield
            simp at hr
            obtain ⟨⟨rfl, hdecl⟩, rfl⟩ := hr
            obtain ⟨sc, rfl, hs⟩ := ha.scalar_of rfl
            have hfs : Head.fieldSort sig d' c i = t := by simp [Head.fieldSort, hfield]
            cases hs with
            | @data _ c' fs ctys hc hfields =>
                simp only [Head.meaning]
                by_cases hcc : c' = c
                · subst hcc
                  simp only [Option.bind_eq_some_iff] at hfield
                  obtain ⟨ftys, hf, hi⟩ := hfield
                  rw [hc] at hf; simp only [Option.some.injEq] at hf; subst hf
                  obtain ⟨sf, hsf, hsort⟩ := scalars_getElem hfields hi
                  simp only [decide_true, hsf]
                  exact .scalar hsort
                · simp only [hcc, decide_false]
                  rw [hfs]
                  exact m.someValue_sorted _ hdecl
          · simp at hr
      | [], _, .nil => simp [Head.resultSort] at hr
      | _ :: _ :: _, _ :: _ :: _, _ => simp [Head.resultSort] at hr

mutual
  /-- The sort check is right: a term of sort `s` evaluates to a value of sort `s`. -/
  theorem eval_sorted (m : Model sig) {env : Env m} (hEnv : env.Sorted) :
      ∀ (t : Term) {s : Ty}, sortOf sig t = some s → HasSort sig (eval m t env) s
    | .var v, s, h => by
        simp only [sortOf] at h
        split at h
        · simp only [Option.some.injEq] at h; subst h
          simpa using hEnv v ‹_›
        · simp at h
    | .bool _, s, h => by
        simp only [sortOf, Option.some.injEq] at h; subst h; exact .scalar (.bool _)
    | .int _, s, h => by
        simp only [sortOf, Option.some.injEq] at h; subst h; exact .scalar (.int _)
    | .app h args, s, hs => by
        simp only [sortOf, Option.bind_eq_some_iff] at hs
        obtain ⟨tys, hargs, hr⟩ := hs
        simp only [eval]
        exact meaning_sorted m hr (evalList_sorted m hEnv args hargs)
    | .bind q v body, s, hs => by
        simp only [sortOf] at hs
        split at hs
        · rename_i hc
          simp only [eval]
          cases q with
          | forall_ | exists_ =>
              simp only [Option.some.injEq] at hs; subst hs
              simp only [binderMeaning]; exact .scalar (.bool _)
          | choose =>
              simp only [Option.some.injEq] at hs; subst hs
              simp only [binderMeaning]
              split
              · rename_i hw; exact (Classical.choose_spec hw).1
              · exact m.someValue_sorted _ (by simpa using hc.1)
        · simp at hs

  theorem evalList_sorted (m : Model sig) {env : Env m} (hEnv : env.Sorted) :
      ∀ (ts : List Term) {ss : List Ty}, sortsOf sig ts = some ss →
        AllHaveSorts sig (evalList m ts env) ss
    | [], ss, h => by
        simp only [sortsOf, Option.some.injEq] at h; subst h; exact .nil
    | t :: ts, ss, h => by
        simp only [sortsOf] at h
        split at h
        · rename_i s' ss' h1 h2
          simp only [Option.some.injEq] at h; subst h
          exact .cons (eval_sorted m hEnv t h1) (evalList_sorted m hEnv ts h2)
        · simp at h
end

/-- A term of sort Bool evaluates to a Boolean. -/
theorem eval_bool_of_sort (m : Model sig) {env : Env m} (hEnv : env.Sorted) {t : Term}
    (h : sortOf sig t = some .bool) : eval m t env = .ofBool (eval m t env).asBool := by
  obtain ⟨b, hb⟩ := (eval_sorted m hEnv t h).bool_of
  simp [hb]

theorem eval_true_of_holds (m : Model sig) {env : Env m} (hEnv : env.Sorted) {t : Term}
    (hs : sortOf sig t = some .bool) (h : Holds m env t) : eval m t env = .ofBool true := by
  rw [eval_bool_of_sort m hEnv hs]; simp only [Holds] at h; simp [h]

theorem eval_false_of_not_holds (m : Model sig) {env : Env m} (hEnv : env.Sorted) {t : Term}
    (hs : sortOf sig t = some .bool) (h : ¬ Holds m env t) : eval m t env = .ofBool false := by
  rw [eval_bool_of_sort m hEnv hs]; simp only [Holds, Bool.not_eq_true] at h; simp [h]

/-- A term of sort Int evaluates to an integer. -/
theorem eval_int_of_sort (m : Model sig) {env : Env m} (hEnv : env.Sorted) {t : Term}
    (h : sortOf sig t = some .int) : eval m t env = .ofInt (eval m t env).asInt := by
  obtain ⟨n, hn⟩ := (eval_sorted m hEnv t h).int_of
  simp [hn]

/-- Both sides of a well-sorted equation have one sort. -/
theorem sortOf_eq_inv {a b : Term} {s : Ty} (h : sortOf sig (.eq a b) = some s) :
    ∃ t, sortOf sig a = some t ∧ sortOf sig b = some t := by
  cases ha : sortOf sig a <;> cases hb : sortOf sig b <;>
    simp [sortOf_app, sortsOf_cons, sortsOf_nil, ha, hb, Head.resultSort] at h
  rename_i s1 s2
  exact ⟨s1, rfl, by rw [h.1]⟩

/-- An equation is Bool-sorted if it is sorted at all. -/
theorem sortOf_eq_bool {a b : Term} {s : Ty} (h : sortOf sig (.eq a b) = some s) : s = .bool := by
  cases ha : sortOf sig a <;> cases hb : sortOf sig b <;>
    simp [sortOf_app, sortsOf_cons, sortsOf_nil, ha, hb, Head.resultSort] at h
  exact h.2.symm

/-- A `forall` or `exists` is Bool-sorted if it is sorted at all. -/
theorem sortOf_forall_inv {x : Var} {b : Term} {s : Ty} (h : sortOf sig (.forall_ x b) = some s) :
    s = .bool := by
  unfold sortOf at h
  by_cases hc : sig.declared x.ty = true ∧ sortOf sig b = some .bool
  · simpa [hc] using h.symm
  · simp [hc] at h

/-- Two terms of one sort, one of them Bool-sorted, have Bool values, so they are equal when
they hold together. -/
theorem value_eq_of_holds_iff (m : Model sig) {env : Env m} (hEnv : env.Sorted) {a b : Term}
    (ha : sortOf sig a = some .bool) (hb : sortOf sig b = some .bool)
    (h : Holds m env a ↔ Holds m env b) : eval m a env = eval m b env := by
  rw [eval_bool_of_sort m hEnv ha, eval_bool_of_sort m hEnv hb]
  simp only [Holds] at h
  cases h1 : (eval m a env).asBool <;> cases h2 : (eval m b env).asBool <;> simp_all

end Soundness

end Checker
