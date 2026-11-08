import Checker.Sorts

/-!
# Substitution

`subst` puts terms in for variables, all at once, as the Rust terms' `substitute` does. It refuses to
capture: where a term being put in would fall under a binder of one of its own free variables it gives
`none`, so a rule built on it fails instead of changing what the formula says. `eval_subst` says putting
terms in is the same as evaluating with the variables standing for those terms' values.
-/

namespace Checker

open Classical

/-- What each variable is replaced by. Where one is named twice the first counts. -/
abbrev Subst := List (Var × Term)

namespace Term

mutual
  /-- Put the terms in for the free occurrences of their variables, or `none` if one would be
  captured. A witness is closed and stays as it is. -/
  def subst (σ : Subst) : Term → Option Term
    | .var v => some ((σ.lookup v).getD (.var v))
    | .bool b => some (.bool b)
    | .int n => some (.int n)
    | .app h args => (substList σ args).map (.app h)
    | .quant q vs body =>
        let inner := σ.filter fun p => !vs.contains p.1
        if inner.any (fun p => hasFree p.1 body && vs.any (fun v => hasFree v p.2)) then none
        else (subst inner body).map (.quant q vs)
    | .witness of i => some (.witness of i)

  def substList (σ : Subst) : List Term → Option (List Term)
    | [] => some []
    | t :: ts =>
        match subst σ t, substList σ ts with
        | some t', some ts' => some (t' :: ts')
        | _, _ => none
end

end Term

section Lemmas

variable {sig : Signature} {m : Model sig}

/-! ## Environments -/

@[simp] theorem Env.set_same (env : Env m) (x : Var) (a : Value m.carrier) :
    env.set x a x = a := by simp [Env.set]

theorem Env.set_other (env : Env m) {x v : Var} (a : Value m.carrier) (h : v ≠ x) :
    env.set x a v = env v := by simp [Env.set, h]

/-- Giving a variable a value of its sort keeps an environment sorted. -/
theorem Env.Sorted.set {env : Env m} (hEnv : env.Sorted) {x : Var} {a : Value m.carrier}
    (ha : m.Sorted a x.ty) : (env.set x a).Sorted := by
  intro v hv
  by_cases h : v = x
  · subst h; simpa using ha
  · rw [Env.set_other _ _ h]; exact hEnv v hv

/-- A variable not given a value keeps its own. -/
theorem Env.setAll_not_mem (env : Env m) {x : Var} : ∀ {vs : List Var} {as : List (Value m.carrier)},
    x ∉ vs → env.setAll vs as x = env x
  | [], _, _ | _ :: _, [], _ => rfl
  | v :: vs, a :: as, h => by
      simp only [List.mem_cons, not_or] at h
      simp only [Env.setAll]
      rw [Env.set_other _ _ h.1]
      exact Env.setAll_not_mem env h.2

/-- What a variable given a value holds doesn't depend on where it started. -/
theorem Env.setAll_mem (e₁ e₂ : Env m) {x : Var} :
    ∀ {vs : List Var} {as : List (Value m.carrier)}, as.length = vs.length → x ∈ vs →
      e₁.setAll vs as x = e₂.setAll vs as x
  | [], _, _, h => by simp at h
  | _ :: _, [], hl, _ => by simp at hl
  | v :: vs, a :: as, hl, h => by
      simp only [Env.setAll]
      by_cases hx : x = v
      · subst hx; simp
      · rw [Env.set_other _ _ hx, Env.set_other _ _ hx]
        simp only [List.length_cons, Nat.add_right_cancel_iff] at hl
        simp only [List.mem_cons, hx, false_or] at h
        exact Env.setAll_mem e₁ e₂ hl h

/-- Giving each variable a value of its sort keeps an environment sorted. -/
theorem Env.Sorted.setAll {env : Env m} (hEnv : env.Sorted) :
    ∀ {vs : List Var} {as : List (Value m.carrier)}, m.AllSorted as (vs.map (·.ty)) →
      (env.setAll vs as).Sorted
  | [], [], _ => hEnv
  | [], _ :: _, h => by cases h
  | _ :: _, [], h => by cases h
  | _ :: _, _ :: _, .cons ha hs => (Env.Sorted.setAll hEnv hs).set ha

theorem AllSorted.length_eq {vs : List Var} {as : List (Value m.carrier)}
    (h : m.AllSorted as (vs.map (·.ty))) : as.length = vs.length := by
  simpa using AllHaveSorts.length_eq h

/-! ## What a term's value depends on -/

/-- A quantifier's meaning depends on its body only at values of its variables' sorts. -/
theorem quantMeaning_congr (q : Quantifier) (vs : List Var)
    {f g : List (Value m.carrier) → Value m.carrier}
    (h : ∀ as, m.AllSorted as (vs.map (·.ty)) → f as = g as) :
    quantMeaning m q vs f = quantMeaning m q vs g := by
  cases q with
  | forall_ =>
      simp only [quantMeaning]
      congr 2
      apply propext
      exact ⟨fun hf a hs => h a hs ▸ hf a hs, fun hg a hs => (h a hs).symm ▸ hg a hs⟩
  | exists_ =>
      simp only [quantMeaning]
      congr 2
      apply propext
      exact ⟨fun ⟨a, hs, hf⟩ => ⟨a, hs, h a hs ▸ hf⟩, fun ⟨a, hs, hg⟩ => ⟨a, hs, (h a hs).symm ▸ hg⟩⟩

/-- A witness holds whatever the variables hold. -/
theorem eval_witness (of : Term) (i : Nat) (e₁ e₂ : Env m) :
    eval m (.witness of i) e₁ = eval m (.witness of i) e₂ := by
  cases of with
  | quant q vs body => cases q <;> simp [eval]
  | _ => simp [eval]

mutual
  /-- A term's value depends only on what its free variables hold. -/
  theorem eval_congr : ∀ (t : Term) (e₁ e₂ : Env m), (∀ x ∈ Term.freeVars t, e₁ x = e₂ x) →
      eval m t e₁ = eval m t e₂
    | .var v, e₁, e₂, h => by simpa using h v (by simp [Term.freeVars])
    | .bool _, _, _, _ | .int _, _, _, _ => by simp
    | .app f args, e₁, e₂, h => by
        simp only [Term.freeVars] at h
        simp only [eval, evalList_congr args e₁ e₂ h]
    | .quant q vs body, e₁, e₂, h => by
        simp only [eval]
        apply quantMeaning_congr
        intro as has
        apply eval_congr body
        intro x hx
        by_cases hxv : x ∈ vs
        · exact Env.setAll_mem _ _ (AllSorted.length_eq has) hxv
        · rw [Env.setAll_not_mem _ hxv, Env.setAll_not_mem _ hxv]
          apply h
          simp [Term.freeVars, hx, hxv]
    | .witness of i, e₁, e₂, _ => eval_witness of i e₁ e₂

  theorem evalList_congr : ∀ (ts : List Term) (e₁ e₂ : Env m),
      (∀ x ∈ Term.freeVarsList ts, e₁ x = e₂ x) → evalList m ts e₁ = evalList m ts e₂
    | [], _, _, _ => by simp [evalList]
    | t :: ts, e₁, e₂, h => by
        simp only [Term.freeVarsList, List.mem_append, or_imp, forall_and] at h
        simp only [evalList, eval_congr t e₁ e₂ h.1, evalList_congr ts e₁ e₂ h.2]
end

/-- The value of a term does not depend on a variable that is not free in it. -/
theorem eval_set_not_free (x : Var) (a : Value m.carrier) (t : Term) (env : Env m)
    (h : Term.hasFree x t = false) : eval m t (env.set x a) = eval m t env := by
  apply eval_congr
  intro y hy
  have hne : y ≠ x := by
    rintro rfl
    simp [Term.hasFree, hy] at h
  exact Env.set_other _ _ hne

/-- A term none of these variables is free in has one value whatever they hold. -/
theorem eval_setAll_not_free {vs : List Var} (as : List (Value m.carrier)) (t : Term) (env : Env m)
    (h : ∀ v ∈ vs, Term.hasFree v t = false) : eval m t (env.setAll vs as) = eval m t env := by
  apply eval_congr
  intro y hy
  apply Env.setAll_not_mem
  intro hmem
  have := h y hmem
  simp [Term.hasFree, hy] at this

/-! ## Substitution -/

/-- What substituting makes the variables worth. -/
noncomputable def valuesOf (m : Model sig) (env : Env m) (σ : Subst) : Env m :=
  fun v =>
    match σ.lookup v with
    | some t => eval m t env
    | none => env v

theorem lookup_filter_mem {vs : List Var} {x : Var} (hx : x ∈ vs) :
    ∀ σ : Subst, (σ.filter fun p => !vs.contains p.1).lookup x = none
  | [] => rfl
  | p :: rest => by
      simp only [List.filter_cons]
      split
      · rename_i hp
        have hne : p.1 ≠ x := by
          rintro rfl
          simp [hx] at hp
        have : (x == p.1) = false := by simp [Ne.symm hne]
        simp only [List.lookup, this]
        exact lookup_filter_mem hx rest
      · exact lookup_filter_mem hx rest

theorem lookup_filter_not_mem {vs : List Var} {x : Var} (hx : x ∉ vs) :
    ∀ σ : Subst, (σ.filter fun p => !vs.contains p.1).lookup x = σ.lookup x
  | [] => rfl
  | p :: rest => by
      simp only [List.filter_cons]
      split
      · simp only [List.lookup]
        split
        · rfl
        · exact lookup_filter_not_mem hx rest
      · rename_i hp
        have hne : x ≠ p.1 := by
          rintro rfl
          simp at hp
          exact hx hp
        have : (x == p.1) = false := by simp [hne]
        simp only [List.lookup, this]
        exact lookup_filter_not_mem hx rest

theorem mem_of_lookup {α β : Type} [BEq α] [LawfulBEq α] {f : α} {v : β} :
    ∀ {l : List (α × β)}, l.lookup f = some v → (f, v) ∈ l
  | [], h => by simp at h
  | (k, w) :: rest, h => by
      simp only [List.lookup] at h
      split at h
      · rename_i he
        simp only [Option.some.injEq] at h
        simp only [beq_iff_eq] at he
        subst he; subst h
        simp
      · exact List.mem_cons_of_mem _ (mem_of_lookup h)

mutual
  /-- Putting terms in for variables is evaluating with the variables standing for their values. -/
  theorem eval_subst (σ : Subst) : ∀ (t t' : Term) (env : Env m), Term.subst σ t = some t' →
      eval m t' env = eval m t (valuesOf m env σ)
    | .var v, t', env, h => by
        simp only [Term.subst, Option.some.injEq] at h
        subst h
        simp only [eval_var, valuesOf]
        cases σ.lookup v <;> simp
    | .bool _, t', _, h | .int _, t', _, h => by
        simp only [Term.subst, Option.some.injEq] at h; subst h; simp
    | .app f args, t', env, h => by
        simp only [Term.subst, Option.map_eq_some_iff] at h
        obtain ⟨args', hargs, rfl⟩ := h
        simp only [eval, evalList_subst σ args args' env hargs]
    | .quant q vs body, t', env, h => by
        simp only [Term.subst] at h
        split at h
        · simp at h
        · rename_i hcap
          simp only [Option.map_eq_some_iff] at h
          obtain ⟨body', hbody, rfl⟩ := h
          simp only [eval]
          apply quantMeaning_congr
          intro as has
          rw [eval_subst _ body body' _ hbody]
          apply eval_congr
          intro x hx
          by_cases hxv : x ∈ vs
          · simp only [valuesOf, lookup_filter_mem hxv σ]
            exact Env.setAll_mem _ _ (AllSorted.length_eq has) hxv
          · rw [Env.setAll_not_mem _ hxv]
            simp only [valuesOf, lookup_filter_not_mem hxv σ]
            cases hl : σ.lookup x with
            | none => exact Env.setAll_not_mem _ hxv
            | some r =>
                simp only
                apply eval_setAll_not_free
                intro v hv
                have hmem : (x, r) ∈ σ.filter fun p => !vs.contains p.1 := by
                  apply mem_of_lookup
                  rw [lookup_filter_not_mem hxv σ, hl]
                simp only [List.any_eq_true, Bool.and_eq_true, not_exists, not_and] at hcap
                have hfree : Term.hasFree x body = true := by simp [Term.hasFree, hx]
                have := hcap _ hmem hfree v hv
                simpa using this
    | .witness _ _, t', env, h => by
        simp only [Term.subst, Option.some.injEq] at h; subst h
        exact eval_witness _ _ _ _

  theorem evalList_subst (σ : Subst) : ∀ (ts ts' : List Term) (env : Env m),
      Term.substList σ ts = some ts' → evalList m ts' env = evalList m ts (valuesOf m env σ)
    | [], ts', _, h => by
        simp only [Term.substList, Option.some.injEq] at h; subst h; simp [evalList]
    | t :: ts, ts', env, h => by
        simp only [Term.substList] at h
        split at h
        · rename_i t1 ts1 h1 h2
          simp only [Option.some.injEq] at h; subst h
          simp only [evalList, eval_subst σ t t1 env h1, evalList_subst σ ts ts1 env h2]
        · simp at h
end

/-- Variables paired with terms are worth those terms' values at their places. -/
theorem valuesOf_zip (env : Env m) : ∀ (vs : List Var) (ts : List Term),
    valuesOf m env (vs.zip ts) = env.setAll vs (ts.map (eval m · env))
  | [], _ | _ :: _, [] => by funext x; simp [valuesOf, Env.setAll]
  | v :: vs, t :: ts => by
      funext x
      simp only [List.zip_cons_cons, List.map_cons, Env.setAll, valuesOf, List.lookup]
      by_cases hx : x = v
      · subst hx; simp
      · have : (x == v) = false := by simp [hx]
        simp only [this, Env.set_other _ _ hx]
        have ih := congrFun (valuesOf_zip env vs ts) x
        simpa only [valuesOf] using ih

end Lemmas

end Checker
