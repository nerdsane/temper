import Checker.Proof
import Translation.Main

/-!
# A question of the translation as a question for the proof checker

`Translation.Question` is a term over the IR's value types, with free variables, and `Question.Valid`
says what makes it true. `Checker.Term` is the proof language's. `printQuestion` writes the one as the
other: a variable is a declared constant, Booleans and integers are themselves, and text, statuses and
record ids are elements of a declared sort, each value a declared constant. It gives `none` if two
different things would get one name, which a proof could then confuse.
-/

namespace Link

open Translation (ValueType Field LogicSlot Assignment Question)

deriving instance DecidableEq for LogicSlot

/-- The sort of a value type. -/
def sortOfType : ValueType → Checker.Ty
  | .bool => .bool
  | .int => .int
  | .text => .sort "Text"
  | .status => .sort "Status"
  | .recordId => .sort "RecordId"

def slotName : LogicSlot → String
  | .moved => "moved"
  | .other => "other"
  | .input => "input"
  | .context => "context"

def typeName : ValueType → String
  | .bool => "bool"
  | .int => "int"
  | .text => "text"
  | .status => "status"
  | .recordId => "id"

/-- What a question names with a declared constant. -/
inductive Leaf where
  | var (slot : LogicSlot) (field : Field)
  | text (value : String)
  | status (value : String)
  | recordId (value : Nat)
  deriving DecidableEq

def hexNibble (n : Nat) : Char :=
  if n < 10 then Char.ofNat (48 + n) else Char.ofNat (87 + n)

/-- Injective ASCII hex encoding for arbitrary UTF-8 text literals so every literal is a valid SMT-LIB symbol. -/
def hexEncode (s : String) : String :=
  String.ofList (s.toUTF8.toList.flatMap fun b => [hexNibble (b.toNat / 16), hexNibble (b.toNat % 16)])

def Leaf.name : Leaf → String
  | .var slot field => s!"{slotName slot}.{typeName field.type}.{field.name}"
  | .text value => s!"text.x{hexEncode value}"
  | .status value => s!"status.{value}"
  | .recordId value => s!"id.{value}"

def Leaf.sort : Leaf → Checker.Ty
  | .var _ field => sortOfType field.type
  | .text _ => .sort "Text"
  | .status _ => .sort "Status"
  | .recordId _ => .sort "RecordId"

/-- A literal of a value type, as a term. -/
def literalTerm : (t : ValueType) → t.Value → Checker.Term
  | .bool, value => .bool value
  | .int, value => .int value
  | .text, value => .app (.symbol (Leaf.text value).name) []
  | .status, value => .app (.symbol (Leaf.status value).name) []
  | .recordId, value => .app (.symbol (Leaf.recordId value).name) []

/-- What a literal of a value type names. -/
def literalLeaves : (t : ValueType) → t.Value → List Leaf
  | .bool, _ | .int, _ => []
  | .text, value => [.text value]
  | .status, value => [.status value]
  | .recordId, value => [.recordId value]

/-- A term of the translation's logic as a term of the proof language. -/
def print : {t : ValueType} → Translation.Term t → Checker.Term
  | _, .var slot field => .app (.symbol (Leaf.var slot field).name) []
  | t, .const value => literalTerm t value
  | _, .eq a b => .eq (print a) (print b)
  | _, .lt a b => .lt (print a) (print b)
  | _, .add a b => .add [print a, print b]
  | _, .sub a b => .sub (print a) (print b)
  | _, .neg a => .not (print a)
  | _, .conj a b => .and [print a, print b]
  | _, .disj a b => .or [print a, print b]
  | _, .implies a b => .implies (print a) (print b)
  | _, .ite c a b => .ite (print c) (print a) (print b)

/-- What a term names. -/
def leaves : {t : ValueType} → Translation.Term t → List Leaf
  | _, .var slot field => [.var slot field]
  | t, .const value => literalLeaves t value
  | _, .eq a b | _, .lt a b | _, .add a b | _, .sub a b | _, .conj a b | _, .disj a b
  | _, .implies a b => leaves a ++ leaves b
  | _, .neg a => leaves a
  | _, .ite c a b => leaves c ++ leaves a ++ leaves b

/-- The first of these with this name. -/
def firstNamed (name : String) : List Leaf → Option Leaf
  | [] => none
  | l :: ls => if l.name = name then some l else firstNamed name ls

/-- No two different things have one name. -/
def namesAreGood (ls : List Leaf) : Bool :=
  ls.all fun l => firstNamed l.name ls == some l

/-- What a question over these constants declares. -/
def signatureOf (ls : List Leaf) : Checker.Signature where
  sorts := ["Text", "Status", "RecordId"]
  symbols := ls.map fun l => (l.name, [], l.sort)
  datatypes := []

/-- A question as what it declares and what it says, unless two things would have one name. -/
def printQuestion (q : Question) : Option (Checker.Signature × Checker.Term) :=
  if namesAreGood (leaves q) then some (signatureOf (leaves q), print q) else none

/-- Whether two leaves are literals of the same declared sort. -/
def sameLiteralKind : Leaf → Leaf → Bool
  | .text _, .text _ => true
  | .status _, .status _ => true
  | .recordId _, .recordId _ => true
  | _, _ => false

/-- The disequality fact between two distinct literals of the same sort. -/
def distinctPair (a b : Leaf) : Option Checker.Term :=
  if sameLiteralKind a b && a != b then
    some (.not (.eq (.app (.symbol a.name) []) (.app (.symbol b.name) [])))
  else
    none

/-- Pairwise disequalities over a list of leaves. -/
def distinctPairsFrom : List Leaf → List Checker.Term
  | [] => []
  | l :: rest => (rest.filterMap (distinctPair l)) ++ distinctPairsFrom rest

/-- Deduplicate leaves preserving membership. -/
def dedupLeaves : List Leaf → List Leaf
  | [] => []
  | l :: rest => if l ∈ rest then dedupLeaves rest else l :: dedupLeaves rest

/-- All pairwise disequalities among distinct literal constants of the same sort in `ls`.
Each holds in `modelOf ls values` because distinct Lean strings/nats map to distinct elements. -/
def distinctLiterals (ls : List Leaf) : List Checker.Term :=
  distinctPairsFrom (dedupLeaves ls)

end Link
