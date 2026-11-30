import Checker.Substitution

/-!
# What it means for a rule to be sound

A rule is a function from a step's premises and arguments to its conclusion, or `none` if it
does not apply. It is sound when its conclusion is true wherever its premises are, in every
model and for any values of the free variables. The checker only ever gives a rule Bool-sorted
premises and only keeps a Bool-sorted conclusion, so a rule may rely on both.

Each rule here says what the Rust row says, shape for shape: what it reads, and what it ignores, a rule
of no arguments ignoring whatever arguments it is given, as `apply.rs` does.
-/

namespace Checker

abbrev RuleFn := Signature → List Term → List Term → Option Term

def Sound (rule : RuleFn) : Prop :=
  ∀ (sig : Signature) (premises args : List Term) (c : Term),
    rule sig premises args = some c →
    (∀ p ∈ premises, sortOf sig p = some .bool) →
    sortOf sig c = some .bool →
    ∀ (m : Model sig) (env : Env m), env.Sorted →
      (∀ p ∈ premises, Holds m env p) → Holds m env c

/-- A list as one conjunction: none is `true`, and one stands alone. -/
def andOf : List Term → Term
  | [] => .true_
  | [e] => e
  | es => .and es

theorem holds_andOf {sig : Signature} {m : Model sig} {env : Env m} (es : List Term) :
    Holds m env (andOf es) ↔ ∀ e ∈ es, Holds m env e := by
  unfold andOf; split <;> simp

theorem alwaysBool_andOf_of {es : List Term} (h : ∀ e ∈ es, alwaysBool e = true) :
    alwaysBool (andOf es) = true := by
  unfold andOf
  split
  · rfl
  · exact h _ (by simp)
  · rfl

/-- The item at an index a step gives, which is no index if it is negative. -/
def itemAt (fs : List Term) (i : Int) : Option Term :=
  if i < 0 then none else fs[i.toNat]?

theorem mem_of_itemAt {fs : List Term} {i : Int} {f : Term} (h : itemAt fs i = some f) : f ∈ fs := by
  unfold itemAt at h
  split at h
  · simp at h
  · exact List.mem_of_getElem? h

set_option hygiene false in
/-- Opens a soundness proof: names everything, splits on the rule's cases and drops the ones
where the rule gives `none`. In each case left the conclusion is in the goal if the rule gave
it outright, and `h` still says what it gave if the rule has more conditions to check. -/
macro "open_rule" r:ident : tactic => `(tactic| (
  intro sig premises args c h hsorted hc m env hEnv hp
  unfold $r:ident at h
  split at h <;>
    (try simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq,
      List.mem_singleton] at hp hsorted) <;>
    first
    | (exfalso; simp at h; done)
    | (simp only [Option.some.injEq] at h; subst h)
    | skip))

end Checker
