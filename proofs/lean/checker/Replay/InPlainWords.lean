import Replay.Proofs

/-!
# Two accepted proofs, said in plain Lean

`accepted_proof_refutes_the_facts` speaks of models and formulas. Here it is applied to two real cvc5
proofs, as the gate's translator writes them in the one proof language, to get theorems that mention
neither: one about three integers and one about any number of records. The statements are ordinary Lean,
so a reader needs to trust neither the translator nor the text of the question to see what was proved.
-/

set_option linter.unusedSimpArgs false

namespace Checker.Replay

open Classical

/-- A model of a signature with no datatypes, from each sort's elements and each symbol's meaning. -/
noncomputable abbrev noDataModel (sig : Signature) (hd : sig.datatypes = []) (C : Name → Type)
    (elem : ∀ s, C s) (interp : Name → List (Value C) → Value C)
    (hinterp : ∀ f tys r args, sig.symbolOf f = some (tys, r) →
      AllHaveSorts sig (fun _ _ _ => True) args tys →
      HasSort sig (fun _ _ _ => True) (interp f args) r) : Model sig where
  carrier := C
  arrays := fun _ _ _ => True
  store_is_array := fun _ _ _ _ _ _ _ _ => trivial
  interp := interp
  interp_sorted := hinterp
  someValue := someValueNoData sig elem
  someValue_sorted := someValueNoData_sorted hd elem (fun _ _ => trivial)
  wrongField := fun _ _ _ _ => .ofBool false
  wrongField_sorted := by
    intro d c i v t _ hf _
    simp [Signature.fieldsOf, Signature.ctorsOf, hd] at hf

namespace CounterStaysInBound

/-- The question's model for three given integers. -/
noncomputable def model (n cap next_n : Int) : Model signature :=
  noDataModel signature rfl (fun _ => Unit) (fun _ => ())
    (fun f _ => if f = "n" then .ofInt n else if f = "cap" then .ofInt cap else .ofInt next_n)
    (by
      intro f tys r args h _
      have hmem := mem_of_lookup h
      simp only [signature, List.mem_cons, List.not_mem_nil, or_false, Prod.mk.injEq] at hmem
      rcases hmem with ⟨rfl, _, rfl⟩ | ⟨rfl, _, rfl⟩ | ⟨rfl, _, rfl⟩ <;>
        simp <;> exact .int _)

/-- A counter below its cap, moved up by one, stays in bound. cvc5 proved it, both checkers accepted
the proof, and Lean's kernel checked Lean's checker's run. -/
theorem counter_stays_in_bound (n cap next_n : Int) (hbound : 0 ≤ n ∧ n ≤ cap) (hguard : n < cap)
    (hmove : next_n = n + 1) : 0 ≤ next_n ∧ next_n ≤ cap := by
  apply Classical.byContradiction
  intro hnot
  refine accepted_proof_refutes_the_facts (by simp) accepted (model n cap next_n)
    (model n cap next_n).someEnv (model n cap next_n).someEnv_sorted ?_
  simp only [facts, List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
  simp [t4, t5, t8, t12, t1, t3, t0, t2, t6, t7, t9, t10, t11, model, noDataModel, Head.sumOf, hbound,
    hguard, hmove]
  simp only [hmove] at hnot
  grind

end CounterStaysInBound

namespace UniqueOwnerAnyNumberOfRecords

variable {T : Type} [Inhabited T]

/-- The record a value of sort `Task` stands for. -/
def recordOf : Value (fun _ => T) → T
  | .elem _ x => x
  | _ => default

/-- The question's model for any set of records `T`, however many, with any fields. -/
noncomputable abbrev model (isOpen : T → Bool) (owner : T → Int) (moved : T) (who : Int) :
    Model signature :=
  noDataModel signature rfl (fun _ => T) (fun _ => default)
    (fun f args =>
      match args with
      | [x] => if f = "is_open" then .ofBool (isOpen (recordOf x)) else .ofInt (owner (recordOf x))
      | _ => if f = "moved" then .elem "Task" moved else .ofInt who)
    (by
      intro f tys res args h hargs
      have hmem := mem_of_lookup h
      simp only [signature, List.mem_cons, List.not_mem_nil, or_false, Prod.mk.injEq] at hmem
      rcases hmem with ⟨rfl, rfl, rfl⟩ | ⟨rfl, rfl, rfl⟩ | ⟨rfl, rfl, rfl⟩ | ⟨rfl, rfl, rfl⟩
      · cases hargs with
        | cons _ hrest => cases hrest; exact .bool _
      · cases hargs with
        | cons _ hrest => cases hrest; exact .int _
      · cases hargs; exact .elem _ _ rfl
      · cases hargs; exact .int _)

section

variable {isOpen : T → Bool} {owner : T → Int} {moved : T} {who : Int}

theorem value_of_record {x : Value (fun _ => T)}
    (h : HasSort signature (fun _ _ _ => True) x (.sort "Task")) :
    x = .elem "Task" (recordOf x) := by
  cases h with
  | elem _ _ _ => rfl

local notation "M" => model isOpen owner moved who

theorem eval_is_open {env : Env M} (v : Var) :
    eval M (.app (.symbol "is_open") [.var v]) env = .ofBool (isOpen (recordOf (env v))) := by
  simp

theorem eval_owner {env : Env M} (v : Var) :
    eval M (.app (.symbol "owner") [.var v]) env = .ofInt (owner (recordOf (env v))) := by
  simp

theorem eval_who {env : Env M} : eval M (.app (.symbol "who") []) env = .ofInt who := by
  simp

theorem eval_moved {env : Env M} : eval M (.app (.symbol "moved") []) env = .elem "Task" moved := by
  simp

/-- What the question's two record variables stand for, in the words of the records. -/
theorem holds_two {env : Env M} {body : Term} {P : T → T → Prop}
    (hbody : ∀ a b : T, Holds M
      ((env.set ⟨"b", .sort "Task"⟩ (.elem "Task" b)).set ⟨"a", .sort "Task"⟩ (.elem "Task" a)) body ↔
        P a b) :
    Holds M env (.forall_ [⟨"a", .sort "Task"⟩, ⟨"b", .sort "Task"⟩] body) ↔ ∀ a b, P a b := by
  rw [holds_forall]
  constructor
  · intro hall a b
    apply (hbody a b).1
    exact hall [.elem "Task" a, .elem "Task" b] (.cons (.elem _ _ rfl) (.cons (.elem _ _ rfl) .nil))
  · intro hall as has
    simp only [List.map] at has
    cases has with
    | cons ha hrest =>
        cases hrest with
        | cons hb hnil =>
            cases hnil
            rw [value_of_record ha, value_of_record hb]
            exact (hbody _ _).2 (hall _ _)

end

open Classical in
/-- **No two open tasks share an owner, for any number of tasks.** A move opens task `moved` with owner
`who`, and `who` owns no open task. After it, no two open tasks share an owner. cvc5 proved it, both
checkers accepted the proof, and Lean's kernel checked Lean's checker's run. -/
theorem unique_owner_for_any_number_of_records (isOpen : T → Bool) (owner : T → Int) (moved : T)
    (who : Int)
    (hunique : ∀ a b, a ≠ b → isOpen a = true → isOpen b = true → owner a ≠ owner b)
    (hfree : ∀ o, isOpen o = true → owner o ≠ who) :
    ∀ a b, a ≠ b → (a = moved ∨ isOpen a = true) → (b = moved ∨ isOpen b = true) →
      (if a = moved then who else owner a) ≠ (if b = moved then who else owner b) := by
  apply Classical.byContradiction
  intro hnot
  refine accepted_proof_refutes_the_facts (by simp) accepted (model isOpen owner moved who)
    (model isOpen owner moved who).someEnv (model isOpen owner moved who).someEnv_sorted ?_
  simp only [facts, List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
  refine ⟨?_, ?_, ?_⟩
  · rw [t12, holds_two (P := fun a b => a ≠ b → isOpen a = true → isOpen b = true → owner a ≠ owner b)]
    · exact hunique
    · intro a b
      simp only [t11, t10, t9, t8, t7, t6, t5, t4, t3, t2, t1, t0, holds_implies, holds_and, holds_not,
        holds_eq, List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq, eval_var,
        eval_owner, Holds, eval_is_open, Value.asBool_ofBool]
      simp [Env.set, recordOf]
      grind
  · rw [t20, holds_forall]
    intro as has
    simp only [List.map] at has
    cases has with
    | cons hv hnil =>
        cases hnil
        obtain ⟨o, rfl⟩ : ∃ o, _ = Value.elem "Task" o := ⟨_, value_of_record hv⟩
        simp only [t19, t18, t17, t16, t15, t14, t13, holds_implies, holds_not, holds_eq, eval_owner,
          eval_who, Holds, eval_is_open, Env.setAll, Env.set_same, Value.asBool_ofBool]
        simp [recordOf]
        have := hfree o
        grind
  · rw [t33, holds_not, t32, holds_two (P := fun a b => a ≠ b → (a = moved ∨ isOpen a = true) →
      (b = moved ∨ isOpen b = true) →
        (if a = moved then who else owner a) ≠ (if b = moved then who else owner b))]
    · exact hnot
    · intro a b
      have hite {x y : Value (fun _ => T)} (c : T) (e : T) :
          (if (Value.elem "Task" c : Value (fun _ => T)) = .elem "Task" e then x else y) =
            if c = e then x else y := by
        simp
      simp only [t31, t30, t29, t28, t27, t26, t25, t24, t23, t22, t21, t16, t8, t7, t5, t4, t3, t2, t1,
        t0, holds_implies, holds_and, holds_not, holds_eq, List.mem_cons, List.not_mem_nil, or_false,
        forall_eq_or_imp, forall_eq, eval_var, eval_owner, eval_who, eval_moved, eval_ite, eval_eq,
        Holds, eval_is_open, Value.asBool_ofBool, eval_bool]
      simp [Env.set, recordOf]
      by_cases h1 : a = moved <;> by_cases h2 : b = moved <;> simp [h1, h2] <;> grind

end UniqueOwnerAnyNumberOfRecords

end Checker.Replay
