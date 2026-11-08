import Checker.Rules.Common

/-!
# Equalities: `symm`, `trans`, `cong` and `nary_cong`

Congruence under a quantifier is not here: it needs more than a rule can see, and so it is in
`Proof.lean`.
-/

namespace Checker

/-- `a = b` gives `b = a`, and `a ≠ b` gives `b ≠ a` -/
def symm : RuleFn
  | _, [.eq a b], _ => some (.eq b a)
  | _, [.not (.eq a b)], _ => some (.not (.eq b a))
  | _, _, _ => none

theorem symm_is_sound : Sound symm := by
  open_rule symm
  · simp only [holds_eq] at hp ⊢; exact hp.symm
  · simp only [holds_not, holds_eq] at hp ⊢; exact fun e => hp e.symm

/-- Where a chain of equations starting at `b` ends. -/
def endOfChain : Term → List Term → Option Term
  | b, [] => some b
  | b, e :: rest =>
      match e with
      | .eq l r => if l = b then endOfChain r rest else none
      | _ => none

theorem eval_endOfChain {sig : Signature} {m : Model sig} {env : Env m} :
    ∀ {eqs : List Term} {b c : Term}, endOfChain b eqs = some c →
      (∀ p ∈ eqs, Holds m env p) → eval m b env = eval m c env
  | [], b, c, h, _ => by
      simp only [endOfChain, Option.some.injEq] at h; subst h; rfl
  | e :: rest, b, c, h, hp => by
      simp only [endOfChain] at h
      split at h
      · split at h
        · rename_i l r hl
          subst hl
          simp only [List.mem_cons, forall_eq_or_imp, holds_eq] at hp
          exact hp.1.trans (eval_endOfChain h hp.2)
        · simp at h
      · simp at h

/-- `a₀ = a₁`, `a₁ = a₂`, … give `a₀ = aₙ` -/
def trans : RuleFn
  | _, .eq a b :: rest, _ => (endOfChain b rest).map (.eq a ·)
  | _, _, _ => none

theorem trans_is_sound : Sound trans := by
  intro sig premises args c h _ _ m env _ hp
  unfold trans at h
  split at h
  · simp only [Option.map_eq_some_iff] at h
    obtain ⟨z, hz, rfl⟩ := h
    simp only [List.mem_cons, forall_eq_or_imp, holds_eq] at hp
    simp only [holds_eq]
    exact hp.1.trans (eval_endOfChain hz hp.2)
  · simp at h

/-- The right-hand sides of equations whose left-hand sides are exactly `lefts`. -/
def rightSides : List Term → List Term → Option (List Term)
  | [], [] => some []
  | l :: lefts, e :: eqs =>
      match e with
      | .eq a b => if l = a then (rightSides lefts eqs).map (b :: ·) else none
      | _ => none
  | _, _ => none

theorem evalList_rightSides {sig : Signature} {m : Model sig} {env : Env m}
    (lefts : List Term) : ∀ {eqs rights : List Term}, rightSides lefts eqs = some rights →
      (∀ p ∈ eqs, Holds m env p) → evalList m lefts env = evalList m rights env := by
  induction lefts with
  | nil =>
      intro eqs rights h _
      cases eqs with
      | nil => simp only [rightSides, Option.some.injEq] at h; subst h; rfl
      | cons _ _ => simp [rightSides] at h
  | cons l lefts ih =>
      intro eqs rights h hp
      cases eqs with
      | nil => simp [rightSides] at h
      | cons e eqs =>
          simp only [rightSides] at h
          split at h
          · split at h
            · rename_i hl; subst hl
              simp only [Option.map_eq_some_iff] at h
              obtain ⟨tail, htail, rfl⟩ := h
              simp only [List.mem_cons, forall_eq_or_imp, holds_eq] at hp
              simp only [evalList, hp.1, ih htail hp.2]
            · simp at h
          · simp at h

/-- Whether a head takes a list, which `nary_cong` covers, or has no `cong` at all. -/
def Head.notForCong : Head → Bool
  | .and | .or | .add | .mul | .distinct | .purify | .list => true
  | _ => false

/-- Equal last arguments give equal applications: `aᵢ = bᵢ` for the last arguments of a term, whose
head takes no list, gives `f … aᵢ … = f … bᵢ …`. The argument is the left-hand side. -/
def cong : RuleFn
  | _, eqs, [.app f lefts] =>
      if f.notForCong || lefts.length < eqs.length then none
      else
        let kept := lefts.length - eqs.length
        (rightSides (lefts.drop kept) eqs).map fun rights =>
          .eq (.app f lefts) (.app f (lefts.take kept ++ rights))
  | _, _, _ => none

theorem cong_is_sound : Sound cong := by
  intro sig premises args c h _ _ m env _ hp
  unfold cong at h
  split at h
  · rename_i f lefts
    split at h
    · simp at h
    · simp only [Option.map_eq_some_iff] at h
      obtain ⟨rights, hr, rfl⟩ := h
      have hrights := evalList_rightSides _ hr hp
      simp only [evalList_eq_map] at hrights
      have hlist : (lefts.take (lefts.length - premises.length) ++ rights).map (eval m · env) =
          lefts.map (eval m · env) := by
        rw [List.map_append, ← hrights, ← List.map_append, List.take_append_drop]
      simp only [holds_eq, eval, evalList_eq_map, hlist]
  · simp at h

/-- Equal items give equal lists: `aᵢ = bᵢ` for every item of an `and`, `or`, `+` or `*`. -/
def naryCong : RuleFn
  | _, eqs, [.app f lefts] =>
      match f with
      | .and | .or | .add | .mul =>
          (rightSides lefts eqs).map fun rights => .eq (.app f lefts) (.app f rights)
      | _ => none
  | _, _, _ => none

theorem naryCong_is_sound : Sound naryCong := by
  intro sig premises args c h _ _ m env _ hp
  unfold naryCong at h
  split at h
  · rename_i f lefts
    split at h <;> first | (simp at h; done) | skip
    all_goals
      simp only [Option.map_eq_some_iff] at h
      obtain ⟨rights, hr, rfl⟩ := h
      simp only [holds_eq]
      simp only [eval, evalList_rightSides _ hr hp]
  · simp at h

end Checker
