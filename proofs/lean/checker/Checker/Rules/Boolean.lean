import Checker.Rules.Common

/-!
# Propositional rules that take a list

`and_elim`, `and_intro`, `not_or_elim`, `not_and`, the `cnf` rows over `and` and `or`, and
`process_scope`. The rows with a fixed shape are data, in `Rows.lean`.
-/

namespace Checker

/-- `f₁ ∧ … ∧ fₙ` gives `fᵢ` -/
def andElim : RuleFn
  | _, [.and fs], [.int i] => itemAt fs i
  | _, _, _ => none

theorem andElim_is_sound : Sound andElim := by
  intro sig premises args c h _ _ m env _ hp
  unfold andElim at h
  split at h
  · simp only [List.mem_singleton, forall_eq, holds_and] at hp
    exact hp _ (mem_of_itemAt h)
  · simp at h

/-- All of `f₁ … fₙ` give `f₁ ∧ … ∧ fₙ` -/
def andIntro : RuleFn
  | _, fs, _ => some (.and fs)

theorem andIntro_is_sound : Sound andIntro := by
  intro sig premises args c h _ _ m env _ hp
  simp only [andIntro, Option.some.injEq] at h; subst h
  simpa using hp

/-- `¬ (f₁ ∨ … ∨ fₙ)` gives `¬ fᵢ` -/
def notOrElim : RuleFn
  | _, [.not (.or fs)], [.int i] => (itemAt fs i).map .not
  | _, _, _ => none

theorem notOrElim_is_sound : Sound notOrElim := by
  intro sig premises args c h _ _ m env _ hp
  unfold notOrElim at h
  split at h
  · simp only [Option.map_eq_some_iff] at h
    obtain ⟨f, hf, rfl⟩ := h
    simp only [List.mem_singleton, forall_eq, holds_not, holds_or] at hp
    simp only [holds_not]
    exact fun hft => hp ⟨f, mem_of_itemAt hf, hft⟩
  · simp at h

/-- `¬ (f₁ ∧ … ∧ fₙ)` gives `¬ f₁ ∨ … ∨ ¬ fₙ` -/
def notAnd : RuleFn
  | _, [.not (.and fs)], _ => some (.or (fs.map .not))
  | _, _, _ => none

theorem notAnd_is_sound : Sound notAnd := by
  open_rule notAnd
  simp only [holds_not, holds_and, Classical.not_forall] at hp
  simp only [holds_or, List.mem_map]
  obtain ⟨f, hf, hnot⟩ := hp
  exact ⟨.not f, ⟨f, hf, rfl⟩, by simpa using hnot⟩

/-- `¬ (f₁ ∧ … ∧ fₙ) ∨ fᵢ` -/
def cnfAndPos : RuleFn
  | _, _, [.and fs, .int i] => (itemAt fs i).map fun f => .or [.not (.and fs), f]
  | _, _, _ => none

theorem cnfAndPos_is_sound : Sound cnfAndPos := by
  intro sig premises args c h _ _ m env _ _
  unfold cnfAndPos at h
  split at h
  · simp only [Option.map_eq_some_iff] at h
    obtain ⟨f, hf, rfl⟩ := h
    simp only [holds_or, List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp,
      exists_eq_left, holds_not, holds_and]
    exact Classical.byCases (fun hall => .inr (hall f (mem_of_itemAt hf))) .inl
  · simp at h

/-- `(f₁ ∧ … ∧ fₙ) ∨ ¬ f₁ ∨ … ∨ ¬ fₙ` -/
def cnfAndNeg : RuleFn
  | _, _, [.and fs] => some (.or (.and fs :: fs.map .not))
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
  | _, _, [.or fs] => some (.or (.not (.or fs) :: fs))
  | _, _, _ => none

theorem cnfOrPos_is_sound : Sound cnfOrPos := by
  open_rule cnfOrPos
  simp only [holds_or, List.mem_cons, exists_eq_or_imp, holds_not]
  exact Classical.em _ |>.symm

/-- `(f₁ ∨ … ∨ fₙ) ∨ ¬ fᵢ` -/
def cnfOrNeg : RuleFn
  | _, _, [.or fs, .int i] => (itemAt fs i).map fun f => .or [.or fs, .not f]
  | _, _, _ => none

theorem cnfOrNeg_is_sound : Sound cnfOrNeg := by
  intro sig premises args c h _ _ m env _ _
  unfold cnfOrNeg at h
  split at h
  · simp only [Option.map_eq_some_iff] at h
    obtain ⟨f, hf, rfl⟩ := h
    simp only [holds_or, List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp,
      exists_eq_left, holds_not]
    exact Classical.byCases (fun hfh => .inl ⟨f, mem_of_itemAt hf, hfh⟩) .inr
  · simp at h

/-! ## Reading a discharged assumption -/

mutual
  /-- Reads `g₁ → (g₂ → … → c)` as `[g₁, g₂, …]`. -/
  def antecedents (c : Term) : Term → Option (List Term)
    | .app .implies args =>
        if .app .implies args = c then some [] else antecedentsOfArgs c args
    | .var v => if .var v = c then some [] else none
    | .bool b => if .bool b = c then some [] else none
    | .int n => if .int n = c then some [] else none
    | .app h args => if .app h args = c then some [] else none
    | .quant q v b => if .quant q v b = c then some [] else none
    | .witness f i => if .witness f i = c then some [] else none

  def antecedentsOfArgs (c : Term) : List Term → Option (List Term)
    | [] => none
    | g :: rest => (antecedentsOfRest c rest).map (g :: ·)

  def antecedentsOfRest (c : Term) : List Term → Option (List Term)
    | [] => none
    | t :: more =>
        match more with
        | [] => antecedents c t
        | _ :: _ => none
end

mutual
  theorem holds_of_antecedents {sig : Signature} {m : Model sig} {env : Env m} (c : Term) :
      ∀ (t : Term) {gs : List Term}, antecedents c t = some gs →
        Holds m env t → (∀ g ∈ gs, Holds m env g) → Holds m env c
    | .var _, gs, h, ht, _ | .bool _, gs, h, ht, _ | .int _, gs, h, ht, _
    | .quant _ _ _, gs, h, ht, _ | .witness _ _, gs, h, ht, _ => by
        simp only [antecedents] at h
        split at h
        · rename_i he; subst he; exact ht
        · simp at h
    | .app f args, gs, h, ht, hg => by
        cases f
        case implies =>
          simp only [antecedents] at h
          split at h
          · rename_i he; subst he; exact ht
          · exact holds_of_antecedentsOfArgs c args h ht hg
        all_goals
          simp only [antecedents] at h
          split at h
          · rename_i he; subst he; exact ht
          · simp at h

  theorem holds_of_antecedentsOfArgs {sig : Signature} {m : Model sig} {env : Env m} (c : Term) :
      ∀ (args : List Term) {gs : List Term}, antecedentsOfArgs c args = some gs →
        Holds m env (.app .implies args) → (∀ g ∈ gs, Holds m env g) → Holds m env c
    | [], gs, h, _, _ => by simp [antecedentsOfArgs] at h
    | g :: rest, gs, h, ht, hg => by
        simp only [antecedentsOfArgs, Option.map_eq_some_iff] at h
        obtain ⟨tail, htail, rfl⟩ := h
        simp only [List.mem_cons, forall_eq_or_imp] at hg
        exact holds_of_antecedentsOfRest c g rest htail ht hg.1 hg.2

  theorem holds_of_antecedentsOfRest {sig : Signature} {m : Model sig} {env : Env m} (c g : Term) :
      ∀ (rest : List Term) {gs : List Term}, antecedentsOfRest c rest = some gs →
        Holds m env (.app .implies (g :: rest)) → Holds m env g → (∀ g ∈ gs, Holds m env g) →
        Holds m env c
    | [], gs, h, _, _, _ => by simp [antecedentsOfRest] at h
    | t :: more, gs, h, ht, hgt, hg => by
        cases more with
        | nil =>
            simp only [antecedentsOfRest] at h
            simp only [holds_implies] at ht
            exact holds_of_antecedents c t h (ht hgt) hg
        | cons _ _ => simp [antecedentsOfRest] at h
end

/-- The conjunction of assumptions, one standing alone, as cvc5 writes it. -/
def conjunctionOf : List Term → Term
  | [g] => g
  | gs => .and gs

theorem holds_conjunctionOf {sig : Signature} {m : Model sig} {env : Env m} (gs : List Term) :
    Holds m env (conjunctionOf gs) ↔ ∀ g ∈ gs, Holds m env g := by
  unfold conjunctionOf; split <;> simp

/-- `g₁ → (g₂ → … → c)` gives `(g₁ ∧ g₂ ∧ …) → c`, or `¬ (g₁ ∧ g₂ ∧ …)` when `c` is `false`. The
argument is `c`. -/
def processScope : RuleFn
  | _, [f], [c] =>
      match antecedents c f with
      | some [] | none => none
      | some gs =>
          some (if c = .false_ then .not (conjunctionOf gs) else .implies (conjunctionOf gs) c)
  | _, _, _ => none

theorem processScope_is_sound : Sound processScope := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold processScope at h
  split at h
  · rename_i f k
    split at h
    · simp at h
    · simp at h
    · rename_i gs _ _ hgs
      simp only [Option.some.injEq] at h
      subst h
      simp only [List.mem_singleton, forall_eq] at hp
      have key := holds_of_antecedents k f hgs hp
      split
      · rename_i hk; subst hk
        rw [holds_not, holds_conjunctionOf]
        intro hall; simpa using key hall
      · rw [holds_implies, holds_conjunctionOf]; exact key
  · simp at h

end Checker
