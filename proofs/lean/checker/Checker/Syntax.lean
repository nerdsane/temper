/-!
# What a proof talks about: sorts, terms and the declarations of a question

This is the term language of the checker's one proof language, node for node as the Rust terms
have it (`crates/temper-step/src/terms.rs`): a binder takes a list of distinct variables, and a
skolem is a `witness` of a closed `forall`. A term is plain data, so a checker can compare terms and
build new ones. What a term means is in `Meaning.lean`.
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

/-- A variable is its name and its sort, as the Rust terms have it: one name and sort is one
variable, wherever it is written. -/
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

inductive Quantifier where
  | forall_ | exists_
  deriving DecidableEq, Repr

inductive Term where
  | var (v : Var)
  | bool (b : Bool)
  | int (n : Int)
  | app (head : Head) (args : List Term)
  /-- A quantifier over a list of variables. The sort check holds them distinct and not empty. -/
  | quant (q : Quantifier) (vs : List Var) (body : Term)
  /-- The `index`th witness of a closed `forall` being false: a solver's skolem. -/
  | witness (of : Term) (index : Nat)
  deriving Repr

namespace Term

/-! ## Comparing terms -/

mutual
  def beq : Term → Term → Bool
    | .var a, .var b => a == b
    | .bool a, .bool b => a == b
    | .int a, .int b => a == b
    | .app h a, .app g b => h == g && beqList a b
    | .quant p v a, .quant q w b => p == q && v == w && beq a b
    | .witness a i, .witness b j => i == j && beq a b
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
    | .quant p v a, .quant q w b => by simp [beq, beq_iff a b, and_assoc]
    | .witness a i, .witness b j => by simp [beq, beq_iff a b, and_comm]
    | .var _, .bool _ | .var _, .int _ | .var _, .app _ _ | .var _, .quant _ _ _ | .var _, .witness _ _
    | .bool _, .var _ | .bool _, .int _ | .bool _, .app _ _ | .bool _, .quant _ _ _
    | .bool _, .witness _ _
    | .int _, .var _ | .int _, .bool _ | .int _, .app _ _ | .int _, .quant _ _ _ | .int _, .witness _ _
    | .app _ _, .var _ | .app _ _, .bool _ | .app _ _, .int _ | .app _ _, .quant _ _ _
    | .app _ _, .witness _ _
    | .quant _ _ _, .var _ | .quant _ _ _, .bool _ | .quant _ _ _, .int _ | .quant _ _ _, .app _ _
    | .quant _ _ _, .witness _ _
    | .witness _ _, .var _ | .witness _ _, .bool _ | .witness _ _, .int _ | .witness _ _, .app _ _
    | .witness _ _, .quant _ _ _ => by simp [beq]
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
@[match_pattern] abbrev forall_ (vs : List Var) (body : Term) : Term := .quant .forall_ vs body
@[match_pattern] abbrev exists_ (vs : List Var) (body : Term) : Term := .quant .exists_ vs body
@[match_pattern] abbrev true_ : Term := .bool true
@[match_pattern] abbrev false_ : Term := .bool false

/-! ## Free variables -/

mutual
  /-- The variables free in a term. A witness has none: it stands for one value. -/
  def freeVars : Term → List Var
    | .var v => [v]
    | .bool _ | .int _ | .witness _ _ => []
    | .app _ args => freeVarsList args
    | .quant _ vs body => (freeVars body).filter fun x => !vs.contains x

  def freeVarsList : List Term → List Var
    | [] => []
    | t :: ts => freeVars t ++ freeVarsList ts
end

/-- Whether `x` occurs free in a term. -/
def hasFree (x : Var) (t : Term) : Bool := (freeVars t).contains x

/-- A formula that can be a question's fact: closed, and holding no solver's name. A question has no
way to write a free variable, a `purify` or a `witness`. -/
def isPlainFact (t : Term) : Bool := (freeVars t).isEmpty && noSkolem t
where
  noSkolem : Term → Bool
    | .var _ | .bool _ | .int _ => true
    | .witness _ _ => false
    | .app h args => h != .purify && h != .list && noSkolemList args
    | .quant _ _ body => noSkolem body
  noSkolemList : List Term → Bool
    | [] => true
    | t :: ts => noSkolem t && noSkolemList ts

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

/-! ## What can key a map

A map's keys are values holding no map: a map from maps can't be written as a Lean function here, and
cvc5 refuses one. A datatype holding a map, however deep, is no key. -/

/-- Holds no map, given which datatypes hold none. -/
def noMapGiven (keyData : List Name) : Ty → Bool
  | .map _ _ => false
  | .data d => keyData.contains d
  | _ => true

/-- Takes out the datatypes that hold a map, given which were thought to hold none. -/
def stillNoMap (sig : Signature) (keyData : List Name) : List Name :=
  keyData.filter fun d => (sig.ctorsOf d).all fun c => c.2.all (noMapGiven keyData)

/-- Takes out a datatype that holds a map, as many times as there are datatypes. -/
def keySearch (sig : Signature) : List Name :=
  Nat.repeat sig.stillNoMap sig.datatypes.length (sig.datatypes.map (·.1))

/-- The datatypes that hold no map. If the search has not settled it has no answer, and none count. -/
def keyDatatypes (sig : Signature) : List Name :=
  if sig.stillNoMap sig.keySearch = sig.keySearch then sig.keySearch else []

/-- A sort that can key a map. -/
def isKey (sig : Signature) : Ty → Bool
  | .map _ _ => false
  | .data d => sig.keyDatatypes.contains d
  | _ => true

/-- A sort a question may use. -/
def declared (sig : Signature) : Ty → Bool
  | .bool | .int => true
  | .sort n => sig.sorts.contains n
  | .data d => !(sig.ctorsOf d).isEmpty
  | .map k v => sig.isKey k && sig.declared k && sig.declared v

/-! ## Which signatures have a model

A signature with no model would make every theorem here empty, so the checker refuses one. It has a
model when everything it declares uses declared sorts, and every datatype has a finite value, which
SMT-LIB asks of a datatype and cvc5 and Z3 both refuse otherwise (`model_exists`, `Models.lean`). -/

/-- A sort with a value, given which datatypes have one. A map has one if its values do. -/
def hasValueGiven (sig : Signature) (known : List Name) : Ty → Bool
  | .bool | .int => true
  | .sort n => sig.sorts.contains n
  | .data d => known.contains d
  | .map _ v => sig.hasValueGiven known v

/-- The datatypes with a constructor whose fields all have values, given which datatypes have them. -/
def valuesGrow (sig : Signature) (known : List Name) : List Name :=
  (sig.datatypes.map (·.1)).filter fun d =>
    (sig.ctorsOf d).any fun c =>
      sig.fieldsOf d c.1 == some c.2 && c.2.all (sig.hasValueGiven known)

/-- The datatypes with a finite value. -/
def datatypesWithValues (sig : Signature) : List Name :=
  Nat.repeat sig.valuesGrow sig.datatypes.length []

/-- Whether a list says no name twice. -/
def noRepeats : List Name → Bool
  | [] => true
  | n :: ns => !ns.contains n && noRepeats ns

/-- A signature the checker takes: one with a model, by `model_exists`, and no constructor said twice in a
datatype, which cvc5 and Z3 refuse. A selector said twice can't be said here at all, as a field is its
position, so what reads a question must refuse one, and `translate/proof_to_lean.py` and the Rust reader do. -/
def wellFormed (sig : Signature) : Bool :=
  (sig.datatypes.all fun d =>
    !(sig.ctorsOf d.1).isEmpty && sig.datatypesWithValues.contains d.1 &&
      ((sig.ctorsOf d.1).all fun c => c.2.all sig.declared) && noRepeats (d.2.map (·.1))) &&
  sig.symbols.all fun s => s.2.1.all sig.declared && sig.declared s.2.2

end Signature

end Checker
