import Checker.Rules.Common

/-!
# Rules about equality and truth

Named after cvc5's: `refl`, `symm`, `trans`, `cong`, `nary_cong`, `eq_resolve`, `true_intro`,
`true_elim`, `false_intro` and `false_elim`. `cong` here covers `nary_cong` too, since an
application holds a list of arguments. Congruence under a binder is not here: it needs more
than a rule can see (`Proof.lean`).
-/

namespace Checker

/-- `t = t` -/
def refl : RuleFn
  | _, [], [t] => some (.eq t t)
  | _, _, _ => none

theorem refl_is_sound : Sound refl := by
  open_rule refl
  simp

/-- `a = b` gives `b = a`, and `a ≠ b` gives `b ≠ a` -/
def symm : RuleFn
  | _, [.eq a b], [] => some (.eq b a)
  | _, [.not (.eq a b)], [] => some (.not (.eq b a))
  | _, _, _ => none

theorem symm_is_sound : Sound symm := by
  open_rule symm
  · simp only [holds_eq] at hp ⊢; exact hp.symm
  · simp only [holds_not, holds_eq] at hp ⊢; exact fun e => hp e.symm

/-- `a = b` and `b = c` give `a = c` -/
def trans : RuleFn
  | _, [.eq a b, .eq b' c], [] => if b = b' then some (.eq a c) else none
  | _, _, _ => none

theorem trans_is_sound : Sound trans := by
  open_rule trans
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i he; subst he
    simp only [holds_eq] at hp ⊢
    exact hp.1.trans hp.2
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

/-- Equal arguments give equal applications: `a₁ = b₁ … aₙ = bₙ` gives
`f a₁ … aₙ = f b₁ … bₙ`, for any head `f`. The argument is the left-hand side. -/
def cong : RuleFn
  | _, eqs, [.app f lefts] => (rightSides lefts eqs).map fun rights => .eq (.app f lefts) (.app f rights)
  | _, _, _ => none

theorem cong_is_sound : Sound cong := by
  intro sig premises args c h _ _ m env _ hp
  unfold cong at h
  split at h
  · simp only [Option.map_eq_some_iff] at h
    obtain ⟨rights, hr, rfl⟩ := h
    simp [eval, evalList_rightSides _ hr hp]
  · simp at h

/-- `a` and `a = b` give `b` -/
def eqResolve : RuleFn
  | _, [a, .eq a' b], [] => if a = a' then some b else none
  | _, _, _ => none

theorem eqResolve_is_sound : Sound eqResolve := by
  open_rule eqResolve
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i he; subst he
    simp only [holds_eq] at hp
    obtain ⟨h1, h2⟩ := hp
    simpa only [Holds, ← h2] using h1
  · simp at h

/-- `a` gives `a = true` -/
def trueIntro : RuleFn
  | _, [a], [] => some (.eq a .true_)
  | _, _, _ => none

theorem trueIntro_is_sound : Sound trueIntro := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold trueIntro at h
  split at h
  · simp only [Option.some.injEq] at h; subst h
    simp only [List.mem_singleton, forall_eq] at hp hs
    simp [eval_true_of_holds m hEnv hs hp]
  · simp at h

/-- `a = true` gives `a` -/
def trueElim : RuleFn
  | _, [.eq a .true_], [] => some a
  | _, _, _ => none

theorem trueElim_is_sound : Sound trueElim := by
  open_rule trueElim
  simp only [holds_eq, eval_bool] at hp
  simp [Holds, hp]

/-- `¬ a` gives `a = false` -/
def falseIntro : RuleFn
  | _, [.not a], [] => some (.eq a .false_)
  | _, _, _ => none

theorem falseIntro_is_sound : Sound falseIntro := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold falseIntro at h
  split at h
  · simp only [Option.some.injEq] at h; subst h
    simp only [List.mem_singleton, forall_eq, holds_not] at hp hs
    obtain ⟨t, h1, h2⟩ := sortOf_eq_inv hc
    simp only [sortOf] at h2
    simp only [Option.some.injEq] at h2; subst h2
    simp [eval_false_of_not_holds m hEnv h1 hp]
  · simp at h

/-- `a = false` gives `¬ a` -/
def falseElim : RuleFn
  | _, [.eq a .false_], [] => some (.not a)
  | _, _, _ => none

theorem falseElim_is_sound : Sound falseElim := by
  open_rule falseElim
  simp only [holds_eq, eval_bool] at hp
  simp [Holds, hp]

end Checker
