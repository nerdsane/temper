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
  | mul (a b : Term .int) : Term .int
  | bvar (name : String) (k : KeyType) : Term k.toValueType
  | setEmpty (k : KeyType) : Term (.set k)
  | setMem {k : KeyType} (s : Term (.set k)) (x : Term k.toValueType) : Term .bool
  | setAdd {k : KeyType} (s : Term (.set k)) (x : Term k.toValueType) : Term (.set k)
  | setDel {k : KeyType} (s : Term (.set k)) (x : Term k.toValueType) : Term (.set k)
  | setFilt {k : KeyType} (s : Term (.set k)) (name : String) (pred : Term .bool) : Term (.set k)
  | mapEmpty (k v : KeyType) : Term (.map k v)
  | mapSelect {k v : KeyType} (m : Term (.map k v)) (x : Term k.toValueType) : Term v.toValueType
  | mapStore {k v : KeyType} (m : Term (.map k v)) (x : Term k.toValueType)
      (val : Term v.toValueType) : Term (.map k v)
  | forAll {k : KeyType} (s : Term (.set k)) (name : String) (body : Term .bool) : Term .bool
  | exists_ {k : KeyType} (s : Term (.set k)) (name : String) (body : Term .bool) : Term .bool
  | closed {t : ValueType} (term : Term t) : Term t

/-- A value for every variable. -/
abbrev Assignment := LogicSlot → Row

/-- The value of a term under an assignment and bound-variable environment (structurally recursive). -/
def Term.evalBound (values : Assignment) (benv : BoundEnv) : {t : ValueType} → Term t → t.Value
  | _, .var slot field => values slot field
  | _, .const value => value
  | _, .eq a b => ValueType.equiv _ (a.evalBound values benv) (b.evalBound values benv)
  | _, .lt a b => decide ((a.evalBound values benv : Int) < b.evalBound values benv)
  | _, .add a b => (a.evalBound values benv : Int) + b.evalBound values benv
  | _, .sub a b => (a.evalBound values benv : Int) - b.evalBound values benv
  | _, .neg a => !(a.evalBound values benv : Bool)
  | _, .conj a b => (a.evalBound values benv : Bool) && b.evalBound values benv
  | _, .disj a b => (a.evalBound values benv : Bool) || b.evalBound values benv
  | _, .implies a b => !(a.evalBound values benv : Bool) || b.evalBound values benv
  | _, .ite condition a b =>
    if (condition.evalBound values benv : Bool) then a.evalBound values benv else b.evalBound values benv
  | _, .mul a b => (a.evalBound values benv : Int) * b.evalBound values benv
  | _, .bvar name k => KeyType.toValue (benv name k)
  | _, .setEmpty _ => []
  | _, .setMem (k := k) s x =>
    letI := keyHasDecidableEq k
    (s.evalBound values benv).contains (KeyType.ofValue (x.evalBound values benv))
  | _, .setAdd s x => KeyType.ofValue (x.evalBound values benv) :: s.evalBound values benv
  | _, .setDel (k := k) s x =>
    let target : k.Value := KeyType.ofValue (x.evalBound values benv)
    (s.evalBound values benv).filter fun (e : k.Value) => !@decide (e = target) (keyHasDecidableEq k e target)
  | _, .setFilt (k := k) s name pred =>
    (s.evalBound values benv).filter fun x => pred.evalBound values (benv.set name k x)
  | _, .mapEmpty _ _ => []
  | _, .mapSelect (k := k) (v := v) m x =>
    letI := keyHasDecidableEq k
    KeyType.toValue (((m.evalBound values benv).lookup (KeyType.ofValue (x.evalBound values benv))).getD (blankKeyValue v))
  | _, .mapStore m x val =>
    (KeyType.ofValue (x.evalBound values benv), KeyType.ofValue (val.evalBound values benv)) :: m.evalBound values benv
  | _, .forAll (k := k) s name body =>
    (s.evalBound values benv).all fun x => body.evalBound values (benv.set name k x)
  | _, .exists_ (k := k) s name body =>
    (s.evalBound values benv).any fun x => body.evalBound values (benv.set name k x)
  | _, .closed term => term.evalBound values BoundEnv.empty

/-- The value of a term under an assignment. -/
def Term.eval (values : Assignment) : {t : ValueType} → Term t → t.Value
  | _, .var slot field => values slot field
  | _, .const value => value
  | _, .eq a b => ValueType.equiv _ (a.eval values) (b.eval values)
  | _, .lt a b => decide ((a.eval values : Int) < b.eval values)
  | _, .add a b => (a.eval values : Int) + b.eval values
  | _, .sub a b => (a.eval values : Int) - b.eval values
  | _, .neg a => !(a.eval values : Bool)
  | _, .conj a b => (a.eval values : Bool) && b.eval values
  | _, .disj a b => (a.eval values : Bool) || b.eval values
  | _, .implies a b => !(a.eval values : Bool) || b.eval values
  | _, .ite condition a b =>
    if (condition.eval values : Bool) then a.eval values else b.eval values
  | _, .mul a b => (a.eval values : Int) * b.eval values
  | _, .bvar _ k => KeyType.toValue (blankKeyValue k)
  | _, .setEmpty _ => []
  | _, .setMem (k := k) s x =>
    letI := keyHasDecidableEq k
    (s.eval values).contains (KeyType.ofValue (x.eval values))
  | _, .setAdd s x => KeyType.ofValue (x.eval values) :: s.eval values
  | _, .setDel (k := k) s x =>
    let target : k.Value := KeyType.ofValue (x.eval values)
    (s.eval values).filter fun (e : k.Value) => !@decide (e = target) (keyHasDecidableEq k e target)
  | _, .setFilt (k := k) s name pred =>
    (s.eval values).filter fun x => pred.evalBound values (BoundEnv.empty.set name k x)
  | _, .mapEmpty _ _ => []
  | _, .mapSelect (k := k) (v := v) m x =>
    letI := keyHasDecidableEq k
    KeyType.toValue (((m.eval values).lookup (KeyType.ofValue (x.eval values))).getD (blankKeyValue v))
  | _, .mapStore m x val =>
    (KeyType.ofValue (x.eval values), KeyType.ofValue (val.eval values)) :: m.eval values
  | _, .forAll (k := k) s name body =>
    (s.eval values).all fun x => body.evalBound values (BoundEnv.empty.set name k x)
  | _, .exists_ (k := k) s name body =>
    (s.eval values).any fun x => body.evalBound values (BoundEnv.empty.set name k x)
  | _, .closed term => term.eval values

theorem Term.evalBound_empty (values : Assignment) : {t : ValueType} → (term : Term t) →
    term.evalBound values BoundEnv.empty = term.eval values
  | _, .var _ _ => rfl
  | _, .const _ => rfl
  | _, .eq a b => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values a, Term.evalBound_empty values b]
  | _, .lt a b => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values a, Term.evalBound_empty values b]
  | _, .add a b => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values a, Term.evalBound_empty values b]
  | _, .sub a b => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values a, Term.evalBound_empty values b]
  | _, .neg a => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values a]
  | _, .conj a b => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values a, Term.evalBound_empty values b]
  | _, .disj a b => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values a, Term.evalBound_empty values b]
  | _, .implies a b => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values a, Term.evalBound_empty values b]
  | _, .ite c a b => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values c, Term.evalBound_empty values a, Term.evalBound_empty values b]
  | _, .mul a b => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values a, Term.evalBound_empty values b]
  | _, .bvar _ _ => rfl
  | _, .setEmpty _ => rfl
  | _, .setMem s x => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values s, Term.evalBound_empty values x]
  | _, .setAdd s x => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values s, Term.evalBound_empty values x]
  | _, .setDel s x => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values s, Term.evalBound_empty values x]
  | _, .setFilt s _ _ => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values s]
  | _, .mapEmpty _ _ => rfl
  | _, .mapSelect m x => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values m, Term.evalBound_empty values x]
  | _, .mapStore m x v => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values m, Term.evalBound_empty values x, Term.evalBound_empty values v]
  | _, .forAll s _ _ => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values s]
  | _, .exists_ s _ _ => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values s]
  | _, .closed term => by simp [Term.evalBound, Term.eval, Term.evalBound_empty values term]

/-- A question for a solver. -/
abbrev Question := Term .bool

/-- A question is valid when no assignment makes it false. -/
def Question.Valid (question : Question) : Prop :=
  ∀ values : Assignment, question.eval values = true

end Translation
