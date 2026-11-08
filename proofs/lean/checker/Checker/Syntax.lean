/-!
# What a proof talks about: sorts, terms and the declarations of a question

This is the term language of the checker's one proof language. A term is plain data, so a
checker can compare terms and build new ones. What a term means is in `Meaning.lean`.
-/

namespace Checker

abbrev Name := String

/-- The sorts a term can have. `sort` is a declared sort such as `Task`, `data` a declared
datatype such as `Status`, and `map` an SMT array. -/
inductive Ty where
  | bool
  | int
  | sort (name : Name)
  | data (name : Name)
  | map (key value : Ty)
  deriving DecidableEq, Repr

/-- A value of a scalar sort holds no map, so it can be the key of a map or a field of a
datatype. -/
def Ty.isScalar : Ty → Bool
  | .map _ _ => false
  | _ => true

/-- A variable is its name and its sort, as in cvc5's `(@var "x" Int)`. -/
structure Var where
  name : Name
  ty : Ty
  deriving DecidableEq, Repr

/-- What a term can apply. A declared constant is a `symbol` with no arguments. `purify t` is a
solver's name for `t`, standing for its value. `list` holds a list argument of a step, and no formula
may hold one: it has no sort. -/
inductive Head where
  | not | and | or | implies | xor | eq | distinct | ite
  | purify | list
  | add | sub | neg | mul | lt | le | gt | ge
  | select | store
  | symbol (name : Name)
  | ctor (datatype ctor : Name)
  | isCtor (datatype ctor : Name)
  | field (datatype ctor : Name) (index : Nat)
  deriving DecidableEq, Repr

/-- `choose x. P` means some `x` with `P` if there is one, which is how a skolem constant is
written here: as a term that says what it stands for. -/
inductive Binder where
  | forall_ | exists_ | choose
  deriving DecidableEq, Repr

inductive Term where
  | var (v : Var)
  | bool (b : Bool)
  | int (n : Int)
  | app (head : Head) (args : List Term)
  | bind (binder : Binder) (v : Var) (body : Term)
  deriving Repr

namespace Term

/-! ## Comparing terms -/

mutual
  def beq : Term → Term → Bool
    | .var a, .var b => a == b
    | .bool a, .bool b => a == b
    | .int a, .int b => a == b
    | .app h a, .app g b => h == g && beqList a b
    | .bind p v a, .bind q w b => p == q && v == w && beq a b
    | _, _ => false
  def beqList : List Term → List Term → Bool
    | [], [] => true
    | a :: as, b :: bs => beq a b && beqList as bs
    | _, _ => false
end

mutual
  theorem beq_iff : ∀ a b : Term, beq a b = true ↔ a = b
    | .var a, .var b | .bool a, .bool b | .int a, .int b => by simp [beq]
    | .app h a, .app g b => by simp [beq, beqList_iff a b]
    | .bind p v a, .bind q w b => by simp [beq, beq_iff a b, and_assoc]
    | .var _, .bool _ | .var _, .int _ | .var _, .app _ _ | .var _, .bind _ _ _
    | .bool _, .var _ | .bool _, .int _ | .bool _, .app _ _ | .bool _, .bind _ _ _
    | .int _, .var _ | .int _, .bool _ | .int _, .app _ _ | .int _, .bind _ _ _
    | .app _ _, .var _ | .app _ _, .bool _ | .app _ _, .int _ | .app _ _, .bind _ _ _
    | .bind _ _ _, .var _ | .bind _ _ _, .bool _ | .bind _ _ _, .int _
    | .bind _ _ _, .app _ _ => by simp [beq]
  theorem beqList_iff : ∀ a b : List Term, beqList a b = true ↔ a = b
    | [], [] => by simp [beqList]
    | a :: as, b :: bs => by simp [beqList, beq_iff a b, beqList_iff as bs]
    | [], _ :: _ | _ :: _, [] => by simp [beqList]
end

instance : DecidableEq Term := fun a b =>
  if h : beq a b = true then isTrue ((beq_iff a b).1 h)
  else isFalse (fun e => h ((beq_iff a b).2 e))

/-! ## Names for the common shapes, usable in patterns too -/

@[match_pattern] abbrev not (a : Term) : Term := .app .not [a]
@[match_pattern] abbrev and (fs : List Term) : Term := .app .and fs
@[match_pattern] abbrev or (fs : List Term) : Term := .app .or fs
@[match_pattern] abbrev implies (a b : Term) : Term := .app .implies [a, b]
@[match_pattern] abbrev xor (a b : Term) : Term := .app .xor [a, b]
@[match_pattern] abbrev eq (a b : Term) : Term := .app .eq [a, b]
@[match_pattern] abbrev purify (t : Term) : Term := .app .purify [t]
@[match_pattern] abbrev list (ts : List Term) : Term := .app .list ts
@[match_pattern] abbrev ite (c a b : Term) : Term := .app .ite [c, a, b]
@[match_pattern] abbrev add (ts : List Term) : Term := .app .add ts
@[match_pattern] abbrev sub (a b : Term) : Term := .app .sub [a, b]
@[match_pattern] abbrev mul (ts : List Term) : Term := .app .mul ts
@[match_pattern] abbrev lt (a b : Term) : Term := .app .lt [a, b]
@[match_pattern] abbrev le (a b : Term) : Term := .app .le [a, b]
@[match_pattern] abbrev gt (a b : Term) : Term := .app .gt [a, b]
@[match_pattern] abbrev ge (a b : Term) : Term := .app .ge [a, b]
@[match_pattern] abbrev forall_ (v : Var) (body : Term) : Term := .bind .forall_ v body
@[match_pattern] abbrev exists_ (v : Var) (body : Term) : Term := .bind .exists_ v body
@[match_pattern] abbrev true_ : Term := .bool true
@[match_pattern] abbrev false_ : Term := .bool false

end Term

/-! ## What a question declares -/

/-- The sorts, symbols and datatypes a question declares. -/
structure Signature where
  sorts : List Name := []
  /-- Each declared function or constant: its name, argument sorts and result sort. -/
  symbols : List (Name × List Ty × Ty) := []
  /-- Each datatype and its constructors, each with its field sorts. -/
  datatypes : List (Name × List (Name × List Ty)) := []
  deriving Repr

namespace Signature

def symbolOf (sig : Signature) (f : Name) : Option (List Ty × Ty) :=
  sig.symbols.lookup f

def ctorsOf (sig : Signature) (d : Name) : List (Name × List Ty) :=
  (sig.datatypes.lookup d).getD []

def fieldsOf (sig : Signature) (d c : Name) : Option (List Ty) :=
  (sig.ctorsOf d).lookup c

/-- A sort a question may use: every one of them has at least one value in a model. -/
def declared (sig : Signature) : Ty → Bool
  | .bool | .int => true
  | .sort n => sig.sorts.contains n
  | .data d => !(sig.ctorsOf d).isEmpty
  | .map k v => k.isScalar && sig.declared k && sig.declared v

end Signature

end Checker
