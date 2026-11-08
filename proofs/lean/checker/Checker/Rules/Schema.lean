import Checker.Rules.Common

/-!
# Rows stated as data

Most rows of the rule table say what they do outright: their variables with their kinds, the shapes
of their premises and arguments, and their conclusion. `Row.apply` applies such a row: it matches the
shapes against what a step gives and builds the conclusion, and that is all it does.

A row's soundness is a statement about the row alone, `Row.Valid`: at any values of its variables, of
the kinds it says, if its premises hold its conclusion holds. `Row.apply_is_sound` then gives the rule's
soundness for every use of it, so a row's own proof never mentions matching.
-/

namespace Checker

/-- What a row's variable may hold. `any` is a term of any sort, `array` a map, and `index` a term of
a scalar sort, which is what can key a map. -/
inductive Kind where
  | bool | int | any | array | index
  deriving DecidableEq, Repr

/-- A variable of a row, in the row's shapes. Its sort there means nothing: its kind says. -/
def rowVar (x : Name) : Term := .var ⟨x, .bool⟩

structure Row where
  name : String
  vars : List (Name × Kind)
  premises : List Term
  args : List Term
  conclusion : Term
  deriving Repr

/-- What a row's variables stand for so far. -/
abbrev Matching := List (Var × Term)

mutual
  /-- Matches a shape against a term. A variable seen before must stand for the same term. -/
  def matchShape : Term → Term → Matching → Option Matching
    | .var v, t, σ =>
        match σ.lookup v with
        | some u => if u = t then some σ else none
        | none => some ((v, t) :: σ)
    | .bool a, .bool b, σ => if a = b then some σ else none
    | .int a, .int b, σ => if a = b then some σ else none
    | .app h ps, .app g ts, σ => if h = g then matchShapes ps ts σ else none
    | _, _, _ => none

  def matchShapes : List Term → List Term → Matching → Option Matching
    | [], [], σ => some σ
    | p :: ps, t :: ts, σ =>
        match matchShape p t σ with
        | some σ' => matchShapes ps ts σ'
        | none => none
    | _, _, _ => none
end

mutual
  /-- Builds a shape from what its variables stand for. A shape holds no binder. -/
  def buildShape (σ : Matching) : Term → Option Term
    | .var v => σ.lookup v
    | .bool b => some (.bool b)
    | .int n => some (.int n)
    | .app h ps => (buildShapes σ ps).map (.app h)
    | .bind _ _ _ => none

  def buildShapes (σ : Matching) : List Term → Option (List Term)
    | [] => some []
    | p :: ps =>
        match buildShape σ p, buildShapes σ ps with
        | some t, some ts => some (t :: ts)
        | _, _ => none
end

/-- Whether a term may fill a variable of this kind. -/
def Kind.fits (sig : Signature) (t : Term) : Kind → Bool
  | .bool => sortOf sig t == some .bool
  | .int => sortOf sig t == some .int
  | .any => true
  | .array => match sortOf sig t with
      | some (.map _ _) => true
      | _ => false
  | .index => (sortOf sig t).any Ty.isScalar

def Row.kindsFit (r : Row) (sig : Signature) (σ : Matching) : Bool :=
  r.vars.all fun (x, k) =>
    match σ.lookup ⟨x, .bool⟩ with
    | some t => k.fits sig t
    | none => false

/-- Applies a row. -/
def Row.apply (r : Row) : RuleFn := fun sig premises args =>
  match matchShapes r.premises premises [] with
  | none => none
  | some σ =>
      match matchShapes r.args args σ with
      | none => none
      | some σ' => if r.kindsFit sig σ' then buildShape σ' r.conclusion else none

/-- What a value of this kind is. -/
def Kind.Holds {C : Name → Type} (k : Kind) (v : Value C) : Prop :=
  match k with
  | .bool => ∃ b, v = .ofBool b
  | .int => ∃ n, v = .ofInt n
  | .any => True
  | .array => ∃ entries, v = .map entries
  | .index => ∃ s, v = .scalar s

/-- A row is valid: at any values of its variables, of its kinds, its premises give its conclusion. -/
def Row.Valid (r : Row) : Prop :=
  ∀ (sig : Signature) (m : Model sig) (ρ : Env m),
    (∀ x k, (x, k) ∈ r.vars → k.Holds (ρ ⟨x, .bool⟩)) →
    (∀ p ∈ r.premises, Holds m ρ p) → Holds m ρ r.conclusion

section Soundness

variable {sig : Signature} {m : Model sig} {env : Env m}

/-- What a matching makes its variables worth. -/
noncomputable def valuesOf (m : Model sig) (env : Env m) (σ : Matching) : Env m :=
  fun v =>
    match σ.lookup v with
    | some t => eval m t env
    | none => env v

mutual
  /-- Building a shape gives a term with the shape's value at what its variables are worth. -/
  theorem eval_buildShape (σ : Matching) : ∀ {p t : Term}, buildShape σ p = some t →
      eval m t env = eval m p (valuesOf m env σ)
    | .var v, t, h => by
        simp only [buildShape] at h
        simp [valuesOf, h]
    | .bool _, t, h | .int _, t, h => by
        simp only [buildShape, Option.some.injEq] at h; subst h; simp
    | .app f ps, t, h => by
        simp only [buildShape, Option.map_eq_some_iff] at h
        obtain ⟨ts, hts, rfl⟩ := h
        simp only [eval, evalList_buildShapes σ hts]
    | .bind _ _ _, t, h => by simp [buildShape] at h

  theorem evalList_buildShapes (σ : Matching) : ∀ {ps ts : List Term}, buildShapes σ ps = some ts →
      evalList m ts env = evalList m ps (valuesOf m env σ)
    | [], ts, h => by
        simp only [buildShapes, Option.some.injEq] at h; subst h; rfl
    | p :: ps, ts, h => by
        simp only [buildShapes] at h
        split at h
        · rename_i t rest h1 h2
          simp only [Option.some.injEq] at h; subst h
          simp only [evalList, eval_buildShape σ h1, evalList_buildShapes σ h2]
        · simp at h
end

/-- A matching only grows: what it said a variable stood for, it still says. -/
def Grows (σ σ' : Matching) : Prop := ∀ v t, σ.lookup v = some t → σ'.lookup v = some t

theorem Grows.refl (σ : Matching) : Grows σ σ := fun _ _ h => h

theorem Grows.trans {a b c : Matching} (h₁ : Grows a b) (h₂ : Grows b c) : Grows a c :=
  fun v t h => h₂ v t (h₁ v t h)

mutual
  theorem buildShape_grows {σ σ' : Matching} (hg : Grows σ σ') : ∀ {p t : Term},
      buildShape σ p = some t → buildShape σ' p = some t
    | .var v, t, h => by
        simp only [buildShape] at h ⊢; exact hg v t h
    | .bool _, t, h | .int _, t, h => by simpa [buildShape] using h
    | .app f ps, t, h => by
        simp only [buildShape, Option.map_eq_some_iff] at h ⊢
        obtain ⟨ts, hts, rfl⟩ := h
        exact ⟨ts, buildShapes_grows hg hts, rfl⟩
    | .bind _ _ _, t, h => by simp [buildShape] at h

  theorem buildShapes_grows {σ σ' : Matching} (hg : Grows σ σ') : ∀ {ps ts : List Term},
      buildShapes σ ps = some ts → buildShapes σ' ps = some ts
    | [], ts, h => by simpa [buildShapes] using h
    | p :: ps, ts, h => by
        simp only [buildShapes] at h ⊢
        split at h
        · rename_i t rest h1 h2
          simp only [Option.some.injEq] at h; subst h
          simp only [buildShape_grows hg h1, buildShapes_grows hg h2]
        · simp at h
end

mutual
  /-- A shape that matches a term builds back to that term, under what the matching found. -/
  theorem matchShape_spec : ∀ {p t : Term} {σ σ' : Matching}, matchShape p t σ = some σ' →
      Grows σ σ' ∧ buildShape σ' p = some t
    | .var v, t, σ, σ', h => by
        simp only [matchShape] at h
        split at h
        · rename_i u hu
          split at h
          · rename_i he
            simp only [Option.some.injEq] at h; subst h; subst he
            exact ⟨Grows.refl _, by simpa [buildShape] using hu⟩
          · simp at h
        · rename_i hu
          simp only [Option.some.injEq] at h; subst h
          refine ⟨fun w u hw => ?_, by simp [buildShape, List.lookup]⟩
          simp only [List.lookup]
          split
          · rename_i hwv
            simp only [beq_iff_eq] at hwv; subst hwv
            rw [hu] at hw; simp at hw
          · exact hw
    | .bool a, .bool b, σ, σ', h => by
        simp only [matchShape] at h
        split at h
        · rename_i he; subst he
          simp only [Option.some.injEq] at h; subst h
          exact ⟨Grows.refl _, by simp [buildShape]⟩
        · simp at h
    | .int a, .int b, σ, σ', h => by
        simp only [matchShape] at h
        split at h
        · rename_i he; subst he
          simp only [Option.some.injEq] at h; subst h
          exact ⟨Grows.refl _, by simp [buildShape]⟩
        · simp at h
    | .app f ps, .app g ts, σ, σ', h => by
        simp only [matchShape] at h
        split at h
        · rename_i he; subst he
          obtain ⟨hg, hb⟩ := matchShapes_spec h
          exact ⟨hg, by simp [buildShape, hb]⟩
        · simp at h
    | .bool _, .var _, _, _, h | .bool _, .int _, _, _, h | .bool _, .app _ _, _, _, h
    | .bool _, .bind _ _ _, _, _, h | .int _, .var _, _, _, h | .int _, .bool _, _, _, h
    | .int _, .app _ _, _, _, h | .int _, .bind _ _ _, _, _, h | .app _ _, .var _, _, _, h
    | .app _ _, .bool _, _, _, h | .app _ _, .int _, _, _, h | .app _ _, .bind _ _ _, _, _, h
    | .bind _ _ _, _, _, _, h => by simp [matchShape] at h

  theorem matchShapes_spec : ∀ {ps ts : List Term} {σ σ' : Matching},
      matchShapes ps ts σ = some σ' → Grows σ σ' ∧ buildShapes σ' ps = some ts
    | [], [], σ, σ', h => by
        simp only [matchShapes, Option.some.injEq] at h; subst h
        exact ⟨Grows.refl _, by simp [buildShapes]⟩
    | p :: ps, t :: ts, σ, σ', h => by
        simp only [matchShapes] at h
        split at h
        · rename_i σ₁ h₁
          obtain ⟨hg₁, hb₁⟩ := matchShape_spec h₁
          obtain ⟨hg₂, hb₂⟩ := matchShapes_spec h
          refine ⟨hg₁.trans hg₂, ?_⟩
          simp [buildShapes, buildShape_grows hg₂ hb₁, hb₂]
        · simp at h
    | [], _ :: _, _, _, h | _ :: _, [], _, _, h => by simp [matchShapes] at h
end

/-- A term that fits a kind has a value of that kind. -/
theorem Kind.holds_of_fits (hEnv : env.Sorted) {k : Kind} {t : Term} (h : k.fits sig t = true) :
    k.Holds (eval m t env) := by
  cases k with
  | bool =>
      simp only [Kind.fits, beq_iff_eq] at h
      exact (eval_sorted m hEnv t h).bool_of
  | int =>
      simp only [Kind.fits, beq_iff_eq] at h
      exact (eval_sorted m hEnv t h).int_of
  | any => trivial
  | array =>
      simp only [Kind.fits] at h
      split at h
      · rename_i hty
        have hv := eval_sorted m hEnv t hty
        generalize eval m t env = v at hv ⊢
        cases hv with
        | scalar hs => cases hs
        | map _ => exact ⟨_, rfl⟩
      · simp at h
  | index =>
      simp only [Kind.fits, Option.any_eq_true] at h
      obtain ⟨ty, hty, hs⟩ := h
      obtain ⟨s, hv, _⟩ := (eval_sorted m hEnv t hty).scalar_of hs
      exact ⟨s, hv⟩

/-- **A valid row is a sound rule.** Whatever a step gives it, what the row builds is true. -/
theorem Row.apply_is_sound {r : Row} (hr : r.Valid) : Sound r.apply := by
  intro sig premises args c h _ _ m env hEnv hp
  simp only [Row.apply] at h
  split at h
  · simp at h
  · rename_i σ hσ
    split at h
    · simp at h
    · rename_i σ' hσ'
      split at h
      · rename_i hfit
        obtain ⟨_, hb₁⟩ := matchShapes_spec hσ
        obtain ⟨hg₂, _⟩ := matchShapes_spec hσ'
        have hb₁' := buildShapes_grows hg₂ hb₁
        have hconcl := eval_buildShape (m := m) (env := env) σ' h
        simp only [Holds, hconcl]
        refine hr sig m (valuesOf m env σ') ?_ ?_
        · intro x k hmem
          simp only [Row.kindsFit, List.all_eq_true] at hfit
          have := hfit (x, k) hmem
          simp only at this
          split at this
          · rename_i t ht
            simp only [valuesOf, ht]
            exact Kind.holds_of_fits hEnv this
          · simp at this
        · intro p hmem
          have hlist := evalList_buildShapes (m := m) (env := env) σ' hb₁'
          simp only [evalList_eq_map] at hlist
          have hall : ∀ q ∈ r.premises.map (eval m · (valuesOf m env σ')),
              q.asBool = true := by
            rw [← hlist]
            simp only [List.mem_map, forall_exists_index, and_imp, forall_apply_eq_imp_iff₂]
            exact fun q hq => hp q hq
          exact hall _ (List.mem_map_of_mem hmem)
      · simp at h

end Soundness

/-! ## What the rows' proofs use -/

/-- Closes what's left of a row about integers. -/
macro "row_arith" : tactic => `(tactic| (first | omega | (simp [Head.sumOf] <;> omega)))

end Checker
