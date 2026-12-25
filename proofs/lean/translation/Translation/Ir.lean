/-!
# What an app is: the part of SPEC S-IR-04's IR that this spike covers

An app is a table of actions over typed records, plus rules about those records. This file is
only the data. What it means is in `Meaning.lean`, and the questions asked of it are in
`Questions.lean`.

A proof here is about this Lean description of the IR and not about the Rust IR in `temper-ir`,
which is far richer. `Translation.lean` lists the differences that matter. Keeping the two equal is
the job of the checks' comparison of sampled moves (C-12), `checks/49-lean-meaning`.
-/

namespace Translation

/-- The scalar value types, which can also key sets and maps and have decidable equality. -/
inductive KeyType where
  | bool
  | int
  | text
  | status
  | recordId
  deriving DecidableEq, Repr

/-- The Lean values of each scalar key type. Integers are unbounded, as S-IR-04 says. -/
@[reducible] def KeyType.Value : KeyType → Type
  | .bool => Bool
  | .int => Int
  | .text => String
  | .status => String
  | .recordId => Nat

instance keyHasDecidableEq : (k : KeyType) → DecidableEq k.Value
  | .bool => inferInstanceAs (DecidableEq Bool)
  | .int => inferInstanceAs (DecidableEq Int)
  | .text => inferInstanceAs (DecidableEq String)
  | .status => inferInstanceAs (DecidableEq String)
  | .recordId => inferInstanceAs (DecidableEq Nat)

/-- The empty value of each scalar key type. -/
def blankKeyValue : (k : KeyType) → k.Value
  | .bool => false
  | .int => 0
  | .text => ""
  | .status => ""
  | .recordId => 0

/-- The value types this spike covers, including finite sets and maps over scalar keys. -/
inductive ValueType where
  | bool
  | int
  | text
  | status
  | recordId
  | set (elem : KeyType)
  | map (key val : KeyType)
  deriving DecidableEq, Repr

/-- Every key type is a value type. -/
@[reducible] def KeyType.toValueType : KeyType → ValueType
  | .bool => .bool
  | .int => .int
  | .text => .text
  | .status => .status
  | .recordId => .recordId

/-- The Lean values of each type. Integers are unbounded, as S-IR-04 says. Sets and maps are finite
lists of keys or key-value pairs so evaluation stays computable. -/
@[reducible] def ValueType.Value : ValueType → Type
  | .bool => Bool
  | .int => Int
  | .text => String
  | .status => String
  | .recordId => Nat
  | .set k => List k.Value
  | .map k v => List (k.Value × v.Value)

theorem KeyType.value_eq_toValueType (k : KeyType) : k.toValueType.Value = k.Value := by
  cases k <;> rfl

/-- Extensional equality on values (value equality on scalars, membership/lookup equivalence on sets and maps). -/
@[reducible] def ValueType.equiv : (t : ValueType) → t.Value → t.Value → Bool
  | .bool, a, b => decide (a = b)
  | .int, a, b => decide (a = b)
  | .text, a, b => decide (a = b)
  | .status, a, b => decide (a = b)
  | .recordId, a, b => decide (a = b)
  | .set k, a, b =>
    letI := keyHasDecidableEq k
    a.all (b.contains ·) && b.all (a.contains ·)
  | .map k v, a, b =>
    letI := keyHasDecidableEq k
    letI := keyHasDecidableEq v
    let d := blankKeyValue v
    a.all (fun p => decide ((a.lookup p.1).getD d = (b.lookup p.1).getD d)) &&
    b.all (fun p => decide ((a.lookup p.1).getD d = (b.lookup p.1).getD d))

instance valueHasDecidableEq : (t : ValueType) → DecidableEq t.Value
  | .bool => inferInstanceAs (DecidableEq Bool)
  | .int => inferInstanceAs (DecidableEq Int)
  | .text => inferInstanceAs (DecidableEq String)
  | .status => inferInstanceAs (DecidableEq String)
  | .recordId => inferInstanceAs (DecidableEq Nat)
  | .set k =>
    letI := keyHasDecidableEq k
    inferInstanceAs (DecidableEq (List k.Value))
  | .map k v =>
    letI := keyHasDecidableEq k
    letI := keyHasDecidableEq v
    inferInstanceAs (DecidableEq (List (k.Value × v.Value)))

/-- A named, typed field of a record, an input or the context. -/
structure Field where
  name : String
  type : ValueType
  deriving DecidableEq, Repr

/-- A row gives every field a value of that field's type. Records, inputs and the context are
all rows, so a read can never have the wrong type. -/
abbrev Row := (field : Field) → field.type.Value

/-- The one status field. SPEC names it by a mark on the Record; here its name is fixed. -/
abbrev statusField : Field := ⟨"status", .status⟩

/-- The commit's time, read from the context. -/
abbrev nowField : Field := ⟨"now", .int⟩

/-- The one closed expression form that guards, effects and rules lower to. `Slot` says what an
expression may read from, so the type itself stops a rule from reading a move's input and a
guard from reading another actor's record.

A time and a count of milliseconds are `.int` here. `minusCount` is where a count differs from an integer:
`Type::Milliseconds` is never below zero, so taking one count from another can stop the move (`Expr.stops`).
Adding two can't go below zero, so it is `plus`. -/
inductive Expr (Slot : Type) : ValueType → Type where
  | literal {t : ValueType} (value : t.Value) : Expr Slot t
  | read (slot : Slot) (field : Field) : Expr Slot field.type
  | equal {t : ValueType} (a b : Expr Slot t) : Expr Slot .bool
  | lessThan (a b : Expr Slot .int) : Expr Slot .bool
  | atMost (a b : Expr Slot .int) : Expr Slot .bool
  | plus (a b : Expr Slot .int) : Expr Slot .int
  | minus (a b : Expr Slot .int) : Expr Slot .int
  | minusCount (a b : Expr Slot .int) : Expr Slot .int
  | and (a b : Expr Slot .bool) : Expr Slot .bool
  | or (a b : Expr Slot .bool) : Expr Slot .bool
  | not (a : Expr Slot .bool) : Expr Slot .bool
  | ifThenElse {t : ValueType} (condition : Expr Slot .bool) (a b : Expr Slot t) : Expr Slot t
  | times (a b : Expr Slot .int) : Expr Slot .int
  | bound (name : String) (k : KeyType) : Expr Slot k.toValueType
  | emptySet (k : KeyType) : Expr Slot (.set k)
  | setContains {k : KeyType} (s : Expr Slot (.set k)) (x : Expr Slot k.toValueType) : Expr Slot .bool
  | setInsert {k : KeyType} (s : Expr Slot (.set k)) (x : Expr Slot k.toValueType) : Expr Slot (.set k)
  | setRemove {k : KeyType} (s : Expr Slot (.set k)) (x : Expr Slot k.toValueType) : Expr Slot (.set k)
  | setFilter {k : KeyType} (s : Expr Slot (.set k)) (name : String) (pred : Expr Slot .bool) : Expr Slot (.set k)
  | emptyMap (k v : KeyType) : Expr Slot (.map k v)
  | mapGet {k v : KeyType} (m : Expr Slot (.map k v)) (x : Expr Slot k.toValueType) : Expr Slot v.toValueType
  | mapPut {k v : KeyType} (m : Expr Slot (.map k v)) (x : Expr Slot k.toValueType)
      (val : Expr Slot v.toValueType) : Expr Slot (.map k v)
  | forAll {k : KeyType} (s : Expr Slot (.set k)) (name : String) (body : Expr Slot .bool) : Expr Slot .bool
  | exists_ {k : KeyType} (s : Expr Slot (.set k)) (name : String) (body : Expr Slot .bool) : Expr Slot .bool

/-- Cast a key value into the corresponding value type. -/
@[reducible] def KeyType.toValue {k : KeyType} (x : k.Value) : k.toValueType.Value :=
  match k with
  | .bool => x
  | .int => x
  | .text => x
  | .status => x
  | .recordId => x

/-- Cast a value of `k.toValueType` back to `k.Value`. -/
@[reducible] def KeyType.ofValue {k : KeyType} (x : k.toValueType.Value) : k.Value :=
  match k with
  | .bool => x
  | .int => x
  | .text => x
  | .status => x
  | .recordId => x

@[simp] theorem KeyType.ofValue_toValue {k : KeyType} (x : k.Value) :
    KeyType.ofValue (KeyType.toValue x) = x := by cases k <;> rfl

@[simp] theorem KeyType.toValue_ofValue {k : KeyType} (x : k.toValueType.Value) :
    KeyType.toValue (KeyType.ofValue x) = x := by cases k <;> rfl

/-- Values of bound variables in scope (`setFilter`, `forAll`, `exists_`). -/
abbrev BoundEnv := String → (k : KeyType) → k.Value

/-- No bound variables in scope: every name maps to its type's blank value. -/
def BoundEnv.empty : BoundEnv := fun _ k => blankKeyValue k

/-- Bind one variable name and key type to a value. -/
def BoundEnv.set (benv : BoundEnv) (name : String) (k : KeyType) (val : k.Value) : BoundEnv :=
  fun n k' => if _ : n = name then if hk : k' = k then hk ▸ val else benv n k' else benv n k'

@[simp] theorem BoundEnv.set_same (benv : BoundEnv) (name : String) (k : KeyType) (val : k.Value) :
    (benv.set name k val) name k = val := by simp [BoundEnv.set]

/-- Ambient bound-variable context for `Expr.eval` and `Expr.stops`, defaulting to empty at top level. -/
class BoundCtx where
  env : BoundEnv

instance : BoundCtx := ⟨BoundEnv.empty⟩

/-- What a guard or an effect may read: the record as it was before the move, the move's input,
and the context (`now`, principal and cause, S-IR-02). -/
inductive MoveSlot where
  | record
  | input
  | context

/-- What a single-record rule reads. -/
inductive OneRecord where
  | record

/-- What a cross-record rule reads: two different records. -/
inductive TwoRecords where
  | left
  | right

/-- What a step rule reads: one record before and after one move. -/
inductive BeforeAndAfter where
  | before
  | after

/-- One effect: this field gets this value, computed from the records before the move. -/
structure Effect where
  field : Field
  value : Expr MoveSlot field.type

/-- How a move may start: a first move needs the record not to exist, any other needs it to
exist in one of the action's source statuses (S-IR-02's two templates).

`initial` is the row a first move starts from: what its record type declares a record starts with
(`Field.initial` in `temper-ir`). A field that declares nothing still has a value here, since a row
gives every field one. No app can depend on that value: the loader refuses a first move that
leaves such a field unset, and refuses one that reads the record it is making. -/
inductive Start where
  | firstMove (initial : Row)
  | fromStatuses (statuses : List String)

/-- The moves a follow-on's typed outcome goes on to (`OutcomePaths` in `temper-ir`). Each names an action
of the sender's actor and runs on the sender's record, whichever record the follow-on went to (S-WORK-05,
S-WORK-09). A path left out means that outcome moves nothing. SPEC's form is an ordered list of candidates
(S-MODULE-06) and the IR holds one, so this holds one: `Translation.lean`, "Findings". -/
structure OutcomePaths where
  applied : Option String
  failed : Option String
  unknown : Option String
  refused : Option String

/-- A call's request as an action declares it: one expression of any type, read on the records before the
move. `FollowOn::OutsideCall` holds one as `request`, and `FollowOn::ModuleCall` as `input`. -/
abbrev RequestExpr := (t : ValueType) × Expr MoveSlot t

/-- A call's request once a commit has fixed it. -/
abbrev RequestValue := (t : ValueType) × t.Value

/-- What a follow-on is, as `FollowOn` is in `temper-ir`. The kernel runs it as a separate later move
(S-WORK-12). `Wait`, `To` and `Request` are expressions when an action declares it and values once a commit has
fixed it, so this one shape serves both.

- A timer fires its action on the record that armed it. Its `wait` is read as the move leaves that record,
  and its due time is the commit's time plus that wait (`timer_due` in `interpret.rs`). It declares no
  outcome paths, so its give-up, when the host stops delivering it, writes no record of the app (S-WORK-03).
  A record holds one arming per timer, the follow-on's `name`, so arming it again replaces the last (S-WORK-02).
- An intent is a later move on the same record. It too declares no paths.
- A message runs its action on the record it names. Its outcome comes back to the sender.
- A call, outside or to a module, has no action of its own: its answer takes the `applied` path, with the
  answer as its input, and each other outcome its own path. The commit evaluates its `request`, which can stop
  the move, as the Rust step's `plan` does. -/
inductive FollowOnKind (Wait To Request : Type) where
  | timer (fires : String) (wait : Wait)
  | intent (action : String)
  | message (action : String) (to : To) (paths : OutcomePaths)
  | call (request : Request) (paths : OutcomePaths)

/-- A follow-on an action declares. `input` is what its move gets, fixed by the commit that arms it. A
timer's `wait` also reads `.record`, there meaning the record after the move. A call's move gets its answer, so
a call has no `input` of its own: what it sends is its `request`. -/
structure FollowOn where
  name : String
  kind : FollowOnKind (Expr MoveSlot .int) (Expr MoveSlot .recordId) RequestExpr
  input : List Effect

/-- One row of the app's transition table. -/
structure Action where
  name : String
  recordType : String
  start : Start
  guard : Expr MoveSlot .bool
  effects : List Effect
  followOns : List FollowOn

/-- An app, as far as this spike looks at one. -/
structure App where
  actions : List Action

/-- A leads-to outline: the kernel's own follow-on that a liveness rule leans on, and the actions whose
moves arrive. A liveness rule with no outline gets no questions. -/
structure LeadsToOutline where
  followOn : String
  arrivals : List String

/-- What a liveness rule reads: whole tables, with no record of its own (`RuleForm::Liveness` names none,
and the explorer reads it of each state). This is the part of its expression form that this spike covers:
one record type, with one "there is" or "every". -/
inductive TablesExpr where
  | someRecord (recordType : String) (holds : Expr OneRecord .bool)
  | everyRecord (recordType : String) (holds : Expr OneRecord .bool)

/-- The rule kinds S-IR-04 lists, and the step rule of its default.

- `helper` is an agent's helper fact, proved along with the rule.
- `leftHelper` and `rightHelper` are single-record facts about each side of a cross-record rule.
- A step rule is checked on every move. `holds` reads a record before and after a move on it.
  `ofNewRecord` reads the record a first move makes, which has no before: S-IR-04's "records before
  the move" hold no row for it, as `rule_checks.rs` runs it. `.literal true` is how a rule says it asks
  nothing of a new record, which is written in the rule and asked of the rule's author.
- A liveness rule says that from any state where `whenever` holds, `eventually` holds at that state or a
  later one (`RuleForm::Liveness`). -/
inductive Rule where
  | singleRecord (recordType : String) (holds helper : Expr OneRecord .bool)
  | crossRecord (leftType rightType : String) (holds : Expr TwoRecords .bool)
      (leftHelper rightHelper : Expr OneRecord .bool)
  | stepRule (recordType : String) (holds : Expr BeforeAndAfter .bool)
      (ofNewRecord : Expr OneRecord .bool)
  | liveness (whenever eventually : TablesExpr) (outline : Option LeadsToOutline)

end Translation
