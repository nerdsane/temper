import Checker.Rules.Common

/-!
# Quantifiers

A binder here takes one variable, so a cvc5 step over several is several steps here. A skolem
constant is the term `choose x. ¬ G`, which says what it stands for, so `skolemize` is an
ordinary rule that needs nothing fresh.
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

/-- `∀ x. P x` gives `P t`, for a term `t` of `x`'s sort. -/
def instantiate : RuleFn
  | sig, [.forall_ x body], [t] =>
      if sortOf sig t = some x.ty then Term.subst x t body else none
  | _, _, _ => none

theorem instantiate_is_sound : Sound instantiate := by
  open_rule instantiate
  split at h
  · rename_i x body t hsort
    rw [holds_forall] at hp
    have hval := hp _ (eval_sorted m hEnv t hsort)
    simp only [Holds] at hval ⊢
    rw [eval_subst x t body c env h]
    exact hval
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

/-- `(∃ x. F) = ¬ ∀ x. ¬ F` -/
def existsElim : RuleFn
  | _, [], [.exists_ x f] => some (.eq (.exists_ x f) (.not (.forall_ x (.not f))))
  | _, _, _ => none

theorem existsElim_is_sound : Sound existsElim := by
  open_rule existsElim
  apply holds_eq_of_iff rfl rfl
  simp [holds_exists, holds_forall]

/-- `(∀ x. f₁ ∧ … ∧ fₙ) = (∀ x. f₁) ∧ … ∧ (∀ x. fₙ)` -/
def quantMiniscopeAnd : RuleFn
  | _, [], [.forall_ x (.and fs)] =>
      some (.eq (.forall_ x (.and fs)) (.and (fs.map (.forall_ x))))
  | _, _, _ => none

theorem quantMiniscopeAnd_is_sound : Sound quantMiniscopeAnd := by
  open_rule quantMiniscopeAnd
  apply holds_eq_of_iff rfl rfl
  simp only [holds_forall, holds_and, List.mem_map, forall_exists_index, and_imp,
    forall_apply_eq_imp_iff₂]
  exact ⟨fun h f hf a ha => h a ha f hf, fun h a ha f hf => h f hf a ha⟩

/-- `(∀ x. x ≠ t ∨ F x) = F t` when `x` is not free in `t`: only `x = t` has anything to say.
With nothing besides `x ≠ t`, the right side is `false`. -/
def quantVarElimEq : RuleFn
  | sig, [], [.forall_ x (.not (.eq (.var y) t))] =>
      if y = x ∧ Term.hasFree x t = false ∧ sortOf sig t = some x.ty then
        some (.eq (.forall_ x (.not (.eq (.var y) t))) .false_)
      else none
  | sig, [], [.forall_ x (.or (.not (.eq (.var y) t) :: rest))] =>
      if y = x ∧ Term.hasFree x t = false ∧ sortOf sig t = some x.ty then
        (Term.subst x t (orOfRest rest)).map fun r =>
          .eq (.forall_ x (.or (.not (.eq (.var y) t) :: rest))) r
      else none
  | _, _, _ => none
where
  /-- What is left of the clause, one literal standing alone. -/
  orOfRest : List Term → Term
    | [t] => t
    | ts => .or ts

/-- A binder's meaning depends on its variable only through the variable's sort. -/
theorem binderMeaning_sort {sig : Signature} {m : Model sig} (q : Binder) {x y : Var}
    (h : y.ty = x.ty) (f : Value m.carrier → Value m.carrier) :
    binderMeaning m q x f = binderMeaning m q y f := by
  cases x; cases y; simp only at h; subst h; cases q <;> rfl

theorem holds_orOfRest {sig : Signature} {m : Model sig} {env : Env m} (ts : List Term) :
    Holds m env (quantVarElimEq.orOfRest ts) ↔ ∃ t ∈ ts, Holds m env t := by
  unfold quantVarElimEq.orOfRest; split <;> simp

theorem quantVarElimEq_is_sound : Sound quantVarElimEq := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold quantVarElimEq at h
  split at h
  · rename_i x y t
    split at h
    · simp only [Option.some.injEq] at h; subst h
      rename_i hcond
      obtain ⟨rfl, hfree, hsort⟩ := hcond
      apply holds_eq_of_iff rfl rfl
      simp only [holds_forall, holds_bool, Bool.false_eq_true, iff_false, Classical.not_forall,
        holds_not, holds_eq, eval_var, Env.set_same, Classical.not_not, exists_prop]
      exact ⟨eval m t env, eval_sorted m hEnv t hsort, by
        rw [eval_set_not_free y _ t env hfree]⟩
    · simp at h
  · rename_i x y t rest
    split at h
    · simp only [Option.map_eq_some_iff] at h
      obtain ⟨r, hr, rfl⟩ := h
      rename_i hcond
      obtain ⟨rfl, hfree, hsort⟩ := hcond
      obtain ⟨ty, hl, hrs⟩ := sortOf_eq_inv hc
      obtain rfl := sortOf_forall_inv hl
      rw [holds_eq]
      apply value_eq_of_holds_iff m hEnv hl hrs
      have hval : Holds m env r ↔ Holds m (env.set y (eval m t env)) (quantVarElimEq.orOfRest rest) := by
        simp only [Holds]; rw [eval_subst y t _ r env hr]
      rw [hval, holds_orOfRest, holds_forall]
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

/-- Renaming a bound variable: `(Q x. B x) = (Q y. B y)`, for `y` of `x`'s sort and not free in
`B`. This is cvc5's `alpha_equiv` on the outermost binder. -/
def alphaRename : RuleFn
  | _, [], [.bind q x body, .var y] =>
      if y.ty = x.ty ∧ Term.hasFree y body = false then
        (Term.subst x (.var y) body).map fun b => .eq (.bind q x body) (.bind q y b)
      else none
  | _, _, _ => none

theorem alphaRename_is_sound : Sound alphaRename := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold alphaRename at h
  split at h
  · rename_i q x body y
    split at h
    · simp only [Option.map_eq_some_iff] at h
      obtain ⟨b, hb, rfl⟩ := h
      rename_i hcond
      obtain ⟨hty, hfree⟩ := hcond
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

end Checker
