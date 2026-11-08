import Checker.Rules.Clauses

/-!
# Quantifiers

A binder here takes one variable. A binder over several, as the Rust terms have, is nested here. A
skolem constant, which the Rust terms call a witness, is the term `choose x. ¬ G`, which says what it
stands for, so `skolemize` is an ordinary rule that needs nothing fresh.
-/

namespace Checker

section Lemmas

variable {sig : Signature} {m : Model sig} {env : Env m}

/-- A witness of `¬ G` is what `choose x. ¬ G` picks. -/
theorem holds_choose_witness {x : Var} {g : Term}
    (h : ∃ a, HasSort sig a x.ty ∧ ¬ Holds m (env.set x a) g) :
    ¬ Holds m (env.set x (eval m (.bind .choose x (.not g)) env)) g := by
  have hw : ∃ a, HasSort sig a x.ty ∧ (eval m (.not g) (env.set x a)).asBool = true := by
    obtain ⟨a, ha, hn⟩ := h
    exact ⟨a, ha, by simpa [Holds] using hn⟩
  simp only [eval_bind, binderMeaning, dite_eq_left_of_eq_true (eq_true hw)]
  have := (Classical.choose_spec hw).2
  simpa [Holds] using this

end Lemmas

/-- Puts the terms in for the variables of nested `forall`s, one at a time. -/
def instantiateAll (sig : Signature) : List Term → Term → Option Term
  | [], f => some f
  | t :: ts, f =>
      match f with
      | .forall_ x body =>
          if sortOf sig t = some x.ty then
            (Term.subst x t body).bind (instantiateAll sig ts)
          else none
      | _ => none

theorem holds_instantiateAll {sig : Signature} {m : Model sig} {env : Env m} (hEnv : env.Sorted) :
    ∀ {ts : List Term} {f c : Term}, instantiateAll sig ts f = some c →
      Holds m env f → Holds m env c
  | [], f, c, h, hf => by
      simp only [instantiateAll, Option.some.injEq] at h; subst h; exact hf
  | t :: ts, f, c, h, hf => by
      simp only [instantiateAll] at h
      split at h
      · rename_i x body
        split at h
        · rename_i hsort
          simp only [Option.bind_eq_some_iff] at h
          obtain ⟨b, hb, hrest⟩ := h
          rw [holds_forall] at hf
          have hval := hf _ (eval_sorted m hEnv t hsort)
          refine holds_instantiateAll hEnv hrest ?_
          simp only [Holds] at hval ⊢
          rw [eval_subst x t body b env hb]
          exact hval
        · simp at h
      · simp at h

/-- `∀ x. P x` gives `P t`, for terms `t` of the variables' sorts. -/
def instantiate : RuleFn
  | sig, [f], [.list ts] => instantiateAll sig ts f
  | _, _, _ => none

theorem instantiate_is_sound : Sound instantiate := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold instantiate at h
  split at h
  · simp only [List.mem_singleton, forall_eq] at hp
    exact holds_instantiateAll hEnv h hp
  · simp at h

/-- `¬ ∀ x. G x` gives `¬ G k`, where `k` is `choose x. ¬ G x`. -/
def skolemize : RuleFn
  | _, [.not (.forall_ x g)], [] =>
      (Term.subst x (.bind .choose x (.not g)) g).map .not
  | _, _, _ => none

theorem skolemize_is_sound : Sound skolemize := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold skolemize at h
  split at h
  · rename_i x g
    simp only [Option.map_eq_some_iff] at h
    obtain ⟨g', hg', rfl⟩ := h
    simp only [List.mem_singleton, forall_eq, holds_not, holds_forall, Classical.not_forall,
      exists_prop] at hp
    rw [holds_not]
    simp only [Holds]
    rw [eval_subst x _ g g' env hg']
    exact holds_choose_witness hp
  · simp at h

/-- `purify t = t` -/
def skolemIntro : RuleFn
  | _, [], [.purify t] => some (.eq (.purify t) t)
  | _, _, _ => none

theorem skolemIntro_is_sound : Sound skolemIntro := by
  open_rule skolemIntro
  simp

/-- `(∃ x. F) = ¬ ∀ x. ¬ F` -/
def existsElim : RuleFn
  | _, [], [.eq (.exists_ x f) r] =>
      if r = .not (.forall_ x (.not f)) then some (.eq (.exists_ x f) r) else none
  | _, _, _ => none

theorem existsElim_is_sound : Sound existsElim := by
  open_rule existsElim
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i hr; subst hr
    apply holds_eq_of_iff rfl rfl
    simp [holds_exists, holds_forall]
  · simp at h

/-- `(∀ x. f₁ ∧ … ∧ fₙ) = (∀ x. f₁) ∧ … ∧ (∀ x. fₙ)` -/
def quantMiniscopeAnd : RuleFn
  | _, [], [.eq (.forall_ x (.and fs)) r] =>
      if r = .and (fs.map (.forall_ x)) then some (.eq (.forall_ x (.and fs)) r) else none
  | _, _, _ => none

theorem quantMiniscopeAnd_is_sound : Sound quantMiniscopeAnd := by
  open_rule quantMiniscopeAnd
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i hr; subst hr
    apply holds_eq_of_iff rfl rfl
    simp only [holds_forall, holds_and, List.mem_map, forall_exists_index, and_imp,
      forall_apply_eq_imp_iff₂]
    exact ⟨fun h f hf a ha => h a ha f hf, fun h a ha f hf => h f hf a ha⟩
  · simp at h

/-- A quantifier body's first literal, if it is `x ≠ t`, and what is left of the body. -/
def splitDisequality : Term → Option (Term × Term)
  | .not (.eq (.var y) t) => some (.not (.eq (.var y) t), .false_)
  | .or (.not (.eq (.var y) t) :: rest) => some (.not (.eq (.var y) t), clauseOf rest)
  | _ => none

/-- `(∀ x. x ≠ t ∨ F x) = F t` when `x` is not free in `t`: only `x = t` has anything to say. -/
def quantVarElimEq : RuleFn
  | sig, [], [.eq (.forall_ x body) r] =>
      match body with
      | .not (.eq (.var y) t) =>
          if y = x ∧ Term.hasFree x t = false ∧ sortOf sig t = some x.ty ∧ r = .false_ then
            some (.eq (.forall_ x body) r)
          else none
      | .or (.not (.eq (.var y) t) :: rest) =>
          if y = x ∧ Term.hasFree x t = false ∧ sortOf sig t = some x.ty ∧
              Term.subst x t (clauseOf rest) = some r then
            some (.eq (.forall_ x body) r)
          else none
      | _ => none
  | _, _, _ => none

theorem quantVarElimEq_is_sound : Sound quantVarElimEq := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold quantVarElimEq at h
  split at h
  · rename_i x body r
    split at h
    · rename_i y t
      split at h
      · simp only [Option.some.injEq] at h; subst h
        rename_i hcond
        obtain ⟨rfl, hfree, hsort, rfl⟩ := hcond
        apply holds_eq_of_iff rfl rfl
        simp only [holds_forall, holds_bool, Bool.false_eq_true, iff_false, Classical.not_forall,
          holds_not, holds_eq, eval_var, Env.set_same, Classical.not_not, exists_prop]
        exact ⟨eval m t env, eval_sorted m hEnv t hsort, by
          rw [eval_set_not_free y _ t env hfree]⟩
      · simp at h
    · rename_i y t rest
      split at h
      · simp only [Option.some.injEq] at h; subst h
        rename_i hcond
        obtain ⟨rfl, hfree, hsort, hr⟩ := hcond
        obtain ⟨ty, hl, hrs⟩ := sortOf_eq_inv hc
        obtain rfl := sortOf_forall_inv hl
        rw [holds_eq]
        apply value_eq_of_holds_iff m hEnv hl hrs
        have hval : Holds m env r ↔ Holds m (env.set y (eval m t env)) (clauseOf rest) := by
          simp only [Holds]; rw [eval_subst y t _ r env hr]
        rw [hval, holds_clauseOf, holds_forall]
        constructor
        · intro hall
          have := hall _ (eval_sorted m hEnv t hsort)
          simp only [holds_or, List.mem_cons, exists_eq_or_imp, holds_not, holds_eq, eval_var,
            Env.set_same, eval_set_not_free y _ t env hfree, not_true_eq_false, false_or] at this
          exact this
        · rintro ⟨f, hf, hft⟩ a ha
          simp only [holds_or, List.mem_cons, exists_eq_or_imp, holds_not, holds_eq, eval_var,
            Env.set_same, eval_set_not_free y _ t env hfree]
          by_cases hae : a = eval m t env
          · subst hae; exact .inr ⟨f, hf, hft⟩
          · exact .inl hae
      · simp at h
    · simp at h
  · simp at h

/-- A binder's meaning depends on its variable only through the variable's sort. -/
theorem binderMeaning_sort {sig : Signature} {m : Model sig} (q : Binder) {x y : Var}
    (h : y.ty = x.ty) (f : Value m.carrier → Value m.carrier) :
    binderMeaning m q x f = binderMeaning m q y f := by
  cases x; cases y; simp only at h; subst h; cases q <;> rfl

/-- Renaming a bound variable: `(Q x. B x) = (Q y. B y)`, for `y` of `x`'s sort and not free in `B`.
This is `alpha_equiv` on the outermost binder, which is as far as this one reads. -/
def alphaEquiv : RuleFn
  | _, [], [.bind q x body, .list [.var x'], .list [.var y]] =>
      if x' = x ∧ y.ty = x.ty ∧ Term.hasFree y body = false then
        (Term.subst x (.var y) body).map fun b => .eq (.bind q x body) (.bind q y b)
      else none
  | _, _, _ => none

theorem alphaEquiv_is_sound : Sound alphaEquiv := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold alphaEquiv at h
  split at h
  · rename_i q x body x' y
    split at h
    · simp only [Option.map_eq_some_iff] at h
      obtain ⟨b, hb, rfl⟩ := h
      rename_i hcond
      obtain ⟨_, hty, hfree⟩ := hcond
      simp only [holds_eq, eval_bind]
      have hbody : (fun a => eval m body (env.set x a)) = fun a => eval m b (env.set y a) := by
        funext a
        rw [eval_subst x (.var y) body b _ hb]
        simp only [eval_var, Env.set_same]
        by_cases hxy : x = y
        · subst hxy; rw [Env.set_twice]
        · rw [Env.set_comm env (Ne.symm hxy)]
          exact (eval_set_not_free y a body _ hfree).symm
      rw [hbody]
      exact binderMeaning_sort q hty _
    · simp at h
  · simp at h

/-- Dropping a variable a body doesn't use: `(Q x. F) = F`. A sort always has a value, so `Q` makes
no difference. A variable the body does use stays, and the two sides are one term. -/
def quantUnusedVars : RuleFn
  | sig, [], [.eq (.bind q x f) r] =>
      match q with
      | .choose => none
      | _ =>
          if Term.hasFree x f then
            if r = .bind q x f then some (.eq (.bind q x f) r) else none
          else if r = f ∧ sig.declared x.ty ∧ sortOf sig f = some .bool then
            some (.eq (.bind q x f) r)
          else none
  | _, _, _ => none

theorem quantUnusedVars_is_sound : Sound quantUnusedVars := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold quantUnusedVars at h
  split at h
  · rename_i q x f r
    split at h
    · simp at h
    · split at h
      · split at h
        · simp only [Option.some.injEq] at h; subst h
          rename_i hr; subst hr
          simp
        · simp at h
      · rename_i hfree
        split at h
        · simp only [Option.some.injEq] at h; subst h
          rename_i hcond
          obtain ⟨rfl, hdecl, hsort⟩ := hcond
          have hnf : Term.hasFree x r = false := by simpa using hfree
          have hsomeSorted := m.someValue_sorted _ hdecl
          have hsame (a : Value m.carrier) : Holds m (env.set x a) r ↔ Holds m env r := by
            simp only [Holds]; rw [eval_set_not_free x a r env hnf]
          rw [holds_eq, eval_bool_of_sort m hEnv hsort]
          cases q with
          | forall_ =>
              simp only [eval_bind, binderMeaning]
              have : (∀ a, HasSort sig a x.ty → (eval m r (env.set x a)).asBool = true) ↔
                  (eval m r env).asBool = true := by
                constructor
                · exact fun hall => (hsame _).1 (hall _ hsomeSorted)
                · exact fun hr a _ => (hsame a).2 hr
              cases hb : (eval m r env).asBool <;> simp_all
          | exists_ =>
              simp only [eval_bind, binderMeaning]
              have : (∃ a, HasSort sig a x.ty ∧ (eval m r (env.set x a)).asBool = true) ↔
                  (eval m r env).asBool = true := by
                constructor
                · exact fun ⟨a, _, hr⟩ => (hsame a).1 hr
                · exact fun hr => ⟨_, hsomeSorted, (hsame _).2 hr⟩
              cases hb : (eval m r env).asBool <;> simp_all
          | choose => contradiction
        · simp at h
  · simp at h

end Checker
