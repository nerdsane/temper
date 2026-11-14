import Translation.Ir

/-!
# What a logic question means

A question is a quantifier-free formula with free variables, the shape a solver is asked about.
It is valid when it is true under every assignment of its variables. This file knows nothing of
apps, moves or runs, and its operators are not the IR's: an IR `atMost` has no term of its own
here, so the translation has work of its own to do and can get it wrong.
-/

namespace Translation

/-- The groups of free variables a question has: the record a move changes, any other record, the
move's input and its context. -/
inductive LogicSlot where
  | moved
  | other
  | input
  | context

/-- A term of the logic, sorted by the IR's value types (S-IR-05). -/
inductive Term : ValueType → Type where
  | var (slot : LogicSlot) (field : Field) : Term field.type
  | const {t : ValueType} (value : t.Value) : Term t
  | eq {t : ValueType} (a b : Term t) : Term .bool
  | lt (a b : Term .int) : Term .bool
  | add (a b : Term .int) : Term .int
  | sub (a b : Term .int) : Term .int
  | neg (a : Term .bool) : Term .bool
  | conj (a b : Term .bool) : Term .bool
  | disj (a b : Term .bool) : Term .bool
  | implies (a b : Term .bool) : Term .bool
  | ite {t : ValueType} (condition : Term .bool) (a b : Term t) : Term t

/-- A value for every variable. -/
abbrev Assignment := LogicSlot → Row

/-- The value of a term under an assignment. -/
def Term.eval (values : Assignment) : {t : ValueType} → Term t → t.Value
  | _, .var slot field => values slot field
  | _, .const value => value
  | _, .eq a b => decide (a.eval values = b.eval values)
  | _, .lt a b => decide ((a.eval values : Int) < b.eval values)
  | _, .add a b => (a.eval values : Int) + b.eval values
  | _, .sub a b => (a.eval values : Int) - b.eval values
  | _, .neg a => !(a.eval values : Bool)
  | _, .conj a b => (a.eval values : Bool) && b.eval values
  | _, .disj a b => (a.eval values : Bool) || b.eval values
  | _, .implies a b => !(a.eval values : Bool) || b.eval values
  | _, .ite condition a b =>
    if (condition.eval values : Bool) then a.eval values else b.eval values

/-- A question for a solver. -/
abbrev Question := Term .bool

/-- A question is valid when no assignment makes it false. -/
def Question.Valid (question : Question) : Prop :=
  ∀ values : Assignment, question.eval values = true

end Translation
