import Checker.Rules.Clauses

/-!
# Quantifiers

A quantifier here takes a list of variables and a skolem is a `witness` of a closed `forall`, as in the
Rust terms, so each rule says what its row in `apply.rs` says, over any number of variables.
-/

namespace Checker

open Classical

section Lemmas

variable {sig : Signature} {m : Model sig}

/-- Giving each variable the value a function gives it. -/
theorem Env.setAll_map (env : Env m) (g : Var → Value m.carrier) {x : Var} :
    ∀ {vs : List Var}, x ∈ vs → env.setAll vs (vs.map g) x = g x
  | [], h => by simp at h
  | v :: vs, h => by
      simp only [List.map_cons, Env.setAll]
      by_cases hx : x = v
      · subst hx; simp
      · rw [Env.set_other _ _ hx]
        simp only [List.mem_cons, hx, false_or] at h
        exact Env.setAll_map env g h

/-- Values of a sorted environment have their variables' sorts. -/
theorem allSorted_map {env : Env m} (hEnv : env.Sorted) {vs : List Var}
    (hd : ∀ v ∈ vs, sig.declared v.ty = true) : m.AllSorted (vs.map env) (vs.map (·.ty)) := by
  induction vs with
  | nil => exact .nil
  | cons v vs ih =>
      simp only [List.mem_cons, forall_eq_or_imp] at hd
      exact .cons (hEnv v hd.1) (ih hd.2)

theorem declared_of_bindsWell' {vs : List Var} (h : bindsWell sig vs = true) :
    ∀ v ∈ vs, sig.declared v.ty = true := by
  simp only [bindsWell, Bool.and_eq_true, List.all_eq_true] at h
  exact h.2

end Lemmas

/-! ## `instantiate` -/

/-- Every term has its variable's sort. -/
def fitsVars (sig : Signature) : List Var → List Term → Bool
  | [], [] => true
  | v :: vs, t :: ts => sortOf sig t == some v.ty && fitsVars sig vs ts
  | _, _ => false

theorem allSorted_of_fitsVars {sig : Signature} {m : Model sig} {env : Env m} (hEnv : env.Sorted) :
    ∀ {vs : List Var} {ts : List Term}, fitsVars sig vs ts = true →
      m.AllSorted (ts.map (eval m · env)) (vs.map (·.ty))
  | [], [], _ => .nil
  | [], _ :: _, h | _ :: _, [], h => by simp [fitsVars] at h
  | _ :: _, t :: _, h => by
      simp only [fitsVars, Bool.and_eq_true, beq_iff_eq] at h
      exact .cons (eval_sorted m hEnv t h.1) (allSorted_of_fitsVars hEnv h.2)

/-- `∀ xs. P xs` gives `P ts`, for terms `ts` of the variables' sorts. -/
def instantiate : RuleFn
  | sig, [.forall_ vs body], [.list ts] =>
      if fitsVars sig vs ts then Term.subst (vs.zip ts) body else none
  | _, _, _ => none

theorem instantiate_is_sound : Sound instantiate := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold instantiate at h
  split at h
  · rename_i vs body ts
    split at h
    · rename_i hfit
      simp only [List.mem_singleton, forall_eq, holds_forall] at hp
      have hval := hp _ (allSorted_of_fitsVars hEnv hfit)
      simp only [Holds] at hval ⊢
      rw [eval_subst _ body c env h, valuesOf_zip]
      exact hval
    · simp at h
  · simp at h

/-! ## `skolemize` -/

/-- The witnesses of a `forall`, one per variable. -/
def witnessesOf (q : Term) (vs : List Var) : List Term :=
  (List.range vs.length).map (.witness q ·)

section Skolem

variable {sig : Signature} {m : Model sig}

/-- A formula's truth at values for its variables, when all its free variables are among them. -/
theorem eval_of_closed {vs : List Var} {body : Term}
    (hclosed : (Term.freeVars (.forall_ vs body)).isEmpty = true) (e₁ e₂ : Env m)
    {as : List (Value m.carrier)} (has : as.length = vs.length) :
    eval m body (e₁.setAll vs as) = eval m body (e₂.setAll vs as) := by
  apply eval_congr
  intro x hx
  have hxv : x ∈ vs := by
    apply Classical.byContradiction
    intro hn
    simp only [Term.freeVars, List.isEmpty_iff, List.filter_eq_nil_iff] at hclosed
    have := hclosed x hx
    simp [hn] at this
  exact Env.setAll_mem _ _ has hxv

/-- Each witness of a false `forall` is its place in one list of values that makes the body false. -/
theorem witnesses_value {vs : List Var} {body : Term} (env : Env m)
    (hclosed : (Term.freeVars (.forall_ vs body)).isEmpty = true)
    (hfalse : ¬ ∀ as, m.AllSorted as (vs.map (·.ty)) → Holds m (env.setAll vs as) body) :
    ∃ as, m.AllSorted as (vs.map (·.ty)) ∧ ¬ Holds m (env.setAll vs as) body ∧
      (witnessesOf (.forall_ vs body) vs).map (eval m · env) = as := by
  have hexists : ∃ as, m.AllSorted as (vs.map (·.ty)) ∧
      (eval m body (m.someEnv.setAll vs as)).asBool = false := by
    simp only [Classical.not_forall] at hfalse
    obtain ⟨as, has, hn⟩ := hfalse
    refine ⟨as, has, ?_⟩
    rw [eval_of_closed hclosed m.someEnv env (AllSorted.length_eq has)]
    simpa [Holds] using hn
  refine ⟨Classical.choose hexists, (Classical.choose_spec hexists).1, ?_, ?_⟩
  · have hspec := Classical.choose_spec hexists
    rw [Holds, eval_of_closed hclosed env m.someEnv (AllSorted.length_eq hspec.1), hspec.2]
    simp
  · have hlen := AllSorted.length_eq (Classical.choose_spec hexists).1
    apply List.ext_getElem?
    intro i
    by_cases hi : i < vs.length
    · have hi' : i < (Classical.choose hexists).length := by omega
      simp [witnessesOf, hi, hi', eval, witnessMeaning, hexists]
    · have hi' : ¬ i < (Classical.choose hexists).length := by omega
      simp [witnessesOf, hi, List.getElem?_eq_none (Nat.le_of_not_lt hi')]

end Skolem

/-- `¬ ∀ xs. G xs` gives `¬ G ks`, where each `k` is a witness of that closed `forall`. -/
def skolemize : RuleFn
  | _, [.not (.forall_ vs g)], _ =>
      if (Term.freeVars (.forall_ vs g)).isEmpty then
        Term.subst (vs.zip (witnessesOf (.forall_ vs g) vs)) (.not g)
      else none
  | _, _, _ => none

theorem skolemize_is_sound : Sound skolemize := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold skolemize at h
  split at h
  · rename_i vs g
    split at h
    · rename_i hclosed
      simp only [List.mem_singleton, forall_eq, holds_not, holds_forall] at hp
      obtain ⟨as, _, hn, hvalues⟩ := witnesses_value env hclosed hp
      simp only [Holds]
      rw [eval_subst _ _ c env h, valuesOf_zip, hvalues]
      simpa [Holds] using hn
    · simp at h
  · simp at h

/-! ## Rules that give an equation they are handed -/

/-- `purify t = t` -/
def skolemIntro : RuleFn
  | _, _, [.purify t] => some (.eq (.purify t) t)
  | _, _, _ => none

theorem skolemIntro_is_sound : Sound skolemIntro := by
  open_rule skolemIntro
  simp

/-- `(∃ xs. F) = ¬ ∀ xs. ¬ F` -/
def existsElim : RuleFn
  | _, _, [.eq (.exists_ vs f) r] =>
      if r = .not (.forall_ vs (.not f)) then some (.eq (.exists_ vs f) r) else none
  | _, _, _ => none

theorem existsElim_is_sound : Sound existsElim := by
  open_rule existsElim
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i hr; subst hr
    apply holds_eq_of_iff rfl rfl
    simp [holds_exists, holds_forall]
  · simp at h

/-- `(∀ xs. f₁ ∧ … ∧ fₙ) = (∀ xs. f₁) ∧ … ∧ (∀ xs. fₙ)` -/
def quantMiniscopeAnd : RuleFn
  | _, _, [.eq (.forall_ vs (.and fs)) r] =>
      if r = .and (fs.map (.forall_ vs)) then some (.eq (.forall_ vs (.and fs)) r) else none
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

/-! ## `quant-var-elim-eq` -/

/-- A quantifier body's first literal, and what is left of the body. -/
def firstLiteral : Term → Term × Term
  | .or (first :: rest) => (first, clauseOf rest)
  | body => (body, .false_)

theorem holds_firstLiteral {sig : Signature} {m : Model sig} {env : Env m} (body : Term) :
    Holds m env body ↔ Holds m env (firstLiteral body).1 ∨ Holds m env (firstLiteral body).2 := by
  unfold firstLiteral
  split
  · simp [holds_clauseOf]
  · simp

/-- `(∀ x. x ≠ t ∨ F x) = F t` when `x` is not free in `t`: only `x = t` has anything to say. -/
def quantVarElimEq : RuleFn
  | sig, _, [.eq (.forall_ [x] body) r] =>
      match firstLiteral body with
      | (.not (.eq (.var y) t), remaining) =>
          if y = x ∧ Term.hasFree x t = false ∧ sortOf sig t = some x.ty ∧
              Term.subst [(x, t)] remaining = some r then
            some (.eq (.forall_ [x] body) r)
          else none
      | _ => none
  | _, _, _ => none

theorem holds_forall_one {sig : Signature} {m : Model sig} {env : Env m} (x : Var) (b : Term) :
    Holds m env (.forall_ [x] b) ↔ ∀ a, m.Sorted a x.ty → Holds m (env.set x a) b := by
  rw [holds_forall]
  constructor
  · exact fun h a ha => h [a] (.cons ha .nil)
  · intro h as has
    cases has with
    | cons ha hnil =>
        cases hnil
        exact h _ ha

theorem quantVarElimEq_is_sound : Sound quantVarElimEq := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold quantVarElimEq at h
  split at h
  · rename_i x body r
    split at h
    · rename_i y t remaining hfirst
      split at h
      · simp only [Option.some.injEq] at h; subst h
        rename_i hcond
        obtain ⟨rfl, hfree, hsort, hr⟩ := hcond
        obtain ⟨ty, hl, hrs⟩ := sortOf_eq_inv hc
        obtain ⟨rfl, -, -⟩ := sortOf_quant_inv hl
        rw [holds_eq]
        apply value_eq_of_holds_iff m hEnv hl hrs
        have hval : Holds m env r ↔ Holds m (env.set y (eval m t env)) remaining := by
          simp only [Holds]
          rw [eval_subst [(y, t)] remaining r env hr]
          have := valuesOf_zip (m := m) env [y] [t]
          simp only [List.zip_cons_cons, List.zip_nil_right, List.map_cons, List.map_nil,
            Env.setAll] at this
          rw [this]
        rw [hval, holds_forall_one]
        have hbody (a : Value m.carrier) : Holds m (env.set y a) body ↔
            a ≠ eval m t env ∨ Holds m (env.set y a) remaining := by
          rw [holds_firstLiteral body, hfirst]
          simp only [holds_not, holds_eq, eval_var, Env.set_same, eval_set_not_free y _ t env hfree]
        constructor
        · intro hall
          have := (hbody _).1 (hall _ (eval_sorted m hEnv t hsort))
          simpa using this
        · intro hrem a _
          rw [hbody]
          by_cases hae : a = eval m t env
          · subst hae; exact .inr hrem
          · exact .inl hae
      · simp at h
    · simp at h
  · simp at h

/-! ## `alpha_equiv` -/

/-- What renaming makes of a variable. -/
def renameVar (ρ : List (Var × Var)) (v : Var) : Var := (ρ.lookup v).getD v

mutual
  /-- A term with each occurrence of the variables in `ρ` renamed, their binders too. Renaming to a
  variable bound anywhere in the term is refused, so nothing can be captured. -/
  def renamed (ρ : List (Var × Var)) : Term → Option Term
    | .var v => some (.var (renameVar ρ v))
    | .bool b => some (.bool b)
    | .int n => some (.int n)
    | .witness f i => some (.witness f i)
    | .app h args => (renamedList ρ args).map (.app h)
    | .quant q vs body =>
        if vs.any fun v => ρ.any (·.2 == v) then none
        else (renamed ρ body).map (.quant q (vs.map (renameVar ρ)))

  def renamedList (ρ : List (Var × Var)) : List Term → Option (List Term)
    | [] => some []
    | t :: ts =>
        match renamed ρ t, renamedList ρ ts with
        | some t', some ts' => some (t' :: ts')
        | _, _ => none
end

/-- The variables a list of terms is, if it is only variables. -/
def varsOf : List Term → Option (List Var)
  | [] => some []
  | .var v :: ts => (varsOf ts).map (v :: ·)
  | _ :: _ => none

/-- A renaming of distinct variables to distinct variables of their sorts. -/
structure GoodRenaming (ρ : List (Var × Var)) : Prop where
  sameSort : ∀ p ∈ ρ, p.2.ty = p.1.ty
  oneToOne : ∀ p ∈ ρ, ∀ q ∈ ρ, p.2 = q.2 → p.1 = q.1
  functional : ∀ p ∈ ρ, ρ.lookup p.1 = some p.2

section Renaming

variable {sig : Signature} {m : Model sig} {ρ : List (Var × Var)}

theorem renameVar_of_mem (h : GoodRenaming ρ) {p : Var × Var} (hp : p ∈ ρ) :
    renameVar ρ p.1 = p.2 := by
  simp [renameVar, h.functional p hp]

theorem renameVar_of_lookup_none {v : Var} (hn : ρ.lookup v = none) : renameVar ρ v = v := by
  simp [renameVar, hn]

theorem renameVar_ty (h : GoodRenaming ρ) (v : Var) : (renameVar ρ v).ty = v.ty := by
  cases hl : ρ.lookup v with
  | none => rw [renameVar_of_lookup_none hl]
  | some w =>
      have hmem := mem_of_lookup hl
      have := renameVar_of_mem h hmem
      simp only at this
      rw [this]
      exact h.sameSort _ hmem

/-- Two variables with one new name are one variable, if neither of the two is a new name itself, or
each is renamed. -/
theorem renameVar_inj (h : GoodRenaming ρ) {u v : Var} (hu : ∀ p ∈ ρ, p.2 ≠ u)
    (hv : ∀ p ∈ ρ, p.2 ≠ v) (he : renameVar ρ u = renameVar ρ v) : u = v := by
  cases hlu : ρ.lookup u with
  | none =>
      cases hlv : ρ.lookup v with
      | none =>
          rw [renameVar_of_lookup_none hlu, renameVar_of_lookup_none hlv] at he
          exact he
      | some w =>
          have hmem := mem_of_lookup hlv
          rw [renameVar_of_lookup_none hlu, renameVar_of_mem h hmem] at he
          exact (hu _ hmem he.symm).elim
  | some w =>
      have hmem := mem_of_lookup hlu
      cases hlv : ρ.lookup v with
      | none =>
          rw [renameVar_of_mem h hmem, renameVar_of_lookup_none hlv] at he
          exact (hv _ hmem he).elim
      | some w' =>
          have hmem' := mem_of_lookup hlv
          rw [renameVar_of_mem h hmem, renameVar_of_mem h hmem'] at he
          exact h.oneToOne _ hmem _ hmem' he

/-- Giving the new names their values is giving the old names theirs. -/
theorem setAll_renamed (h : GoodRenaming ρ) (e₁ e₂ : Env m) {x : Var} :
    ∀ {vs : List Var} {as : List (Value m.carrier)}, as.length = vs.length →
      (∀ v ∈ vs, ∀ p ∈ ρ, p.2 ≠ v) → x ∈ vs →
      e₂.setAll (vs.map (renameVar ρ)) as (renameVar ρ x) = e₁.setAll vs as x
  | [], _, _, _, hx => by simp at hx
  | _ :: _, [], hl, _, _ => by simp at hl
  | v :: vs, a :: as, hl, hno, hx => by
      simp only [List.map_cons, Env.setAll]
      by_cases hxv : x = v
      · subst hxv; simp
      · have hxin : x ∈ vs := by simpa [hxv] using hx
        have hne : renameVar ρ x ≠ renameVar ρ v := fun he =>
          hxv (renameVar_inj h (hno x (by simp [hxin])) (hno v (by simp)) he)
        rw [Env.set_other _ _ hne, Env.set_other _ _ hxv]
        simp only [List.length_cons, Nat.add_right_cancel_iff] at hl
        exact setAll_renamed h e₁ e₂ hl (fun w hw => hno w (by simp [hw])) hxin

mutual
  /-- A renamed term has the term's value, when the new environment gives each new name what the old
  one gave the old name. -/
  theorem eval_renamed (h : GoodRenaming ρ) : ∀ (t t' : Term) (e₁ e₂ : Env m), renamed ρ t = some t' →
      (∀ y ∈ Term.freeVars t, ∀ p ∈ ρ, p.2 ≠ y) →
      (∀ x ∈ Term.freeVars t, e₁ x = e₂ (renameVar ρ x)) → eval m t e₁ = eval m t' e₂
    | .var v, t', e₁, e₂, hr, _, hx => by
        simp only [renamed, Option.some.injEq] at hr; subst hr
        simpa using hx v (by simp [Term.freeVars])
    | .bool _, t', _, _, hr, _, _ | .int _, t', _, _, hr, _, _ => by
        simp only [renamed, Option.some.injEq] at hr; subst hr; simp
    | .witness _ _, t', _, _, hr, _, _ => by
        simp only [renamed, Option.some.injEq] at hr; subst hr
        exact eval_witness _ _ _ _
    | .app f args, t', e₁, e₂, hr, hno, hx => by
        simp only [renamed, Option.map_eq_some_iff] at hr
        obtain ⟨args', hargs, rfl⟩ := hr
        simp only [Term.freeVars] at hno hx
        simp only [eval, evalList_renamed h args args' e₁ e₂ hargs hno hx]
    | .quant q vs body, t', e₁, e₂, hr, hno, hx => by
        simp only [renamed] at hr
        split at hr
        · simp at hr
        · rename_i hbound
          simp only [Option.map_eq_some_iff] at hr
          obtain ⟨body', hbody, rfl⟩ := hr
          have hvs : ∀ v ∈ vs, ∀ p ∈ ρ, p.2 ≠ v := by
            intro v hv p hp he
            apply hbound
            simp only [List.any_eq_true, beq_iff_eq]
            exact ⟨v, hv, p, hp, he⟩
          have hsorts : (vs.map (renameVar ρ)).map (·.ty) = vs.map (·.ty) := by
            simp [Function.comp_def, renameVar_ty h]
          simp only [eval]
          have hsameq : ∀ f : List (Value m.carrier) → Value m.carrier,
              quantMeaning m q vs f = quantMeaning m q (vs.map (renameVar ρ)) f := by
            intro f
            cases q <;> simp only [quantMeaning, hsorts]
          rw [hsameq]
          apply quantMeaning_congr
          intro as has
          rw [hsorts] at has
          have hlen := AllSorted.length_eq has
          apply eval_renamed h body body' _ _ hbody
          · intro y hy p hp he
            by_cases hyv : y ∈ vs
            · exact hvs y hyv p hp he
            · exact hno y (by simp [Term.freeVars, hy, hyv]) p hp he
          · intro x hxb
            by_cases hxv : x ∈ vs
            · exact (setAll_renamed h e₁ e₂ hlen hvs hxv).symm
            · have hfree : x ∈ Term.freeVars (.quant q vs body) := by
                simp [Term.freeVars, hxb, hxv]
              rw [Env.setAll_not_mem _ hxv, Env.setAll_not_mem]
              · exact hx x hfree
              · intro hin
                simp only [List.mem_map] at hin
                obtain ⟨v, hv, hev⟩ := hin
                exact hxv ((renameVar_inj h (hvs v hv) (hno x hfree) hev) ▸ hv)

  theorem evalList_renamed (h : GoodRenaming ρ) : ∀ (ts ts' : List Term) (e₁ e₂ : Env m),
      renamedList ρ ts = some ts' →
      (∀ y ∈ Term.freeVarsList ts, ∀ p ∈ ρ, p.2 ≠ y) →
      (∀ x ∈ Term.freeVarsList ts, e₁ x = e₂ (renameVar ρ x)) →
      evalList m ts e₁ = evalList m ts' e₂
    | [], ts', _, _, hr, _, _ => by
        simp only [renamedList, Option.some.injEq] at hr; subst hr; simp [evalList]
    | t :: ts, ts', e₁, e₂, hr, hno, hx => by
        simp only [renamedList] at hr
        split at hr
        · rename_i t1 ts1 h1 h2
          simp only [Option.some.injEq] at hr; subst hr
          simp only [Term.freeVarsList, List.mem_append, or_imp, forall_and] at hno hx
          simp only [evalList, eval_renamed h t t1 e₁ e₂ h1 hno.1 hx.1,
            evalList_renamed h ts ts1 e₁ e₂ h2 hno.2 hx.2]
        · simp at hr
end

end Renaming

/-- Whether the variables pair up as a renaming may. -/
def renames (froms tos : List Var) (t : Term) : Bool :=
  froms.map (·.ty) == tos.map (·.ty) && distinctVars froms && distinctVars tos &&
    froms.all (!Term.hasFree · t) && tos.all (!Term.hasFree · t)

theorem mem_of_mem_zip_fst {α β : Type} {as : List α} {bs : List β} {p : α × β}
    (h : p ∈ as.zip bs) : p.1 ∈ as := (List.of_mem_zip h).1

theorem mem_of_mem_zip_snd {α β : Type} {as : List α} {bs : List β} {p : α × β}
    (h : p ∈ as.zip bs) : p.2 ∈ bs := (List.of_mem_zip h).2

/-- Distinct variables paired with distinct variables of their sorts are a good renaming. -/
theorem goodRenaming_zip : ∀ {froms tos : List Var}, froms.map (·.ty) = tos.map (·.ty) →
    distinctVars froms = true → distinctVars tos = true → GoodRenaming (froms.zip tos)
  | [], tos, _, _, _ => ⟨by simp, by simp, by simp⟩
  | _ :: _, [], hsorts, _, _ => by simp at hsorts
  | f :: froms, g :: tos, hsorts, hf, hg => by
      simp only [List.map_cons, List.cons.injEq] at hsorts
      simp only [distinctVars, Bool.and_eq_true, Bool.not_eq_true', List.contains_eq_mem,
        decide_eq_false_iff_not] at hf hg
      have ih := goodRenaming_zip hsorts.2 hf.2 hg.2
      simp only [List.zip_cons_cons]
      refine ⟨?_, ?_, ?_⟩
      · intro p hp
        simp only [List.mem_cons] at hp
        rcases hp with rfl | hp
        · exact hsorts.1.symm
        · exact ih.sameSort p hp
      · intro p hp q hq he
        simp only [List.mem_cons] at hp hq
        rcases hp with rfl | hp <;> rcases hq with rfl | hq
        · rfl
        · have hin := mem_of_mem_zip_snd hq
          simp only at he
          rw [← he] at hin
          exact (hg.1 hin).elim
        · have hin := mem_of_mem_zip_snd hp
          simp only at he
          rw [he] at hin
          exact (hg.1 hin).elim
        · exact ih.oneToOne p hp q hq he
      · intro p hp
        simp only [List.mem_cons] at hp
        rcases hp with rfl | hp
        · simp
        · have hne : p.1 ≠ f := fun he => hf.1 (he ▸ mem_of_mem_zip_fst hp)
          have : (p.1 == f) = false := by simp [hne]
          simp only [List.lookup, this]
          exact ih.functional p hp

/-- Renaming bound variables: `t = t'`, where `t'` is `t` with the variables `froms`, none free in `t`,
renamed to the variables `tos`, none free in `t`. -/
def alphaEquiv : RuleFn
  | _, _, [t, .list froms, .list tos] =>
      match varsOf froms, varsOf tos with
      | some fs, some gs =>
          if renames fs gs t then (renamed (fs.zip gs) t).map (.eq t) else none
      | _, _ => none
  | _, _, _ => none

theorem alphaEquiv_is_sound : Sound alphaEquiv := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold alphaEquiv at h
  split at h
  · rename_i t froms tos
    split at h
    · rename_i fs gs _ _
      split at h
      · rename_i hren
        simp only [renames, Bool.and_eq_true, beq_iff_eq, List.all_eq_true,
          Bool.not_eq_true'] at hren
        obtain ⟨⟨⟨⟨hsorts, hdf⟩, hdg⟩, hff⟩, hfg⟩ := hren
        simp only [Option.map_eq_some_iff] at h
        obtain ⟨t', ht', rfl⟩ := h
        rw [holds_eq]
        have hgood := goodRenaming_zip hsorts hdf hdg
        apply eval_renamed hgood t t' env env ht'
        · intro y hy p hp he
          have := hfg _ (mem_of_mem_zip_snd hp)
          rw [he] at this
          simp [Term.hasFree, hy] at this
        · intro x hx
          have hn : (fs.zip gs).lookup x = none := by
            cases hl : (fs.zip gs).lookup x with
            | none => rfl
            | some w =>
                have := hff _ (mem_of_mem_zip_fst (mem_of_lookup hl))
                simp [Term.hasFree, hx] at this
          rw [renameVar_of_lookup_none hn]
      · simp at h
    · simp at h
  · simp at h

/-! ## `quant-unused-vars` -/

/-- A quantifier over the variables its body uses, or the body if it uses none. -/
def withoutUnused (q : Quantifier) (vs : List Var) (f : Term) : Term :=
  let used := vs.filter (Term.hasFree · f)
  if used.isEmpty then f else .quant q used f

/-- Dropping variables a body doesn't use: `(Q xs. F) = (Q ys. F)` with `ys` those of `xs` that `F`
uses, or `= F` if it uses none. A sort always has a value, so a variable with no use makes no
difference. -/
def quantUnusedVars : RuleFn
  | _, _, [.eq (.quant q vs f) r] =>
      if r = withoutUnused q vs f then some (.eq (.quant q vs f) r) else none
  | _, _, _ => none

section Unused

variable {sig : Signature} {m : Model sig} {env : Env m}

/-- Going from values for all the variables to values for those a body uses. -/
theorem unused_forward {vs : List Var} {f : Term} (hEnv : env.Sorted)
    (hd : ∀ v ∈ vs, sig.declared v.ty = true) {as : List (Value m.carrier)}
    (has : m.AllSorted as (vs.map (·.ty))) :
    let used := vs.filter (Term.hasFree · f)
    ∃ bs, m.AllSorted bs (used.map (·.ty)) ∧
      eval m f (env.setAll used bs) = eval m f (env.setAll vs as) := by
  intro used
  have hsorted := hEnv.setAll has
  refine ⟨used.map (env.setAll vs as), allSorted_map hsorted fun v hv => hd v (List.mem_filter.1 hv).1, ?_⟩
  apply eval_congr
  intro x hx
  by_cases hxv : x ∈ vs
  · have hxu : x ∈ used := List.mem_filter.2 ⟨hxv, by simp [Term.hasFree, hx]⟩
    exact Env.setAll_map env _ hxu
  · have hxu : x ∉ used := fun hin => hxv (List.mem_filter.1 hin).1
    rw [Env.setAll_not_mem _ hxu, Env.setAll_not_mem _ hxv]

/-- Going from values for the variables a body uses to values for all of them. -/
theorem unused_backward {vs : List Var} {f : Term} (hEnv : env.Sorted)
    (hd : ∀ v ∈ vs, sig.declared v.ty = true) {bs : List (Value m.carrier)}
    (hbs : m.AllSorted bs ((vs.filter (Term.hasFree · f)).map (·.ty))) :
    ∃ as, m.AllSorted as (vs.map (·.ty)) ∧
      eval m f (env.setAll vs as) = eval m f (env.setAll (vs.filter (Term.hasFree · f)) bs) := by
  have hsorted := hEnv.setAll hbs
  refine ⟨vs.map (env.setAll (vs.filter (Term.hasFree · f)) bs), allSorted_map hsorted hd, ?_⟩
  apply eval_congr
  intro x hx
  by_cases hxv : x ∈ vs
  · exact Env.setAll_map env _ hxv
  · have hxu : x ∉ vs.filter (Term.hasFree · f) := fun hin => hxv (List.mem_filter.1 hin).1
    rw [Env.setAll_not_mem _ hxv, Env.setAll_not_mem _ hxu]

theorem holds_quant_unused (q : Quantifier) {vs : List Var} {f : Term} (hEnv : env.Sorted)
    (hd : ∀ v ∈ vs, sig.declared v.ty = true) :
    Holds m env (.quant q vs f) ↔
      Holds m env (.quant q (vs.filter (Term.hasFree · f)) f) := by
  cases q with
  | forall_ =>
      rw [show Term.quant .forall_ vs f = Term.forall_ vs f from rfl,
        show Term.quant .forall_ (vs.filter (Term.hasFree · f)) f =
          Term.forall_ (vs.filter (Term.hasFree · f)) f from rfl, holds_forall, holds_forall]
      constructor
      · intro hall bs hbs
        obtain ⟨as, has, he⟩ := unused_backward hEnv hd hbs
        have := hall as has
        simpa only [Holds, he] using this
      · intro hall as has
        obtain ⟨bs, hbs, he⟩ := unused_forward hEnv hd has
        have := hall bs hbs
        simpa only [Holds, he] using this
  | exists_ =>
      rw [show Term.quant .exists_ vs f = Term.exists_ vs f from rfl,
        show Term.quant .exists_ (vs.filter (Term.hasFree · f)) f =
          Term.exists_ (vs.filter (Term.hasFree · f)) f from rfl, holds_exists, holds_exists]
      constructor
      · rintro ⟨as, has, hh⟩
        obtain ⟨bs, hbs, he⟩ := unused_forward hEnv hd has
        exact ⟨bs, hbs, by simpa only [Holds, he] using hh⟩
      · rintro ⟨bs, hbs, hh⟩
        obtain ⟨as, has, he⟩ := unused_backward hEnv hd hbs
        exact ⟨as, has, by simpa only [Holds, he] using hh⟩

/-- A quantifier over no variables says what its body says. -/
theorem holds_quant_nil (q : Quantifier) (f : Term) :
    Holds m env (.quant q [] f) ↔ Holds m env f := by
  cases q with
  | forall_ =>
      rw [show Term.quant .forall_ [] f = Term.forall_ [] f from rfl, holds_forall]
      constructor
      · exact fun h => h [] .nil
      · intro h as has
        cases has
        exact h
  | exists_ =>
      rw [show Term.quant .exists_ [] f = Term.exists_ [] f from rfl, holds_exists]
      constructor
      · rintro ⟨as, has, h⟩
        cases has
        exact h
      · exact fun h => ⟨[], .nil, h⟩

end Unused

theorem quantUnusedVars_is_sound : Sound quantUnusedVars := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold quantUnusedVars at h
  split at h
  · rename_i q vs f r
    split at h
    · simp only [Option.some.injEq] at h; subst h
      rename_i hr
      obtain ⟨ty, hl, hrs⟩ := sortOf_eq_inv hc
      obtain ⟨rfl, hbinds, hf⟩ := sortOf_quant_inv hl
      have hd := declared_of_bindsWell' hbinds
      rw [holds_eq]
      apply value_eq_of_holds_iff m hEnv hl hrs
      rw [holds_quant_unused q hEnv hd, hr, withoutUnused]
      split
      · rename_i hempty
        rw [List.isEmpty_iff.1 hempty, holds_quant_nil]
      · exact Iff.rfl
    · simp at h
  · simp at h

/-! ## `quant-merge-prenex` -/

/-- The variables under a term's own nesting of this quantifier, the outermost first, and what they bind. -/
def mergedPrenex (q : Quantifier) : Term → List Var × Term
  | .quant p vs f =>
      if p = q then
        ((vs ++ (mergedPrenex q f).1), (mergedPrenex q f).2)
      else ([], .quant p vs f)
  | t => ([], t)

/-- `(Q xs. Q ys. F) = (Q xs ys. F)`, through all of a quantifier's own nesting, as cvc5's `quant-merge-prenex`
has it. The sort check asks that no variable is bound twice, so no inner binder hides an outer one. -/
def quantMergePrenex : RuleFn
  | _, _, [.eq (.quant q vs f) r] =>
      if r = .quant q (vs ++ (mergedPrenex q f).1) (mergedPrenex q f).2 then
        some (.eq (.quant q vs f) r)
      else none
  | _, _, _ => none

section Merge

variable {sig : Signature} {m : Model sig}

/-- Setting two disjoint lists of variables, one after the other, is setting them together. -/
theorem Env.setAll_append (env : Env m) {ws : List Var} {bs : List (Value m.carrier)} (hb : bs.length = ws.length) :
    ∀ {vs : List Var} {as : List (Value m.carrier)}, as.length = vs.length → (∀ v ∈ vs, v ∉ ws) →
      (env.setAll vs as).setAll ws bs = env.setAll (vs ++ ws) (as ++ bs)
  | [], [], _, _ => rfl
  | v :: vs, a :: as, hl, hd => by
      have hrest : (∀ u ∈ vs, u ∉ ws) := fun u hu => hd u (List.mem_cons_of_mem _ hu)
      have hlen : as.length = vs.length := by simpa using hl
      have hv : v ∉ ws := hd v (by simp)
      simp only [List.cons_append, Env.setAll]
      rw [← Env.setAll_append env hb hlen hrest]
      funext x
      by_cases hx : x ∈ ws
      · have hne : x ≠ v := fun he => hv (he ▸ hx)
        rw [Env.set_other _ _ hne]
        exact Env.setAll_mem _ _ hb hx
      · by_cases hxv : x = v
        · subst hxv
          rw [Env.setAll_not_mem _ hx, Env.set_same, Env.set_same]
        · rw [Env.setAll_not_mem _ hx, Env.set_other _ _ hxv, Env.set_other _ _ hxv, Env.setAll_not_mem _ hx]
  | [], _ :: _, hl, _ | _ :: _, [], hl, _ => by simp at hl

theorem allSorted_append :
    ∀ {vs : List Var} {as : List (Value m.carrier)} {ws : List Var} {bs : List (Value m.carrier)},
      m.AllSorted as (vs.map (·.ty)) → m.AllSorted bs (ws.map (·.ty)) →
      m.AllSorted (as ++ bs) ((vs ++ ws).map (·.ty))
  | [], [], _, _, _, hb => by simpa using hb
  | _ :: _, _ :: _, _, _, .cons ha hs, hb => .cons ha (allSorted_append hs hb)
  | [], _ :: _, _, _, h, _ | _ :: _, [], _, _, h, _ => by cases h

theorem allSorted_split :
    ∀ {vs ws : List Var} {cs : List (Value m.carrier)}, m.AllSorted cs ((vs ++ ws).map (·.ty)) →
      ∃ as bs, cs = as ++ bs ∧ m.AllSorted as (vs.map (·.ty)) ∧ m.AllSorted bs (ws.map (·.ty))
  | [], _, cs, h => ⟨[], cs, rfl, .nil, by simpa using h⟩
  | _ :: vs, ws, c :: cs, .cons ha hs => by
      obtain ⟨as, bs, rfl, h1, h2⟩ := allSorted_split (vs := vs) (ws := ws) hs
      exact ⟨c :: as, bs, rfl, .cons ha h1, h2⟩

theorem holds_quant_append (q : Quantifier) {env : Env m} {vs ws : List Var} {f g : Term}
    (hd : ∀ v ∈ vs, v ∉ ws)
    (hinner : ∀ as, m.AllSorted as (vs.map (·.ty)) →
      (Holds m (env.setAll vs as) f ↔ Holds m (env.setAll vs as) (.quant q ws g))) :
    Holds m env (.quant q vs f) ↔ Holds m env (.quant q (vs ++ ws) g) := by
  cases q with
  | forall_ =>
      rw [show Term.quant .forall_ vs f = Term.forall_ vs f from rfl,
        show Term.quant .forall_ (vs ++ ws) g = Term.forall_ (vs ++ ws) g from rfl, holds_forall, holds_forall]
      constructor
      · intro hall cs hcs
        obtain ⟨as, bs, rfl, has, hbs⟩ := allSorted_split hcs
        have h1 := (hinner as has).1 (hall as has)
        rw [show Term.quant .forall_ ws g = Term.forall_ ws g from rfl, holds_forall] at h1
        have h2 := h1 bs hbs
        rwa [Env.setAll_append env (AllSorted.length_eq hbs) (AllSorted.length_eq has) hd] at h2
      · intro hall as has
        refine (hinner as has).2 ?_
        rw [show Term.quant .forall_ ws g = Term.forall_ ws g from rfl, holds_forall]
        intro bs hbs
        rw [Env.setAll_append env (AllSorted.length_eq hbs) (AllSorted.length_eq has) hd]
        exact hall _ (allSorted_append has hbs)
  | exists_ =>
      rw [show Term.quant .exists_ vs f = Term.exists_ vs f from rfl,
        show Term.quant .exists_ (vs ++ ws) g = Term.exists_ (vs ++ ws) g from rfl, holds_exists, holds_exists]
      constructor
      · rintro ⟨as, has, hh⟩
        have h1 := (hinner as has).1 hh
        rw [show Term.quant .exists_ ws g = Term.exists_ ws g from rfl, holds_exists] at h1
        obtain ⟨bs, hbs, h2⟩ := h1
        rw [Env.setAll_append env (AllSorted.length_eq hbs) (AllSorted.length_eq has) hd] at h2
        exact ⟨_, allSorted_append has hbs, h2⟩
      · rintro ⟨cs, hcs, hh⟩
        obtain ⟨as, bs, rfl, has, hbs⟩ := allSorted_split hcs
        refine ⟨as, has, (hinner as has).2 ?_⟩
        rw [show Term.quant .exists_ ws g = Term.exists_ ws g from rfl, holds_exists]
        refine ⟨bs, hbs, ?_⟩
        rwa [Env.setAll_append env (AllSorted.length_eq hbs) (AllSorted.length_eq has) hd]

theorem distinctVars_append_inv :
    ∀ {vs ws : List Var}, distinctVars (vs ++ ws) = true →
      distinctVars ws = true ∧ ∀ v ∈ vs, v ∉ ws
  | [], _, h => ⟨h, by simp⟩
  | v :: vs, ws, h => by
      simp only [List.cons_append, distinctVars, Bool.and_eq_true, Bool.not_eq_true',
        List.contains_eq_mem, decide_eq_false_iff_not] at h
      obtain ⟨hv, hrest⟩ := h
      obtain ⟨h1, h2⟩ := distinctVars_append_inv hrest
      refine ⟨h1, ?_⟩
      intro u hu
      rcases List.mem_cons.1 hu with rfl | hu
      · exact fun hin => hv (List.mem_append_right _ hin)
      · exact h2 u hu

/-- A term says what its own nesting of a quantifier, merged, says, when no variable of it is bound twice. -/
theorem holds_mergedPrenex (q : Quantifier) :
    ∀ (f : Term) (env : Env m), distinctVars (mergedPrenex q f).1 = true →
      (Holds m env f ↔ Holds m env (.quant q (mergedPrenex q f).1 (mergedPrenex q f).2))
  | .quant p vs f, env, hd => by
      by_cases hp : p = q
      · subst hp
        simp only [mergedPrenex, ite_true] at hd ⊢
        obtain ⟨hinner, hdis⟩ := distinctVars_append_inv hd
        exact holds_quant_append p hdis fun as _ => holds_mergedPrenex p f _ hinner
      · simp only [mergedPrenex, hp, ite_false]
        exact (holds_quant_nil q _).symm
  | .var _, _, _ | .bool _, _, _ | .int _, _, _ | .app _ _, _, _ | .witness _ _, _, _ => by
      simp only [mergedPrenex]
      exact (holds_quant_nil q _).symm

end Merge

theorem quantMergePrenex_is_sound : Sound quantMergePrenex := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold quantMergePrenex at h
  split at h
  · rename_i q vs f r
    split at h
    · simp only [Option.some.injEq] at h; subst h
      rename_i hr
      obtain ⟨ty, hl, hrs⟩ := sortOf_eq_inv hc
      obtain ⟨rfl, _, _⟩ := sortOf_quant_inv hl
      rw [holds_eq]
      apply value_eq_of_holds_iff m hEnv hl hrs
      subst hr
      obtain ⟨_, hbinds, _⟩ := sortOf_quant_inv hrs
      simp only [bindsWell, Bool.and_eq_true] at hbinds
      obtain ⟨hinner, hdis⟩ := distinctVars_append_inv hbinds.1.2
      exact holds_quant_append q hdis fun as _ => holds_mergedPrenex q f _ hinner
    · simp at h
  · simp at h

/-! ## `quant-miniscope-or` -/

/-- The variables a disjunct `g` of the right side takes for its `f` on the left: none when it is `f` itself,
or those of the `∀` over `f` that it is. -/
def binderOf (f g : Term) : Option (List Var) :=
  if g = f then some []
  else
    match g with
    | .quant .forall_ xs b => if b = f then some xs else none
    | _ => none

/-- The variables the disjuncts take, one after the other, when each is its own disjunct alone or under a `∀`. -/
def bindersOf : List Term → List Term → Option (List Var)
  | [], [] => some []
  | f :: fs, g :: gs =>
      match binderOf f g, bindersOf fs gs with
      | some xs, some ys => some (xs ++ ys)
      | _, _ => none
  | _, _ => none

/-- `(∀ xs. f₁ ∨ … ∨ fₙ) = g₁ ∨ … ∨ gₙ`, each `gᵢ` being `fᵢ` or `∀ xsᵢ. fᵢ`, as cvc5's `quant-miniscope-or`
has it: the `xsᵢ` are `xs` handed out in order, and no variable of `xs` is free on the right. The sort check
asks that no variable is bound twice, so each `fᵢ` uses no variable of `xs` but its own `xsᵢ`. -/
def quantMiniscopeOr : RuleFn
  | _, _, [.eq (.forall_ vs (.or fs)) (.or gs)] =>
      if bindersOf fs gs = some vs ∧ vs.all (fun v => !Term.hasFree v (.or gs)) then
        some (.eq (.forall_ vs (.or fs)) (.or gs))
      else none
  | _, _, _ => none

section MiniscopeOr

variable {sig : Signature} {m : Model sig}

/-- A variable free in one of a list's terms is free in the list. -/
theorem mem_freeVarsList {x : Var} {t : Term} :
    ∀ {ts : List Term}, t ∈ ts → x ∈ Term.freeVars t → x ∈ Term.freeVarsList ts
  | [], h, _ => by simp at h
  | u :: us, h, hx => by
      simp only [Term.freeVarsList, List.mem_append]
      rcases List.mem_cons.1 h with rfl | h
      · exact Or.inl hx
      · exact Or.inr (mem_freeVarsList h hx)

/-- A variable not free in a quantified term, and not bound by it, is not free in its body. -/
theorem hasFree_body {q : Quantifier} {xs : List Var} {b : Term} {v : Var} (hv : v ∉ xs)
    (h : Term.hasFree v (.quant q xs b) = false) : Term.hasFree v b = false := by
  simp only [Term.hasFree, Term.freeVars, List.contains_eq_mem, decide_eq_false_iff_not,
    List.mem_filter, not_and, Bool.not_eq_true'] at h ⊢
  intro hb
  exact h hb (by simpa using hv)

/-- A variable a disjunct doesn't take, and isn't free in it, isn't free in its own `f`. -/
theorem hasFree_of_binderOf {f g : Term} {xs : List Var} (hb : binderOf f g = some xs) {v : Var}
    (hv : v ∉ xs) (h : Term.hasFree v g = false) : Term.hasFree v f = false := by
  unfold binderOf at hb
  split at hb
  · rename_i hg; subst hg; exact h
  · split at hb
    · rename_i xs' b
      split at hb
      · rename_i hbf
        simp only [Option.some.injEq] at hb
        subst hb; subst hbf
        exact hasFree_body hv h
      · simp at hb
    · simp at hb

/-- A disjunct holds when its `f` holds for every value of the variables it takes. -/
theorem holds_binderOf {f g : Term} {xs : List Var} (hb : binderOf f g = some xs) (env : Env m) :
    Holds m env g ↔ ∀ as, m.AllSorted as (xs.map (·.ty)) → Holds m (env.setAll xs as) f := by
  unfold binderOf at hb
  split at hb
  · rename_i hg
    simp only [Option.some.injEq] at hb
    subst hb; subst hg
    constructor
    · intro h as has
      cases has
      exact h
    · intro h
      exact h [] .nil
  · split at hb
    · rename_i xs' b
      split at hb
      · rename_i hbf
        simp only [Option.some.injEq] at hb
        subst hb; subst hbf
        exact holds_forall _ _
      · simp at hb
    · simp at hb

/-- A formula none of these variables is free in holds whatever they hold. -/
theorem holds_setAll_not_free {vs : List Var} (as : List (Value m.carrier)) (t : Term) (env : Env m)
    (h : ∀ v ∈ vs, Term.hasFree v t = false) : Holds m (env.setAll vs as) t ↔ Holds m env t := by
  simp only [Holds, eval_setAll_not_free as t env h]

/-- `∀ xs` over the disjunction of the `fs` is the disjunction of the `gs`, the variables handed out as
`bindersOf` reads them, none bound twice and none free in any `g`. -/
theorem holds_miniscopeOr : ∀ {fs gs : List Term} {vs : List Var}, bindersOf fs gs = some vs →
    distinctVars vs = true → (∀ v ∈ vs, ∀ g ∈ gs, Term.hasFree v g = false) → ∀ (env : Env m),
    ((∀ as, m.AllSorted as (vs.map (·.ty)) → ∃ f ∈ fs, Holds m (env.setAll vs as) f) ↔
      ∃ g ∈ gs, Holds m env g)
  | [], [], vs, hb, _, _, env => by
      simp only [bindersOf, Option.some.injEq] at hb
      subst hb
      simp only [List.not_mem_nil, false_and, exists_false, iff_false, not_forall]
      exact ⟨[], .nil, fun h => h⟩
  | f :: fs, g :: gs, vs, hb, hd, hfree, env => by
      simp only [bindersOf] at hb
      split at hb
      · rename_i xs ys hx hy
        simp only [Option.some.injEq] at hb
        subst hb
        obtain ⟨hdy, hdis⟩ := distinctVars_append_inv hd
        have ih := holds_miniscopeOr hy hdy fun v hv g' hg' =>
          hfree v (List.mem_append_right _ hv) g' (List.mem_cons_of_mem _ hg')
        have hfy : ∀ y ∈ ys, Term.hasFree y f = false := fun y hy' =>
          hasFree_of_binderOf hx (fun hin => hdis y hin hy') (hfree y (List.mem_append_right _ hy') g (by simp))
        have hgx : ∀ g' ∈ gs, ∀ x ∈ xs, Term.hasFree x g' = false := fun g' hg' x hx' =>
          hfree x (List.mem_append_left _ hx') g' (List.mem_cons_of_mem _ hg')
        -- What the rest of the disjuncts say doesn't depend on the variables the first takes.
        have hrest : ∀ as1, m.AllSorted as1 (xs.map (·.ty)) →
            ((∀ as2, m.AllSorted as2 (ys.map (·.ty)) →
                ∃ f' ∈ fs, Holds m ((env.setAll xs as1).setAll ys as2) f') ↔
              ∃ g' ∈ gs, Holds m env g') := by
          intro as1 _
          rw [ih (env.setAll xs as1)]
          constructor
          · rintro ⟨g', hg', hh⟩
            exact ⟨g', hg', (holds_setAll_not_free as1 g' env (hgx g' hg')).1 hh⟩
          · rintro ⟨g', hg', hh⟩
            exact ⟨g', hg', (holds_setAll_not_free as1 g' env (hgx g' hg')).2 hh⟩
        have hsplit : ∀ as1 as2, m.AllSorted as1 (xs.map (·.ty)) → m.AllSorted as2 (ys.map (·.ty)) →
            env.setAll (xs ++ ys) (as1 ++ as2) = (env.setAll xs as1).setAll ys as2 := fun as1 as2 h1 h2 =>
          (Env.setAll_append env (AllSorted.length_eq h2) (AllSorted.length_eq h1) hdis).symm
        simp only [List.mem_cons, exists_eq_or_imp]
        rw [holds_binderOf hx]
        constructor
        · intro hall
          by_cases hc : ∃ g' ∈ gs, Holds m env g'
          · exact Or.inr hc
          · refine Or.inl fun as1 has1 => ?_
            have hno := mt (hrest as1 has1).1 hc
            simp only [not_forall] at hno
            obtain ⟨as2, has2, hnf⟩ := hno
            have hh := hall (as1 ++ as2) (allSorted_append has1 has2)
            rw [hsplit as1 as2 has1 has2] at hh
            rcases hh with hh | hh
            · exact (holds_setAll_not_free as2 f _ hfy).1 hh
            · exact absurd hh hnf
        · intro hor cs hcs
          obtain ⟨as1, as2, rfl, has1, has2⟩ := allSorted_split hcs
          rw [hsplit as1 as2 has1 has2]
          rcases hor with hf | hc
          · exact Or.inl ((holds_setAll_not_free as2 f _ hfy).2 (hf as1 has1))
          · exact Or.inr ((hrest as1 has1).2 hc as2 has2)
      · simp at hb
  | [], _ :: _, _, hb, _, _, _ | _ :: _, [], _, hb, _, _, _ => by simp [bindersOf] at hb

end MiniscopeOr

theorem quantMiniscopeOr_is_sound : Sound quantMiniscopeOr := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold quantMiniscopeOr at h
  split at h
  · rename_i vs fs gs
    split at h
    · simp only [Option.some.injEq] at h; subst h
      rename_i hcond
      obtain ⟨hb, hall⟩ := hcond
      obtain ⟨ty, hl, hrs⟩ := sortOf_eq_inv hc
      obtain ⟨rfl, hbinds, _⟩ := sortOf_quant_inv hl
      have hd : distinctVars vs = true := by
        simp only [bindsWell, Bool.and_eq_true] at hbinds
        exact hbinds.1.2
      have hfree : ∀ v ∈ vs, ∀ g ∈ gs, Term.hasFree v g = false := by
        intro v hv g hg
        have hn := List.all_eq_true.1 hall v hv
        simp only [Bool.not_eq_true', Term.hasFree, Term.freeVars, List.contains_eq_mem,
          decide_eq_false_iff_not] at hn ⊢
        exact fun hin => hn (mem_freeVarsList hg hin)
      rw [holds_eq]
      apply value_eq_of_holds_iff m hEnv hl hrs
      rw [holds_forall, holds_or]
      simp only [holds_or]
      exact holds_miniscopeOr hb hd hfree env
    · simp at h
  · simp at h

end Checker
