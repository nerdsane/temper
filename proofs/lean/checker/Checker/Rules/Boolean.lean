import Checker.Rules.Common

/-!
# Propositional rules

Each is named after the cvc5 rule it answers to. A clause is `or` over a list. The `cnf` rules
need no premise: each states a clause that is always true.
-/

namespace Checker

/-- `a` and `a → b` give `b` -/
def modusPonens : RuleFn
  | _, [a, .implies a' b], [] => if a = a' then some b else none
  | _, _, _ => none

theorem modusPonens_is_sound : Sound modusPonens := by
  open_rule modusPonens
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i he; subst he
    simp only [holds_implies] at hp
    exact hp.2 hp.1
  · simp at h

/-- `a` and `¬ a` give `false` -/
def contra : RuleFn
  | _, [a, .not a'], [] => if a = a' then some .false_ else none
  | _, _, _ => none

theorem contra_is_sound : Sound contra := by
  open_rule contra
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i he; subst he
    simp only [holds_not] at hp
    exact (hp.2 hp.1).elim
  · simp at h

/-- All of `f₁ … fₙ` give `f₁ ∧ … ∧ fₙ` -/
def andIntro : RuleFn
  | _, fs, [] => some (.and fs)
  | _, _, _ => none

theorem andIntro_is_sound : Sound andIntro := by
  intro sig premises args c h _ _ m env _ hp
  unfold andIntro at h
  split at h
  · simp only [Option.some.injEq] at h; subst h
    simpa using hp
  · simp at h

/-- `f₁ ∧ … ∧ fₙ` gives `fᵢ` -/
def andElim : RuleFn
  | _, [.and fs], [.int i] => fs[i.toNat]?
  | _, _, _ => none

theorem andElim_is_sound : Sound andElim := by
  intro sig premises args c h _ _ m env _ hp
  unfold andElim at h
  split at h
  · simp only [List.mem_singleton, forall_eq, holds_and] at hp
    exact hp _ (List.mem_of_getElem? h)
  · simp at h

/-- `¬ (f₁ ∧ … ∧ fₙ)` gives `¬ f₁ ∨ … ∨ ¬ fₙ` -/
def notAnd : RuleFn
  | _, [.not (.and fs)], [] => some (.or (fs.map .not))
  | _, _, _ => none

theorem notAnd_is_sound : Sound notAnd := by
  open_rule notAnd
  simp only [holds_not, holds_and, Classical.not_forall] at hp
  simp only [holds_or, List.mem_map]
  obtain ⟨f, hf, hnot⟩ := hp
  exact ⟨.not f, ⟨f, hf, rfl⟩, by simpa using hnot⟩

/-- `a → b` gives `¬ a ∨ b` -/
def impliesElim : RuleFn
  | _, [.implies a b], [] => some (.or [.not a, b])
  | _, _, _ => none

theorem impliesElim_is_sound : Sound impliesElim := by
  open_rule impliesElim
  simp only [holds_implies] at hp
  simp only [holds_or, List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp, exists_eq_left,
    holds_not]
  exact Classical.byCases (fun ha => .inr (hp ha)) .inl

/-- `¬ (a → b)` gives `a` -/
def notImpliesElim1 : RuleFn
  | _, [.not (.implies a _)], [] => some a
  | _, _, _ => none

theorem notImpliesElim1_is_sound : Sound notImpliesElim1 := by
  open_rule notImpliesElim1
  simp only [holds_not, holds_implies, Classical.not_imp] at hp
  exact hp.1

/-- `¬ (a → b)` gives `¬ b` -/
def notImpliesElim2 : RuleFn
  | _, [.not (.implies _ b)], [] => some (.not b)
  | _, _, _ => none

theorem notImpliesElim2_is_sound : Sound notImpliesElim2 := by
  open_rule notImpliesElim2
  simp only [holds_not, holds_implies, Classical.not_imp] at hp ⊢
  exact hp.2

/-- `a = b` gives `¬ a ∨ b` -/
def equivElim1 : RuleFn
  | _, [.eq a b], [] => some (.or [.not a, b])
  | _, _, _ => none

theorem equivElim1_is_sound : Sound equivElim1 := by
  open_rule equivElim1
  simp only [holds_eq] at hp
  simp only [holds_or, List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp, exists_eq_left,
    holds_not]
  exact Classical.byCases (fun ha => .inr (by simpa only [Holds, ← hp] using ha)) .inl

/-- `if c then a else b` gives `¬ c ∨ a` -/
def iteElim1 : RuleFn
  | _, [.ite c a _], [] => some (.or [.not c, a])
  | _, _, _ => none

theorem iteElim1_is_sound : Sound iteElim1 := by
  open_rule iteElim1
  rw [holds_ite] at hp
  simp only [holds_or, List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp, exists_eq_left,
    holds_not]
  rcases hp with ⟨_, ha⟩ | ⟨hc, _⟩
  · exact .inr ha
  · exact .inl hc

/-- `if c then a else b` gives `c ∨ b` -/
def iteElim2 : RuleFn
  | _, [.ite c _ b], [] => some (.or [c, b])
  | _, _, _ => none

theorem iteElim2_is_sound : Sound iteElim2 := by
  open_rule iteElim2
  rw [holds_ite] at hp
  simp only [holds_or, List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp, exists_eq_left]
  rcases hp with ⟨hc, _⟩ | ⟨_, hb⟩
  · exact .inl hc
  · exact .inr hb

/-! ## Clauses that are always true -/

/-- `¬ (f₁ ∧ … ∧ fₙ) ∨ fᵢ` -/
def cnfAndPos : RuleFn
  | _, [], [.and fs, .int i] => fs[i.toNat]?.map fun f => .or [.not (.and fs), f]
  | _, _, _ => none

theorem cnfAndPos_is_sound : Sound cnfAndPos := by
  intro sig premises args c h _ _ m env _ _
  unfold cnfAndPos at h
  split at h
  · simp only [Option.map_eq_some_iff] at h
    obtain ⟨f, hf, rfl⟩ := h
    simp only [holds_or, List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp,
      exists_eq_left, holds_not, holds_and]
    exact Classical.byCases (fun hall => .inr (hall f (List.mem_of_getElem? hf))) .inl
  · simp at h

/-- `(f₁ ∧ … ∧ fₙ) ∨ ¬ f₁ ∨ … ∨ ¬ fₙ` -/
def cnfAndNeg : RuleFn
  | _, [], [.and fs] => some (.or (.and fs :: fs.map .not))
  | _, _, _ => none

theorem cnfAndNeg_is_sound : Sound cnfAndNeg := by
  open_rule cnfAndNeg
  rename_i fs
  simp only [holds_or, List.mem_cons, exists_eq_or_imp, holds_and, List.mem_map]
  by_cases hall : ∀ f ∈ fs, Holds m env f
  · exact .inl hall
  · simp only [Classical.not_forall] at hall
    obtain ⟨f, hf, hnot⟩ := hall
    exact .inr ⟨.not f, ⟨f, hf, rfl⟩, by simpa using hnot⟩

/-- `¬ (f₁ ∨ … ∨ fₙ) ∨ f₁ ∨ … ∨ fₙ` -/
def cnfOrPos : RuleFn
  | _, [], [.or fs] => some (.or (.not (.or fs) :: fs))
  | _, _, _ => none

theorem cnfOrPos_is_sound : Sound cnfOrPos := by
  open_rule cnfOrPos
  simp only [holds_or, List.mem_cons, exists_eq_or_imp, holds_not]
  exact Classical.em _ |>.symm

/-- `(f₁ ∨ … ∨ fₙ) ∨ ¬ fᵢ` -/
def cnfOrNeg : RuleFn
  | _, [], [.or fs, .int i] => fs[i.toNat]?.map fun f => .or [.or fs, .not f]
  | _, _, _ => none

theorem cnfOrNeg_is_sound : Sound cnfOrNeg := by
  intro sig premises args c h _ _ m env _ _
  unfold cnfOrNeg at h
  split at h
  · simp only [Option.map_eq_some_iff] at h
    obtain ⟨f, hf, rfl⟩ := h
    simp only [holds_or, List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp,
      exists_eq_left, holds_not]
    exact Classical.byCases (fun hfh => .inl ⟨f, List.mem_of_getElem? hf, hfh⟩) .inr
  · simp at h

/-- `(a → b) ∨ a` -/
def cnfImpliesNeg1 : RuleFn
  | _, [], [.implies a b] => some (.or [.implies a b, a])
  | _, _, _ => none

theorem cnfImpliesNeg1_is_sound : Sound cnfImpliesNeg1 := by
  open_rule cnfImpliesNeg1
  simp only [holds_or, List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp, exists_eq_left,
    holds_implies]
  exact Classical.byCases .inr (fun ha => .inl fun h => (ha h).elim)

/-- `(a → b) ∨ ¬ b` -/
def cnfImpliesNeg2 : RuleFn
  | _, [], [.implies a b] => some (.or [.implies a b, .not b])
  | _, _, _ => none

theorem cnfImpliesNeg2_is_sound : Sound cnfImpliesNeg2 := by
  open_rule cnfImpliesNeg2
  simp only [holds_or, List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp, exists_eq_left,
    holds_implies, holds_not]
  exact Classical.byCases (fun hb => .inl fun _ => hb) .inr

/-- `¬ (if c then a else b) ∨ ¬ c ∨ a` -/
def cnfItePos1 : RuleFn
  | _, [], [.ite c a b] => some (.or [.not (.ite c a b), .not c, a])
  | _, _, _ => none

theorem cnfItePos1_is_sound : Sound cnfItePos1 := by
  open_rule cnfItePos1
  simp only [holds_or, List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp, exists_eq_left,
    holds_not, holds_ite]
  grind

/-- `¬ (if c then a else b) ∨ c ∨ b` -/
def cnfItePos2 : RuleFn
  | _, [], [.ite c a b] => some (.or [.not (.ite c a b), c, b])
  | _, _, _ => none

theorem cnfItePos2_is_sound : Sound cnfItePos2 := by
  open_rule cnfItePos2
  simp only [holds_or, List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp, exists_eq_left,
    holds_not, holds_ite]
  grind

/-! ## Reading a discharged assumption -/

/-- `g₁ → (g₂ → … → c)` -/
def impliesChain : List Term → Term → Term
  | [], c => c
  | g :: gs, c => .implies g (impliesChain gs c)

theorem holds_impliesChain {sig : Signature} {m : Model sig} {env : Env m} (c : Term) :
    ∀ gs : List Term, Holds m env (impliesChain gs c) →
      (∀ g ∈ gs, Holds m env g) → Holds m env c
  | [], h, _ => h
  | g :: gs, h, hg => by
      simp only [impliesChain, holds_implies] at h
      simp only [List.mem_cons, forall_eq_or_imp] at hg
      exact holds_impliesChain c gs (h hg.1) hg.2

/-- The conjunction of assumptions, a single one staying bare, as cvc5 writes it. -/
def conjunctionOf : List Term → Term
  | [g] => g
  | gs => .and gs

theorem holds_conjunctionOf {sig : Signature} {m : Model sig} {env : Env m} (gs : List Term) :
    Holds m env (conjunctionOf gs) ↔ ∀ g ∈ gs, Holds m env g := by
  unfold conjunctionOf; split <;> simp

/-- `g₁ → (g₂ → … → c)` gives `(g₁ ∧ g₂ ∧ …) → c`, or `¬ (g₁ ∧ g₂ ∧ …)` when `c` is `false`.
The arguments are `c` and then the `g`s. -/
def processScope : RuleFn
  | _, [f], c :: gs =>
    if impliesChain gs c = f then
      some (if c = .false_ then .not (conjunctionOf gs) else .implies (conjunctionOf gs) c)
    else none
  | _, _, _ => none

theorem processScope_is_sound : Sound processScope := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold processScope at h
  split at h
  · rename_i f k gs
    split at h
    · rename_i hchain
      subst hchain
      simp only [Option.some.injEq] at h
      subst h
      simp only [List.mem_singleton, forall_eq] at hp
      have key := holds_impliesChain k gs hp
      split
      · rename_i hk; subst hk
        rw [holds_not, holds_conjunctionOf]
        intro hall; simpa using key hall
      · rw [holds_implies, holds_conjunctionOf]; exact key
    · simp at h
  · simp at h

end Checker
