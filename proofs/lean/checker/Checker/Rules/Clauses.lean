import Checker.Rules.Common

/-!
# Clauses: resolution, reordering and flattening

A clause is a formula read as a list of literals. cvc5's `chain_m_resolution` is a chain of
`resolution` steps ending in a `reordering`, so it needs no row of its own.
-/

namespace Checker

/-- Read a formula as the literals of a clause. -/
def literalsOf : Term → List Term
  | .or ls => ls
  | .bool false => []
  | t => [t]

/-- Write literals as a clause: no literal is `false`, and one literal stands alone. -/
def clauseOf : List Term → Term
  | [] => .false_
  | [l] => l
  | ls => .or ls

section Lemmas

variable {sig : Signature} {m : Model sig} {env : Env m}

theorem holds_iff_literal (t : Term) :
    Holds m env t ↔ ∃ l ∈ literalsOf t, Holds m env l := by
  unfold literalsOf
  split <;> simp

theorem holds_clauseOf (ls : List Term) :
    Holds m env (clauseOf ls) ↔ ∃ l ∈ ls, Holds m env l := by
  unfold clauseOf
  split <;> simp

end Lemmas

/-- Resolve two clauses on `l`. With `pol` true, `l` is taken out of the first clause and `¬ l`
out of the second; with `pol` false, the other way round. What is left of both is true. -/
def resolution : RuleFn
  | _, [c₁, c₂], [.bool pol, l] =>
      let inFirst := if pol then l else .not l
      let inSecond := if pol then .not l else l
      some (clauseOf ((literalsOf c₁).filter (· ≠ inFirst) ++
        (literalsOf c₂).filter (· ≠ inSecond)))
  | _, _, _ => none

theorem resolution_is_sound : Sound resolution := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold resolution at h
  split at h
  · rename_i c₁ c₂ pol l
    simp only [Option.some.injEq] at h
    subst h
    simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq] at hp
    obtain ⟨h₁, h₂⟩ := hp
    rw [holds_iff_literal] at h₁ h₂
    obtain ⟨l₁, hl₁, ht₁⟩ := h₁
    obtain ⟨l₂, hl₂, ht₂⟩ := h₂
    rw [holds_clauseOf]
    simp only [List.mem_append, List.mem_filter, decide_eq_true_eq]
    have hnot := holds_not (m := m) (env := env) l
    by_cases hl : Holds m env l <;> cases pol <;> simp_all
    · refine ⟨l₁, .inl ⟨hl₁, ?_⟩, ht₁⟩
      intro he; subst he; simp_all
    · refine ⟨l₂, .inr ⟨hl₂, ?_⟩, ht₂⟩
      intro he; subst he; simp_all
    · refine ⟨l₂, .inr ⟨hl₂, ?_⟩, ht₂⟩
      intro he; subst he; simp_all
    · refine ⟨l₁, .inl ⟨hl₁, ?_⟩, ht₁⟩
      intro he; subst he; simp_all
  · simp at h

/-- A clause gives any clause holding at least its literals, in any order and with repeats. -/
def reordering : RuleFn
  | _, [c₁], [c₂] =>
      if (literalsOf c₁).all (fun l => (literalsOf c₂).contains l) then some c₂ else none
  | _, _, _ => none

theorem reordering_is_sound : Sound reordering := by
  open_rule reordering
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i hall
    simp only [List.all_eq_true, List.contains_iff_mem] at hall
    rw [holds_iff_literal] at hp ⊢
    obtain ⟨l, hl, ht⟩ := hp
    exact ⟨l, hall l hl, ht⟩
  · simp at h

/-! ## Flattening nested `or` and `and` -/

mutual
  /-- The literals of nested `or`s. -/
  def flattenOr : Term → List Term
    | .app .or ls => flattenOrList ls
    | .bool false => []
    | t => [t]

  def flattenOrList : List Term → List Term
    | [] => []
    | t :: ts => flattenOr t ++ flattenOrList ts
end

mutual
  /-- The conjuncts of nested `and`s. -/
  def flattenAnd : Term → List Term
    | .app .and ls => flattenAndList ls
    | .bool true => []
    | t => [t]

  def flattenAndList : List Term → List Term
    | [] => []
    | t :: ts => flattenAnd t ++ flattenAndList ts
end

section Lemmas

variable {sig : Signature} {m : Model sig} {env : Env m}

mutual
  theorem holds_flattenOr : ∀ t : Term,
      Holds m env t ↔ ∃ l ∈ flattenOr t, Holds m env l
    | .var _ | .int _ | .bind _ _ _ => by simp [flattenOr]
    | .bool b => by cases b <;> simp [flattenOr]
    | .app h ls => by
        cases h
        case or =>
          simp only [flattenOr]
          rw [← holds_flattenOrList ls]
          simp
        all_goals simp [flattenOr]

  theorem holds_flattenOrList : ∀ ts : List Term,
      (∃ t ∈ ts, Holds m env t) ↔ ∃ l ∈ flattenOrList ts, Holds m env l
    | [] => by simp [flattenOrList]
    | t :: ts => by
        simp only [flattenOrList, List.mem_cons, List.mem_append, or_and_right, exists_or,
          exists_eq_left]
        rw [← holds_flattenOr t, ← holds_flattenOrList ts]
end

mutual
  theorem holds_flattenAnd : ∀ t : Term,
      Holds m env t ↔ ∀ l ∈ flattenAnd t, Holds m env l
    | .var _ | .int _ | .bind _ _ _ => by simp [flattenAnd]
    | .bool b => by cases b <;> simp [flattenAnd]
    | .app h ls => by
        cases h
        case and =>
          simp only [flattenAnd]
          rw [← holds_flattenAndList ls]
          simp
        all_goals simp [flattenAnd]

  theorem holds_flattenAndList : ∀ ts : List Term,
      (∀ t ∈ ts, Holds m env t) ↔ ∀ l ∈ flattenAndList ts, Holds m env l
    | [] => by simp [flattenAndList]
    | t :: ts => by
        simp only [flattenAndList, List.mem_cons, List.mem_append, or_imp, forall_and, forall_eq]
        rw [← holds_flattenAnd t, ← holds_flattenAndList ts]
end

end Lemmas

def sameMembers (as bs : List Term) : Bool :=
  as.all (bs.contains ·) && bs.all (as.contains ·)

theorem sameMembers_spec {as bs : List Term} (h : sameMembers as bs = true) :
    (∀ a ∈ as, a ∈ bs) ∧ ∀ b ∈ bs, b ∈ as := by
  simpa [sameMembers] using h

/-- Two formulas are equal when flattening their `or`s, or their `and`s, gives the same members:
order, nesting and repeats don't matter. This is cvc5's `aci_norm` on Booleans. -/
def aciNorm : RuleFn
  | sig, [], [.eq a b] =>
      if sortOf sig a = some .bool ∧
          (sameMembers (flattenOr a) (flattenOr b) ∨ sameMembers (flattenAnd a) (flattenAnd b))
      then some (.eq a b) else none
  | _, _, _ => none

theorem aciNorm_is_sound : Sound aciNorm := by
  open_rule aciNorm
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i hcond
    obtain ⟨hsort, hsame⟩ := hcond
    obtain ⟨t, h1, h2⟩ := sortOf_eq_inv hc
    rw [hsort] at h1; simp only [Option.some.injEq] at h1; subst h1
    simp only [holds_eq]
    apply value_eq_of_holds_iff m hEnv hsort h2
    rcases hsame with hs | hs
    · obtain ⟨hab, hba⟩ := sameMembers_spec hs
      rw [holds_flattenOr, holds_flattenOr (t := _)]
      exact ⟨fun ⟨l, hl, ht⟩ => ⟨l, hab l hl, ht⟩, fun ⟨l, hl, ht⟩ => ⟨l, hba l hl, ht⟩⟩
    · obtain ⟨hab, hba⟩ := sameMembers_spec hs
      rw [holds_flattenAnd, holds_flattenAnd (t := _)]
      exact ⟨fun h l hl => h l (hba l hl), fun h l hl => h l (hab l hl)⟩
  · simp at h

end Checker
