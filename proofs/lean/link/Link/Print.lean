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

open Translation (KeyType ValueType Field LogicSlot Assignment Question)

deriving instance DecidableEq for LogicSlot

/-- The sort of a scalar key type. -/
def sortOfKey : KeyType → Checker.Ty
  | .bool => .bool
  | .int => .int
  | .text => .sort "Text"
  | .status => .sort "Status"
  | .recordId => .sort "RecordId"

/-- The sort of a value type. -/
def sortOfType : ValueType → Checker.Ty
  | .bool => .bool
  | .int => .int
  | .text => .sort "Text"
  | .status => .sort "Status"
  | .recordId => .sort "RecordId"
  | .set k => .map (sortOfKey k) .bool
  | .map k v => .map (sortOfKey k) (sortOfKey v)

def slotName : LogicSlot → String
  | .moved => "moved"
  | .other => "other"
  | .input => "input"
  | .context => "context"

def keyTypeName : KeyType → String
  | .bool => "bool"
  | .int => "int"
  | .text => "text"
  | .status => "status"
  | .recordId => "id"

def typeName : ValueType → String
  | .bool => "bool"
  | .int => "int"
  | .text => "text"
  | .status => "status"
  | .recordId => "id"
  | .set k => s!"set.{keyTypeName k}"
  | .map k v => s!"map.{keyTypeName k}.{keyTypeName v}"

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

/-- A literal of a scalar key type, as a term. -/
def literalKeyTerm : (k : KeyType) → k.Value → Checker.Term
  | .bool, value => .bool value
  | .int, value => .int value
  | .text, value => .app (.symbol (Leaf.text value).name) []
  | .status, value => .app (.symbol (Leaf.status value).name) []
  | .recordId, value => .app (.symbol (Leaf.recordId value).name) []

/-- What a literal of a scalar key type names. -/
def literalKeyLeaves : (k : KeyType) → k.Value → List Leaf
  | .bool, _ | .int, _ => []
  | .text, value => [.text value]
  | .status, value => [.status value]
  | .recordId, value => [.recordId value]

/-- A literal of a value type, as a term. -/
def literalTerm : (t : ValueType) → t.Value → Checker.Term
  | .bool, value => .bool value
  | .int, value => .int value
  | .text, value => .app (.symbol (Leaf.text value).name) []
  | .status, value => .app (.symbol (Leaf.status value).name) []
  | .recordId, value => .app (.symbol (Leaf.recordId value).name) []
  | .set _, _ => .bool false
  | .map _ _, _ => .bool false

/-- What a literal of a value type names. -/
def literalLeaves : (t : ValueType) → t.Value → List Leaf
  | .bool, _ | .int, _ => []
  | .text, value => [.text value]
  | .status, value => [.status value]
  | .recordId, value => [.recordId value]
  | .set k, xs => xs.flatMap (literalKeyLeaves k)
  | .map k v, entries =>
    entries.flatMap (fun p => literalKeyLeaves k p.1 ++ literalKeyLeaves v p.2) ++
      literalKeyLeaves v (Translation.blankKeyValue v)

/-- Mapping from bound IR variable names to the `Checker.Term` standing for them. -/
abbrev BindMap := List (String × KeyType × Checker.Term)

def lookupBind (bmap : BindMap) (name : String) (k : KeyType) : Option Checker.Term :=
  match bmap with
  | [] => none
  | (n, k', ct) :: rest => if n = name ∧ k' = k then some ct else lookupBind rest name k

def castSet {t : ValueType} {k : KeyType} (h : t = .set k) (v : t.Value) : List k.Value := by
  cases h; exact v

@[simp] theorem castSet_rfl {k : KeyType} (xs : List k.Value) : castSet rfl xs = xs := rfl

def castMap {t : ValueType} {k v : KeyType} (h : t = .map k v) (x : t.Value) : List (k.Value × v.Value) := by
  cases h; exact x

@[simp] theorem castMap_rfl {k v : KeyType} (entries : List (k.Value × v.Value)) :
    castMap rfl entries = entries := rfl

mutual
  /-- Membership test `(cx ∈ s)` lowered directly to `Checker.Term` without `store` or `const-array`. -/
  def printSetMemAux (depth : Nat) (bmap : BindMap) :
      {t : ValueType} → Translation.Term t → (k : KeyType) → t = .set k → Checker.Term → Checker.Term
    | _, .var slot field, _, _, cx =>
      .app .select [.app (.symbol (Leaf.var slot field).name) [], cx]
    | _, .const xs, k, h, cx =>
      (castSet h xs).foldr (fun e acc => .or [.eq cx (literalKeyTerm k e), acc]) (.bool false)
    | _, .ite c a b, k, h, cx =>
      .ite (printWith depth bmap c)
        (printSetMemAux depth bmap a k h cx)
        (printSetMemAux depth bmap b k h cx)
    | _, .setEmpty _, _, _, _ => .bool false
    | _, .setAdd (k := k') s y, _, _, cx =>
      .or [.eq cx (printWith depth bmap y), printSetMemAux depth bmap s k' rfl cx]
    | _, .setDel (k := k') s y, _, _, cx =>
      .and [.not (.eq cx (printWith depth bmap y)), printSetMemAux depth bmap s k' rfl cx]
    | _, .setFilt (k := k') s name pred, _, _, cx =>
      .and [printSetMemAux depth bmap s k' rfl cx, printWith depth ((name, k', cx) :: bmap) pred]
    | _, .closed s, k, h, cx => printSetMemAux depth [] s k h cx
    | _, .eq _ _, _, _, _ | _, .lt _ _, _, _, _ | _, .add _ _, _, _, _ | _, .sub _ _, _, _, _
    | _, .neg _, _, _, _ | _, .conj _ _, _, _, _ | _, .disj _ _, _, _, _ | _, .implies _ _, _, _, _
    | _, .mul _ _, _, _, _ | _, .bvar _ _, _, _, _ | _, .setMem _ _, _, _, _
    | _, .mapEmpty _ _, _, _, _ | _, .mapSelect _ _, _, _, _ | _, .mapStore _ _ _, _, _, _
    | _, .forAll _ _ _, _, _, _ | _, .exists_ _ _ _, _, _, _ => .bool false

  /-- Map lookup `m[cx]` lowered directly to `Checker.Term` without `store` or `const-array`. -/
  def printMapSelectAux (depth : Nat) (bmap : BindMap) :
      {t : ValueType} → Translation.Term t → (k v : KeyType) → t = .map k v → Checker.Term → Checker.Term
    | _, .var slot field, _, _, _, cx =>
      .app .select [.app (.symbol (Leaf.var slot field).name) [], cx]
    | _, .const entries, k, v, h, cx =>
      (castMap h entries).foldr
        (fun p acc => .ite (.eq cx (literalKeyTerm k p.1)) (literalKeyTerm v p.2) acc)
        (literalKeyTerm v (Translation.blankKeyValue v))
    | _, .ite c a b, k, v, h, cx =>
      .ite (printWith depth bmap c)
        (printMapSelectAux depth bmap a k v h cx)
        (printMapSelectAux depth bmap b k v h cx)
    | _, .mapEmpty _ v', _, _, _, _ => literalKeyTerm v' (Translation.blankKeyValue v')
    | _, .mapStore (k := k') (v := v') m y val, _, _, _, cx =>
      .ite (.eq cx (printWith depth bmap y))
        (printWith depth bmap val)
        (printMapSelectAux depth bmap m k' v' rfl cx)
    | _, .closed m, k, v, h, cx => printMapSelectAux depth [] m k v h cx
    | _, .eq _ _, _, v, _, _ | _, .lt _ _, _, v, _, _ | _, .add _ _, _, v, _, _ | _, .sub _ _, _, v, _, _
    | _, .neg _, _, v, _, _ | _, .conj _ _, _, v, _, _ | _, .disj _ _, _, v, _, _ | _, .implies _ _, _, v, _, _
    | _, .mul _ _, _, v, _, _ | _, .bvar _ _, _, v, _, _ | _, .setEmpty _, _, v, _, _
    | _, .setMem _ _, _, v, _, _ | _, .setAdd _ _, _, v, _, _ | _, .setDel _ _, _, v, _, _
    | _, .setFilt _ _ _, _, v, _, _ | _, .mapSelect _ _, _, v, _, _
    | _, .forAll _ _ _, _, v, _, _ | _, .exists_ _ _ _, _, v, _, _ =>
      literalKeyTerm v (Translation.blankKeyValue v)

  /-- A term of the translation's logic as a term of the proof language, under bound variables `bmap`
  and quantifier nesting depth `depth` (allocating fresh `q.{depth}` variables). -/
  def printWith (depth : Nat) (bmap : BindMap) : {t : ValueType} → Translation.Term t → Checker.Term
    | _, .var slot field => .app (.symbol (Leaf.var slot field).name) []
    | t, .const value => literalTerm t value
    | _, .eq (t := t) a b =>
      match t, a, b with
      | .set k, a, b =>
        let v : Checker.Var := ⟨s!"q.{depth}", sortOfKey k⟩
        .forall_ [v] (.eq (printSetMemAux (depth + 1) bmap a k rfl (.var v))
          (printSetMemAux (depth + 1) bmap b k rfl (.var v)))
      | .map k vty, a, b =>
        let v : Checker.Var := ⟨s!"q.{depth}", sortOfKey k⟩
        .forall_ [v] (.eq (printMapSelectAux (depth + 1) bmap a k vty rfl (.var v))
          (printMapSelectAux (depth + 1) bmap b k vty rfl (.var v)))
      | .bool, a, b | .int, a, b | .text, a, b | .status, a, b | .recordId, a, b =>
        .eq (printWith depth bmap a) (printWith depth bmap b)
    | _, .lt a b => .lt (printWith depth bmap a) (printWith depth bmap b)
    | _, .add a b => .add [printWith depth bmap a, printWith depth bmap b]
    | _, .sub a b => .sub (printWith depth bmap a) (printWith depth bmap b)
    | _, .neg a => .not (printWith depth bmap a)
    | _, .conj a b => .and [printWith depth bmap a, printWith depth bmap b]
    | _, .disj a b => .or [printWith depth bmap a, printWith depth bmap b]
    | _, .implies a b => .implies (printWith depth bmap a) (printWith depth bmap b)
    | _, .ite c a b => .ite (printWith depth bmap c) (printWith depth bmap a) (printWith depth bmap b)
    | _, .mul a b => .mul [printWith depth bmap a, printWith depth bmap b]
    | _, .bvar name k => (lookupBind bmap name k).getD (literalKeyTerm k (Translation.blankKeyValue k))
    | _, .setEmpty _ => .bool false
    | _, .setMem (k := k) s x => printSetMemAux depth bmap s k rfl (printWith depth bmap x)
    | _, .setAdd _ _ => .bool false
    | _, .setDel _ _ => .bool false
    | _, .setFilt _ _ _ => .bool false
    | _, .mapEmpty _ _ => .bool false
    | _, .mapSelect (k := k) (v := v) m x => printMapSelectAux depth bmap m k v rfl (printWith depth bmap x)
    | _, .mapStore _ _ _ => .bool false
    | _, .forAll (k := k) s name body =>
      let v : Checker.Var := ⟨s!"q.{depth}", sortOfKey k⟩
      .forall_ [v]
        (.implies (printSetMemAux (depth + 1) bmap s k rfl (.var v))
          (printWith (depth + 1) ((name, k, .var v) :: bmap) body))
    | _, .exists_ (k := k) s name body =>
      let v : Checker.Var := ⟨s!"q.{depth}", sortOfKey k⟩
      .exists_ [v]
        (.and [printSetMemAux (depth + 1) bmap s k rfl (.var v),
          printWith (depth + 1) ((name, k, .var v) :: bmap) body])
    | _, .closed term => printWith depth [] term
end

def printSetMem (depth : Nat) (bmap : BindMap) {k : KeyType}
    (s : Translation.Term (.set k)) (cx : Checker.Term) : Checker.Term :=
  printSetMemAux depth bmap s k rfl cx

def printMapSelect (depth : Nat) (bmap : BindMap) {k v : KeyType}
    (m : Translation.Term (.map k v)) (cx : Checker.Term) : Checker.Term :=
  printMapSelectAux depth bmap m k v rfl cx

/-- A term of the translation's logic as a term of the proof language. -/
def print {t : ValueType} (term : Translation.Term t) : Checker.Term :=
  printWith 0 [] term

/-- What a term names, tracking which bound variables are currently in scope. -/
def leavesWith (bound : List (String × KeyType)) : {t : ValueType} → Translation.Term t → List Leaf
  | _, .var slot field => [.var slot field]
  | t, .const value => literalLeaves t value
  | _, .eq a b | _, .lt a b | _, .add a b | _, .sub a b | _, .conj a b | _, .disj a b
  | _, .implies a b | _, .mul a b | _, .setMem a b | _, .setAdd a b | _, .setDel a b
  | _, .mapSelect a b => leavesWith bound a ++ leavesWith bound b
  | _, .neg a => leavesWith bound a
  | _, .ite c a b | _, .mapStore c a b => leavesWith bound c ++ leavesWith bound a ++ leavesWith bound b
  | _, .bvar name k =>
    if bound.any (fun p => p.1 == name && p.2 == k) then []
    else literalKeyLeaves k (Translation.blankKeyValue k)
  | _, .setEmpty _ => []
  | _, .mapEmpty _ v => literalKeyLeaves v (Translation.blankKeyValue v)
  | _, .setFilt (k := k) s name pred => leavesWith bound s ++ leavesWith ((name, k) :: bound) pred
  | _, .forAll (k := k) s name body => leavesWith bound s ++ leavesWith ((name, k) :: bound) body
  | _, .exists_ (k := k) s name body => leavesWith bound s ++ leavesWith ((name, k) :: bound) body
  | _, .closed term => leavesWith [] term

/-- What a term names. -/
def leaves {t : ValueType} (term : Translation.Term t) : List Leaf :=
  leavesWith [] term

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
