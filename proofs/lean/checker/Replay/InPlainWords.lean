import Replay.Proofs

/-!
# Two accepted proofs, said in plain Lean

`accepted_refutation_means_the_claim_holds` speaks of models and formulas. Here it is applied to
two real cvc5 proofs, to get theorems that mention neither: one about three integers and one about
any number of records. The statements are ordinary Lean, so a reader needs to trust neither the
translator nor the text of the question to see what was proved.
-/

namespace Checker.Replay

/-- A value for each sort, in a signature with no datatypes. -/
def someValueNoData {C : Name → Type} (elem : ∀ s, C s) : Ty → Value C
  | .bool => .ofBool false
  | .int => .ofInt 0
  | .sort s => .scalar (.elem s (elem s))
  | .data _ => .ofBool false
  | .map _ v => .map fun _ => someValueNoData elem v

theorem someValueNoData_sorted {sig : Signature} (hd : sig.datatypes = []) {C : Name → Type}
    (elem : ∀ s, C s) : ∀ t, sig.declared t = true → HasSort sig (someValueNoData elem t) t
  | .bool, _ => .scalar (.bool _)
  | .int, _ => .scalar (.int _)
  | .sort s, h => .scalar (.elem s _ (by simpa [Signature.declared] using h))
  | .data d, h => by simp [Signature.declared, Signature.ctorsOf, hd] at h
  | .map k v, h => by
      simp only [Signature.declared, Bool.and_eq_true] at h
      exact .map fun _ _ => someValueNoData_sorted hd elem v h.2

theorem mem_of_lookup {α : Type} {f : Name} {v : α} :
    ∀ {l : List (Name × α)}, l.lookup f = some v → (f, v) ∈ l
  | [], h => by simp at h
  | (k, w) :: rest, h => by
      simp only [List.lookup] at h
      split at h
      · rename_i he
        simp only [Option.some.injEq] at h
        simp only [beq_iff_eq] at he
        subst he; subst h
        simp
      · exact List.mem_cons_of_mem _ (mem_of_lookup h)

namespace CounterStaysInBound

/-- The question's model for three given integers. -/
def model (n cap n2 : Int) : Model signature where
  carrier := fun _ => Unit
  interp := fun f _ =>
    if f = "n" then .ofInt n else if f = "cap" then .ofInt cap else .ofInt n2
  someValue := someValueNoData fun _ => ()
  someValue_sorted := someValueNoData_sorted rfl _
  interp_sorted := by
    intro f tys r args h _
    have hmem := mem_of_lookup h
    simp only [signature, List.mem_cons, List.not_mem_nil, or_false, Prod.mk.injEq] at hmem
    rcases hmem with ⟨rfl, _, rfl⟩ | ⟨rfl, _, rfl⟩ | ⟨rfl, _, rfl⟩ <;>
      simp <;> exact .scalar (.int _)

/-- A counter below its cap, moved up by one, stays in bound. cvc5 proved it, the checker accepted
the proof, and Lean's kernel checked the checker's run. -/
theorem counter_stays_in_bound (n cap n2 : Int) (hbound : 0 ≤ n ∧ n ≤ cap) (hguard : n < cap)
    (hmove : n2 = n + 1) : 0 ≤ n2 ∧ n2 ≤ cap := by
  have hclaim := accepted_refutation_means_the_claim_holds (givens := [t4, t5, t8]) (claim := t11)
    (by simp) accepted (model n cap n2) (model n cap n2).someEnv (model n cap n2).someEnv_sorted
    (by
      simp [t4, t5, t8, t1, t3, t0, t2, t6, t7, model, Head.sumOf, hbound, hguard, hmove])
  simpa [t11, t9, t10, t6, t2, model] using hclaim

end CounterStaysInBound

namespace UniqueOwnerForAnyNumberOfRecords

variable {T : Type} [Inhabited T]

/-- The record a value of sort `Task` stands for. -/
def recordOf : Value (fun _ => T) → T
  | .scalar (.elem _ x) => x
  | _ => default

theorem value_of_record {x : Value (fun _ => T)} (h : HasSort signature x (.sort "Task")) :
    x = .scalar (.elem "Task" (recordOf x)) := by
  cases h with
  | scalar hs => cases hs; rfl

/-- The question's model for any set of records `T`, however many, with any fields. -/
def model (isOpen : T → Bool) (owner : T → Int) (r : T) (who : Int) : Model signature where
  carrier := fun _ => T
  interp := fun f args =>
    match args with
    | [x] => if f = "open" then .ofBool (isOpen (recordOf x)) else .ofInt (owner (recordOf x))
    | _ => if f = "r" then .scalar (.elem "Task" r) else .ofInt who
  someValue := someValueNoData fun _ => default
  someValue_sorted := someValueNoData_sorted rfl _
  interp_sorted := by
    intro f tys res args h hargs
    have hmem := mem_of_lookup h
    simp only [signature, List.mem_cons, List.not_mem_nil, or_false, Prod.mk.injEq] at hmem
    rcases hmem with ⟨rfl, rfl, rfl⟩ | ⟨rfl, rfl, rfl⟩ | ⟨rfl, rfl, rfl⟩ | ⟨rfl, rfl, rfl⟩
    · cases hargs with
      | cons _ hrest => cases hrest; exact .scalar (.bool _)
    · cases hargs with
      | cons _ hrest => cases hrest; exact .scalar (.int _)
    · cases hargs; exact .scalar (.elem _ _ rfl)
    · cases hargs; exact .scalar (.int _)

theorem holds_open {isOpen : T → Bool} {owner : T → Int} {r : T} {who : Int}
    {env : Env (model isOpen owner r who)} (v : Var) :
    Holds (model isOpen owner r who) env (.app (.symbol "open") [.var v]) ↔
      isOpen (recordOf (env v)) = true := by
  simp only [Holds, eval_symbol, List.map_cons, List.map_nil, eval_var]
  simp [model]

open Classical in
/-- **No two open tasks share an owner, for any number of tasks.** A move opens task `r` with owner
`who`, and `who` owns no open task. After it, no two open tasks share an owner. cvc5 proved it, the
checker accepted the proof, and Lean's kernel checked the checker's run. -/
theorem unique_owner_for_any_number_of_records (isOpen : T → Bool) (owner : T → Int) (r : T)
    (who : Int)
    (hunique : ∀ a b, a ≠ b → isOpen a = true → isOpen b = true → owner a ≠ owner b)
    (hfree : ∀ o, isOpen o = true → owner o ≠ who) :
    ∀ a b, a ≠ b → (a = r ∨ isOpen a = true) → (b = r ∨ isOpen b = true) →
      (if a = r then who else owner a) ≠ (if b = r then who else owner b) := by
  have hclaim := accepted_refutation_means_the_claim_holds (givens := [t11, t18]) (claim := t31)
    (by simp) accepted (model isOpen owner r who) (model isOpen owner r who).someEnv
    (model isOpen owner r who).someEnv_sorted
    (by
      simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
      constructor
      · rw [t11, holds_forall]
        intro x hx
        rw [t10, holds_forall]
        intro y hy
        rw [value_of_record hx, value_of_record hy]
        simp [t9, t4, t1, t0, t2, t3, t8, t7, t5, t6, Env.set, model, recordOf]
        exact fun hne ha hb => hunique _ _ hne ha hb
      · rw [t18, holds_forall]
        intro x hx
        rw [value_of_record hx]
        simp [t17, t12, t16, t15, t13, t14, Env.set, model, recordOf]
        exact fun ho => hfree _ ho)
  intro a b hne ha hb
  rw [t31, holds_forall] at hclaim
  have := hclaim (.scalar (.elem "Task" a)) (.scalar (.elem _ _ rfl))
  rw [t30, holds_forall] at this
  have := this (.scalar (.elem "Task" b)) (.scalar (.elem _ _ rfl))
  simp [t29, t24, t1, t0, t21, t23, t20, t22, t2, t3, t19, t28, t27, t25, t26, t14, t5, t6, holds_ite,
    holds_open] at this
  simp [Env.set, model, recordOf] at this
  have key := this hne (by grind) (by grind)
  intro heq
  apply key
  by_cases h1 : a = r <;> by_cases h2 : b = r <;> simp_all

end UniqueOwnerForAnyNumberOfRecords

end Checker.Replay
