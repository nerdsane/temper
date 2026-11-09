import Checker.Rules.Common

/-!
# Clauses: resolution, reordering and flattening

A clause is a formula read as a list of literals.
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

/-- What is left of a clause without a literal. A clause that is itself that literal, such as an
`or` that is one literal of a bigger clause, leaves nothing. -/
def withoutLiteral (l c : Term) : List Term :=
  if c = l then [] else (literalsOf c).erase l

theorem holds_withoutLiteral {sig : Signature} {m : Model sig} {env : Env m} {l c : Term}
    (hc : Holds m env c) (hl : ¬ Holds m env l) :
    ∃ k ∈ withoutLiteral l c, Holds m env k := by
  unfold withoutLiteral
  split
  · rename_i he; subst he; exact (hl hc).elim
  · obtain ⟨k, hk, ht⟩ := (holds_iff_literal c).1 hc
    refine ⟨k, ?_, ht⟩
    exact (List.mem_erase_of_ne fun he : k = l => hl (he ▸ ht)).2 hk

/-- The literal a clause on the polarity's side holds, and the one on the other side. -/
def pivotSides (pol : Bool) (l : Term) : Term × Term :=
  if pol then (l, .not l) else (.not l, l)

theorem pivotSides_opposite {sig : Signature} {m : Model sig} {env : Env m} (pol : Bool) (l : Term) :
    Holds m env (pivotSides pol l).1 ↔ ¬ Holds m env (pivotSides pol l).2 := by
  cases pol <;> simp [pivotSides]

/-- Resolve two clauses on `l`. With `pol` true, `l` is taken out of the first clause and `¬ l`
out of the second; with `pol` false, the other way round. What is left of both is true. -/
def resolution : RuleFn
  | sig, [c₁, c₂], [.bool pol, l] =>
      if sortOf sig l = some .bool then
        some (clauseOf (withoutLiteral (pivotSides pol l).1 c₁ ++
          withoutLiteral (pivotSides pol l).2 c₂))
      else none
  | _, _, _ => none

theorem resolution_is_sound : Sound resolution := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold resolution at h
  split at h
  · rename_i c₁ c₂ pol l
    split at h
    · simp only [Option.some.injEq] at h
      subst h
      simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq] at hp
      obtain ⟨h₁, h₂⟩ := hp
      rw [holds_clauseOf]
      simp only [List.mem_append]
      by_cases hfirst : Holds m env (pivotSides pol l).1
      · obtain ⟨k, hk, ht⟩ := holds_withoutLiteral h₂ ((pivotSides_opposite pol l).1 hfirst)
        exact ⟨k, .inr hk, ht⟩
      · obtain ⟨k, hk, ht⟩ := holds_withoutLiteral h₁ hfirst
        exact ⟨k, .inl hk, ht⟩
    · simp at h
  · simp at h

/-! ## A chain of resolutions -/

/-- A clause's literals, a clause that is the pivot itself being one literal. -/
def readClause (pivot : Option Term) (c : Term) : List Term :=
  if pivot = some c then [c] else literalsOf c

theorem holds_readClause {sig : Signature} {m : Model sig} {env : Env m} {c : Term}
    (pivot : Option Term) (hc : Holds m env c) : ∃ k ∈ readClause pivot c, Holds m env k := by
  unfold readClause
  split
  · exact ⟨c, by simp, hc⟩
  · exact (holds_iff_literal c).1 hc

/-- One step along the chain: the literals so far without this side's pivot, and the next clause's
literals without the other side's. -/
def chainStep (acc : List Term) (clause : Term) (sides : Term × Term) : List Term :=
  acc.filter (· ≠ sides.1) ++ (readClause (some sides.2) clause).filter (· ≠ sides.2)

theorem holds_chainStep {sig : Signature} {m : Model sig} {env : Env m} {acc : List Term} {c : Term}
    {pol : Bool} {l : Term} (hacc : ∃ k ∈ acc, Holds m env k) (hc : Holds m env c) :
    ∃ k ∈ chainStep acc c (pivotSides pol l), Holds m env k := by
  simp only [chainStep, List.mem_append, List.mem_filter, decide_eq_true_eq]
  by_cases hfirst : Holds m env (pivotSides pol l).1
  · have hnot := (pivotSides_opposite (m := m) (env := env) pol l).1 hfirst
    obtain ⟨k, hk, ht⟩ := holds_readClause (some (pivotSides pol l).2) hc
    exact ⟨k, .inr ⟨hk, fun he => hnot (he ▸ ht)⟩, ht⟩
  · obtain ⟨k, hk, ht⟩ := hacc
    exact ⟨k, .inl ⟨hk, fun he => hfirst (he ▸ ht)⟩, ht⟩

/-- The literals left after resolving the rest of a chain, one clause with each polarity and pivot. -/
def chainLeft (sig : Signature) : List Term → List Term → List Term → List Term → Option (List Term)
  | acc, [], pols, ls =>
      match pols, ls with
      | [], [] => some acc
      | _, _ => none
  | _, _ :: _, [], _ | _, _ :: _, _ :: _, [] => none
  | acc, c :: cs, p :: pols, l :: ls =>
      match p with
      | .bool pol =>
          if sortOf sig l = some .bool then
            chainLeft sig (chainStep acc c (pivotSides pol l)) cs pols ls
          else none
      | _ => none

theorem holds_chainLeft {sig : Signature} {m : Model sig} {env : Env m} :
    ∀ {cs pols ls acc left : List Term}, chainLeft sig acc cs pols ls = some left →
      (∃ k ∈ acc, Holds m env k) → (∀ c ∈ cs, Holds m env c) → ∃ k ∈ left, Holds m env k
  | [], pols, ls, acc, left, h, hacc, _ => by
      simp only [chainLeft] at h
      split at h
      · simp only [Option.some.injEq] at h; subst h; exact hacc
      · simp at h
  | _ :: _, [], _, _, _, h, _, _ | _ :: _, _ :: _, [], _, _, h, _, _ => by simp [chainLeft] at h
  | c :: cs, p :: pols, l :: ls, acc, left, h, hacc, hcs => by
      simp only [chainLeft] at h
      split at h
      · split at h
        · simp only [List.mem_cons, forall_eq_or_imp] at hcs
          exact holds_chainLeft h (holds_chainStep hacc hcs.1) hcs.2
        · simp at h
      · simp at h

/-- Clauses, polarities and pivots, resolved in order as sets, leave literals the given clause holds,
so that clause follows. It may also be the one literal left, as itself. -/
def chainMResolution : RuleFn
  | sig, c₁ :: cs, [concluded, .list pols, .list ls] =>
      let firstPivot := match pols, ls with
        | .bool pol :: _, l :: _ => some (pivotSides pol l).1
        | _, _ => none
      match chainLeft sig (readClause firstPivot c₁) cs pols ls with
      | some left =>
          if (left.all (· = concluded) ∧ left ≠ []) ∨ left.all ((literalsOf concluded).contains ·)
          then some concluded else none
      | none => none
  | _, _, _ => none

theorem chainMResolution_is_sound : Sound chainMResolution := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold chainMResolution at h
  split at h
  · rename_i c₁ cs concluded pols ls
    dsimp only at h
    split at h
    · rename_i left hleft
      split at h
      · simp only [Option.some.injEq] at h; subst h
        rename_i hcond
        simp only [List.mem_cons, forall_eq_or_imp] at hp
        obtain ⟨k, hk, ht⟩ := holds_chainLeft hleft (holds_readClause _ hp.1) hp.2
        rcases hcond with ⟨hall, _⟩ | hall
        · simp only [List.all_eq_true, decide_eq_true_eq] at hall
          rw [← hall k hk]; exact ht
        · simp only [List.all_eq_true, List.contains_iff_mem] at hall
          exact (holds_iff_literal _).2 ⟨k, hall k hk, ht⟩
      · simp at h
    · simp at h
  · simp at h

/-! ## A chain of resolutions, as cvc5 computes what it leaves -/

/-- A clause as `eo::list_diff` and `eo::list_concat` read it: an `or` is its items, `false` holds none, and
anything else is no list. -/
def clauseList : Term → Option (List Term)
  | .or ls => some ls
  | .bool false => some []
  | _ => none

theorem holds_of_clauseList {sig : Signature} {m : Model sig} {env : Env m} {c : Term} {items : List Term}
    (h : clauseList c = some items) (hc : Holds m env c) : ∃ k ∈ items, Holds m env k := by
  unfold clauseList at h
  split at h
  · simp only [Option.some.injEq] at h; subst h; simpa using hc
  · simp only [Option.some.injEq] at h; subst h; simp at hc
  · simp at h

/-- `eo::list_diff`: these items, where each of `bs` takes out one of them, the first it meets. -/
def listDiff : List Term → List Term → List Term
  | [], _ => []
  | a :: as, bs => if bs.contains a then listDiff as (bs.erase a) else a :: listDiff as bs

/-- An item none of `bs` is stays. -/
theorem mem_listDiff {k : Term} : ∀ {as bs : List Term}, k ∈ as → k ∉ bs → k ∈ listDiff as bs
  | a :: as, bs, hk, hb => by
      simp only [listDiff]
      split
      · rename_i hin
        have hne : k ≠ a := fun he => hb (he ▸ List.contains_iff_mem.1 hin)
        have hk' : k ∈ as := by simpa [hne] using hk
        exact mem_listDiff hk' fun he => hb (List.mem_of_mem_erase he)
      · by_cases he : k = a
        · simp [he]
        · have hk' : k ∈ as := by simpa [he] using hk
          exact List.mem_cons_of_mem _ (mem_listDiff hk' hb)

/-- What the clauses after the first leave, read from the last back as cvc5's `$chain_m_resolve_rec` does, with
the pivots each takes out of what comes before it. Each clause gives up its own side of its pivot and the other
side of every pivot after it, once each. -/
def chainBack (sig : Signature) : List Term → List Term → List Term → Option (List Term × List Term)
  | [], [], [] => some ([], [])
  | c :: cs, .bool pol :: pols, l :: ls =>
      if sortOf sig l = some .bool then
        match chainBack sig cs pols ls with
        | some (left, pivots) =>
            if c = (pivotSides pol l).2 then some (left, (pivotSides pol l).1 :: pivots)
            else
              match clauseList c with
              | some items =>
                  some (listDiff items ((pivotSides pol l).2 :: pivots) ++ left,
                    (pivotSides pol l).1 :: pivots)
              | none => none
        | none => none
      else none
  | _, _, _ => none

/-- Some literal left holds, or no pivot taken out of what comes before does. -/
theorem holds_chainBack {sig : Signature} {m : Model sig} {env : Env m} :
    ∀ {cs pols ls left pivots : List Term}, chainBack sig cs pols ls = some (left, pivots) →
      (∀ c ∈ cs, Holds m env c) → (∃ k ∈ left, Holds m env k) ∨ ∀ p ∈ pivots, ¬ Holds m env p
  | [], [], [], left, pivots, h, _ => by
      simp only [chainBack, Option.some.injEq, Prod.mk.injEq] at h
      obtain ⟨rfl, rfl⟩ := h
      simp
  | c :: cs, p :: pols, l :: ls, left, pivots, h, hcs => by
      match p, h with
      | .bool pol, h =>
        simp only [chainBack] at h
        by_cases hsort : sortOf sig l = some .bool
        · simp only [hsort, ↓reduceIte] at h
          cases hrec : chainBack sig cs pols ls with
          | none => simp [hrec] at h
          | some r =>
            obtain ⟨left', pivots'⟩ := r
            simp only [hrec] at h
            simp only [List.mem_cons, forall_eq_or_imp] at hcs
            have ih := holds_chainBack (m := m) (env := env) hrec hcs.2
            have hopposite := pivotSides_opposite (m := m) (env := env) pol l
            by_cases hc : c = (pivotSides pol l).2
            · simp only [hc, ↓reduceIte, Option.some.injEq, Prod.mk.injEq] at h
              obtain ⟨rfl, rfl⟩ := h
              rcases ih with ih | ih
              · exact .inl ih
              · refine .inr ?_
                simp only [List.mem_cons, forall_eq_or_imp]
                exact ⟨fun hfirst => hopposite.1 hfirst (hc ▸ hcs.1), ih⟩
            · simp only [hc, ↓reduceIte] at h
              cases hitems : clauseList c with
              | none => simp [hitems] at h
              | some items =>
                simp only [hitems, Option.some.injEq, Prod.mk.injEq] at h
                obtain ⟨rfl, rfl⟩ := h
                rcases ih with ⟨k, hk, ht⟩ | ih
                · exact .inl ⟨k, List.mem_append_right _ hk, ht⟩
                · by_cases hfirst : Holds m env (pivotSides pol l).1
                  · refine .inl ?_
                    have hnot := hopposite.1 hfirst
                    obtain ⟨k, hk, ht⟩ := holds_of_clauseList hitems hcs.1
                    refine ⟨k, List.mem_append_left _ (mem_listDiff hk ?_), ht⟩
                    simp only [List.mem_cons, not_or]
                    exact ⟨fun he => hnot (he ▸ ht), fun he => ih k he ht⟩
                  · refine .inr ?_
                    simp only [List.mem_cons, forall_eq_or_imp]
                    exact ⟨hfirst, ih⟩
        · simp [hsort] at h
      | .var _, h | .int _, h | .app _ _, h | .quant _ _ _, h | .witness _ _, h => simp [chainBack] at h
  | [], _ :: _, _, _, _, h, _ | [], [], _ :: _, _, _, h, _ | _ :: _, [], _, _, _, h, _
  | _ :: _, _ :: _, [], _, _, h, _ => by simp [chainBack] at h

/-- This is cvc5's `chain_resolution`: the clause its `$chain_m_resolve` computes from clauses, polarities and
pivots, in the order it computes it, so the steps after it read the same literals in the same places. -/
def chainResolution : RuleFn
  | sig, c :: cs, [.list pols, .list ls] =>
      match chainBack sig cs pols ls with
      | some (left, first :: pivots) =>
          if c = first then some (clauseOf left)
          else
            match clauseList c with
            | some items => some (clauseOf (listDiff items (first :: pivots) ++ left))
            | none => none
      | _ => none
  | _, _, _ => none

theorem chainResolution_is_sound : Sound chainResolution := by
  intro sig premises args c' h hs hc' m env hEnv hp
  unfold chainResolution at h
  split at h
  · rename_i c cs pols ls
    simp only [List.mem_cons, forall_eq_or_imp] at hp
    split at h
    · rename_i left first pivots hback
      have ih := holds_chainBack (m := m) (env := env) hback hp.2
      split at h
      · rename_i hfirst
        simp only [Option.some.injEq] at h; subst h
        rw [holds_clauseOf]
        rcases ih with ih | ih
        · exact ih
        · simp only [List.mem_cons, forall_eq_or_imp] at ih
          exact (ih.1 (hfirst ▸ hp.1)).elim
      · split at h
        · rename_i items hitems
          simp only [Option.some.injEq] at h; subst h
          rw [holds_clauseOf]
          rcases ih with ⟨k, hk, ht⟩ | ih
          · exact ⟨k, List.mem_append_right _ hk, ht⟩
          · obtain ⟨k, hk, ht⟩ := holds_of_clauseList hitems hp.1
            exact ⟨k, List.mem_append_left _ (mem_listDiff hk fun he => ih k he ht), ht⟩
        · simp at h
    · simp at h
  · simp at h

/-- A clause gives the same clause with each literal kept at its first place. -/
def factoring : RuleFn
  | _, [c], _ => some (clauseOf (literalsOf c).eraseDups)
  | _, _, _ => none

theorem factoring_is_sound : Sound factoring := by
  open_rule factoring
  rename_i c
  rw [holds_clauseOf]
  obtain ⟨k, hk, ht⟩ := (holds_iff_literal c).1 hp
  exact ⟨k, List.mem_eraseDups.2 hk, ht⟩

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
    | .var _ | .int _ | .quant _ _ _ | .witness _ _ => by simp [flattenOr]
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
    | .var _ | .int _ | .quant _ _ _ | .witness _ _ => by simp [flattenAnd]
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

/-- Whether a term is an application of this head. -/
def Term.isApp (h : Head) : Term → Bool
  | .app g _ => g == h
  | _ => false

/-- Whether flattening the `and`s, if either side is one, or the `or`s, if either side is one, gives the
same members. Order, nesting and repeats don't matter, and one side may be the only item of the other's list:
`(or (and a b) false)` is `(and a b)` under the `or`. -/
def sameUnderAci (a b : Term) : Bool :=
  ((a.isApp .and || b.isApp .and) && sameMembers (flattenAnd a) (flattenAnd b)) ||
    ((a.isApp .or || b.isApp .or) && sameMembers (flattenOr a) (flattenOr b))

theorem holds_of_sameUnderAci {sig : Signature} {m : Model sig} {env : Env m} {a b : Term}
    (h : sameUnderAci a b = true) : Holds m env a ↔ Holds m env b := by
  unfold sameUnderAci at h
  rw [Bool.or_eq_true, Bool.and_eq_true, Bool.and_eq_true] at h
  rcases h with ⟨_, h⟩ | ⟨_, h⟩
  · obtain ⟨hab, hba⟩ := sameMembers_spec h
    rw [holds_flattenAnd a, holds_flattenAnd b]
    exact ⟨fun h l hl => h l (hba l hl), fun h l hl => h l (hab l hl)⟩
  · obtain ⟨hab, hba⟩ := sameMembers_spec h
    rw [holds_flattenOr a, holds_flattenOr b]
    exact ⟨fun ⟨l, hl, ht⟩ => ⟨l, hab l hl, ht⟩, fun ⟨l, hl, ht⟩ => ⟨l, hba l hl, ht⟩⟩

/-- This is cvc5's `aci_norm` on Booleans. -/
def aciNorm : RuleFn
  | sig, _, [.eq a b] =>
      if sortOf sig a = some .bool ∧ sameUnderAci a b then some (.eq a b) else none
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
    exact value_eq_of_holds_iff m hEnv hsort h2 (holds_of_sameUnderAci hsame)
  · simp at h

/-- This is cvc5's `absorb` on Booleans: `false` under an `and`, or `true` under an `or`, through its own
nesting, is the whole of it. -/
def absorb : RuleFn
  | _, _, [.eq a .false_] =>
      if a.isApp .and && (flattenAnd a).contains .false_ then some (.eq a .false_) else none
  | _, _, [.eq a .true_] =>
      if a.isApp .or && (flattenOr a).contains .true_ then some (.eq a .true_) else none
  | _, _, _ => none

theorem absorb_is_sound : Sound absorb := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold absorb at h
  split at h
  · rename_i a
    split at h
    · simp only [Option.some.injEq] at h; subst h
      rename_i hcond
      simp only [Bool.and_eq_true, List.contains_iff_mem] at hcond
      obtain ⟨_, h1, h2⟩ := sortOf_eq_inv hc
      have hz : sortOf sig (.bool false) = some .bool := by rw [sortOf]
      rw [hz, Option.some.injEq] at h2
      subst h2
      simp only [holds_eq]
      apply value_eq_of_holds_iff m hEnv h1 hz
      constructor
      · intro hold
        exact absurd ((holds_flattenAnd a).1 hold _ hcond.2) (by simp)
      · intro hold
        exact absurd hold (by simp)
    · simp at h
  · rename_i a
    split at h
    · simp only [Option.some.injEq] at h; subst h
      rename_i hcond
      simp only [Bool.and_eq_true, List.contains_iff_mem] at hcond
      obtain ⟨_, h1, h2⟩ := sortOf_eq_inv hc
      have hz : sortOf sig (.bool true) = some .bool := by rw [sortOf]
      rw [hz, Option.some.injEq] at h2
      subst h2
      simp only [holds_eq]
      apply value_eq_of_holds_iff m hEnv h1 hz
      constructor
      · intro _
        simp
      · intro _
        exact (holds_flattenOr a).2 ⟨_, hcond.2, by simp⟩
    · simp at h
  · simp at h

end Checker
