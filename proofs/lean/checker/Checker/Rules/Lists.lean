import Checker.Rules.Common

/-!
# Rows whose variable is a list

These eight are data in the Rust table, but their `List` variable spreads into the list it is written
in, which a shape can't say, so they are written out. A list argument is the operator's own list, or
its identity for none. `cnf_and_pos` and `cnf_or_neg` name an item by the items before it and those
after, so they are rows too, with no index to read.
-/

namespace Checker

/-- The list an argument stands for under `or`. -/
def listUnderOr : Term → Option (List Term)
  | .or zs => some zs
  | .bool false => some []
  | _ => none

/-- The list an argument stands for under `and`. -/
def listUnderAnd : Term → Option (List Term)
  | .and zs => some zs
  | .bool true => some []
  | _ => none

/-- The term a list stands for under `or`: one member stands alone. -/
def orOfList : List Term → Term
  | [t] => t
  | ts => .or ts

/-- The term a list stands for under `and`: one member stands alone. -/
def andOfList : List Term → Term
  | [t] => t
  | ts => .and ts

theorem holds_orOfList {sig : Signature} {m : Model sig} {env : Env m} (ts : List Term) :
    Holds m env (orOfList ts) ↔ ∃ t ∈ ts, Holds m env t := by
  unfold orOfList; split <;> simp

theorem holds_andOfList {sig : Signature} {m : Model sig} {env : Env m} (ts : List Term) :
    Holds m env (andOfList ts) ↔ ∀ t ∈ ts, Holds m env t := by
  unfold andOfList; split <;> simp

/-- Closes an equation between propositional formulas over lists. -/
macro "list_rewrite" : tactic => `(tactic| (
  apply holds_eq_of_iff rfl rfl
  simp only [holds_not, holds_and, holds_or, holds_implies, holds_orOfList, holds_andOfList,
    List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq, exists_eq_or_imp,
    exists_eq_left]
  grind))

/-- `¬ (x ∨ y ∨ zs) = (¬ x ∧ ¬ (y ∨ zs))` -/
def boolOrDeMorgan : RuleFn
  | _, [], [x, y, l] =>
      (listUnderOr l).map fun zs =>
        .eq (.not (.or (x :: y :: zs))) (.and [.not x, .not (orOfList (y :: zs))])
  | _, _, _ => none

theorem boolOrDeMorgan_is_sound : Sound boolOrDeMorgan := by
  intro sig premises args c h _ _ m env _ _
  unfold boolOrDeMorgan at h
  split at h
  · simp only [Option.map_eq_some_iff] at h
    obtain ⟨zs, _, rfl⟩ := h
    list_rewrite
  · simp at h

/-- `¬ (x ∧ y ∧ zs) = (¬ x ∨ ¬ (y ∧ zs))` -/
def boolAndDeMorgan : RuleFn
  | _, [], [x, y, l] =>
      (listUnderAnd l).map fun zs =>
        .eq (.not (.and (x :: y :: zs))) (.or [.not x, .not (andOfList (y :: zs))])
  | _, _, _ => none

theorem boolAndDeMorgan_is_sound : Sound boolAndDeMorgan := by
  intro sig premises args c h _ _ m env _ _
  unfold boolAndDeMorgan at h
  split at h
  · simp only [Option.map_eq_some_iff] at h
    obtain ⟨zs, _, rfl⟩ := h
    list_rewrite
  · simp at h

/-- `((y ∧ w ∧ ys) ∨ z ∨ zs) = ((y ∨ z ∨ zs) ∧ ((w ∧ ys) ∨ z ∨ zs))` -/
def boolOrAndDistrib : RuleFn
  | _, [], [y, w, ys', z, zs'] =>
      match listUnderAnd ys', listUnderOr zs' with
      | some ys, some zs =>
          some (.eq (.or (.and (y :: w :: ys) :: z :: zs))
            (.and [.or (y :: z :: zs), .or (andOfList (w :: ys) :: z :: zs)]))
      | _, _ => none
  | _, _, _ => none

theorem boolOrAndDistrib_is_sound : Sound boolOrAndDistrib := by
  intro sig premises args c h _ _ m env _ _
  unfold boolOrAndDistrib at h
  split at h
  · split at h
    · simp only [Option.some.injEq] at h; subst h
      list_rewrite
    · simp at h
  · simp at h

/-- `((y ∨ w ∨ ys) → z) = ((y → z) ∧ ((w ∨ ys) → z))` -/
def boolImpliesOrDistrib : RuleFn
  | _, [], [y, w, ys', z] =>
      (listUnderOr ys').map fun ys =>
        .eq (.implies (.or (y :: w :: ys)) z)
          (.and [.implies y z, .implies (orOfList (w :: ys)) z])
  | _, _, _ => none

theorem boolImpliesOrDistrib_is_sound : Sound boolImpliesOrDistrib := by
  intro sig premises args c h _ _ m env _ _
  unfold boolImpliesOrDistrib at h
  split at h
  · simp only [Option.map_eq_some_iff] at h
    obtain ⟨ys, _, rfl⟩ := h
    list_rewrite
  · simp at h

/-- `(xs ∨ w ∨ ys ∨ ¬ w ∨ zs) = true` -/
def boolOrTaut : RuleFn
  | _, [], [xs', w, ys', zs'] =>
      match listUnderOr xs', listUnderOr ys', listUnderOr zs' with
      | some xs, some ys, some zs => some (.eq (.or (xs ++ w :: ys ++ .not w :: zs)) .true_)
      | _, _, _ => none
  | _, _, _ => none

theorem boolOrTaut_is_sound : Sound boolOrTaut := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold boolOrTaut at h
  split at h
  · rename_i _ w _ _
    split at h
    · simp only [Option.some.injEq] at h; subst h
      apply holds_eq_of_iff rfl rfl
      refine ⟨fun _ => by simp, fun _ => (holds_or _).2 ?_⟩
      by_cases hw : Holds m env w
      · exact ⟨w, by simp, hw⟩
      · exact ⟨.not w, by simp, by simpa using hw⟩
    · simp at h
  · simp at h

/-- `(xs ∨ ¬ w ∨ ys ∨ w ∨ zs) = true` -/
def boolOrTaut2 : RuleFn
  | _, [], [xs', w, ys', zs'] =>
      match listUnderOr xs', listUnderOr ys', listUnderOr zs' with
      | some xs, some ys, some zs => some (.eq (.or (xs ++ .not w :: ys ++ w :: zs)) .true_)
      | _, _, _ => none
  | _, _, _ => none

theorem boolOrTaut2_is_sound : Sound boolOrTaut2 := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold boolOrTaut2 at h
  split at h
  · rename_i _ w _ _
    split at h
    · simp only [Option.some.injEq] at h; subst h
      apply holds_eq_of_iff rfl rfl
      refine ⟨fun _ => by simp, fun _ => (holds_or _).2 ?_⟩
      by_cases hw : Holds m env w
      · exact ⟨w, by simp, hw⟩
      · exact ⟨.not w, by simp, by simpa using hw⟩
    · simp at h
  · simp at h

/-- `¬ (xs ∧ f ∧ ys) ∨ f` -/
def cnfAndPos : RuleFn
  | _, [], [xs', f, ys'] =>
      match listUnderAnd xs', listUnderAnd ys' with
      | some xs, some ys => some (.or [.not (.and (xs ++ f :: ys)), f])
      | _, _ => none
  | _, _, _ => none

theorem cnfAndPos_is_sound : Sound cnfAndPos := by
  intro sig premises args c h _ _ m env _ _
  unfold cnfAndPos at h
  split at h
  · split at h
    · simp only [Option.some.injEq] at h; subst h
      simp only [holds_or, holds_not, holds_and, List.mem_cons, List.not_mem_nil, or_false,
        exists_eq_or_imp, exists_eq_left, List.mem_append]
      grind
    · simp at h
  · simp at h

/-- `(xs ∨ f ∨ ys) ∨ ¬ f` -/
def cnfOrNeg : RuleFn
  | _, [], [xs', f, ys'] =>
      match listUnderOr xs', listUnderOr ys' with
      | some xs, some ys => some (.or [.or (xs ++ f :: ys), .not f])
      | _, _ => none
  | _, _, _ => none

theorem cnfOrNeg_is_sound : Sound cnfOrNeg := by
  intro sig premises args c h _ _ m env _ _
  unfold cnfOrNeg at h
  split at h
  · split at h
    · simp only [Option.some.injEq] at h; subst h
      simp only [holds_or, holds_not, List.mem_cons, List.not_mem_nil, or_false,
        exists_eq_or_imp, exists_eq_left, List.mem_append]
      grind
    · simp at h
  · simp at h

end Checker
