/-!
# What an app is: the part of SPEC S-IR-04's IR that this spike covers

An app is a table of actions over typed records, plus rules about those records. This file is
only the data. What it means is in `Meaning.lean`, and the questions asked of it are in
`Questions.lean`.

A proof here is about this Lean description of the IR and not about the Rust IR in `temper-ir`,
which is far richer. `Translation.lean` lists the differences that matter. Keeping the two equal is
the job of the gate's comparison of sampled moves (C-12), which does not exist yet.
-/

namespace Translation

/-- The value types this spike covers. SPEC's list is longer: time, blobs, lists, sets, maps,
records and sums are not here yet. -/
inductive ValueType where
  | bool
  | int
  | text
  | status
  | recordId
  deriving DecidableEq, Repr

/-- The Lean values of each type. Integers are unbounded, as S-IR-04 says. -/
@[reducible] def ValueType.Value : ValueType → Type
  | .bool => Bool
  | .int => Int
  | .text => String
  | .status => String
  | .recordId => Nat

instance valueHasDecidableEq : (t : ValueType) → DecidableEq t.Value
  | .bool => inferInstanceAs (DecidableEq Bool)
  | .int => inferInstanceAs (DecidableEq Int)
  | .text => inferInstanceAs (DecidableEq String)
  | .status => inferInstanceAs (DecidableEq String)
  | .recordId => inferInstanceAs (DecidableEq Nat)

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
guard from reading another actor's record. -/
inductive Expr (Slot : Type) : ValueType → Type where
  | literal {t : ValueType} (value : t.Value) : Expr Slot t
  | read (slot : Slot) (field : Field) : Expr Slot field.type
  | equal {t : ValueType} (a b : Expr Slot t) : Expr Slot .bool
  | lessThan (a b : Expr Slot .int) : Expr Slot .bool
  | atMost (a b : Expr Slot .int) : Expr Slot .bool
  | plus (a b : Expr Slot .int) : Expr Slot .int
  | minus (a b : Expr Slot .int) : Expr Slot .int
  | and (a b : Expr Slot .bool) : Expr Slot .bool
  | or (a b : Expr Slot .bool) : Expr Slot .bool
  | not (a : Expr Slot .bool) : Expr Slot .bool
  | ifThenElse {t : ValueType} (condition : Expr Slot .bool) (a b : Expr Slot t) : Expr Slot t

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
gives every field one. No real app can depend on that value: the loader refuses a first move that
leaves such a field unset, and refuses one that reads the record it is making. -/
inductive Start where
  | firstMove (initial : Row)
  | fromStatuses (statuses : List String)

/-- Which record a follow-on goes to. -/
inductive FollowOnTarget where
  | ownRecord
  | recordAt (id : Expr MoveSlot .recordId)

/-- A follow-on an action declares: a timer, an intent, a message or an outside call. The kernel
runs it as a separate later move (S-WORK-12). `answeredOutside` marks an outside call or a module,
whose answer is any value and arrives only when the follow-on ends. -/
structure FollowOn where
  name : String
  action : String
  giveUpAction : Option String
  target : FollowOnTarget
  dueAt : Expr MoveSlot .int
  input : List Effect
  answeredOutside : Bool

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

/-- A leads-to outline: the kernel's own follow-on that a liveness rule leans on, and the actions
that take its fire and its give-up. A liveness rule with no outline gets no questions. -/
structure LeadsToOutline where
  followOn : String
  onFire : String
  onGiveUp : String

/-- The rule kinds S-IR-04 lists, and the step rule of its default.

- `helper` is an agent's helper fact, proved along with the rule.
- `leftHelper` and `rightHelper` are single-record facts about each side of a cross-record rule.
- A step rule is checked on every move. `holds` reads a record before and after a move on it.
  `ofNewRecord` reads the record a first move makes, which has no before: S-IR-04's "records before
  the move" hold no row for it, as `rule_checks.rs` runs it. `.literal true` is how a rule says it asks
  nothing of a new record, which is written in the rule and asked of the rule's author. -/
inductive Rule where
  | singleRecord (recordType : String) (holds helper : Expr OneRecord .bool)
  | crossRecord (leftType rightType : String) (holds : Expr TwoRecords .bool)
      (leftHelper rightHelper : Expr OneRecord .bool)
  | stepRule (recordType : String) (holds : Expr BeforeAndAfter .bool)
      (ofNewRecord : Expr OneRecord .bool)
  | liveness (recordType : String) (whenever eventually : Expr OneRecord .bool)
      (outline : Option LeadsToOutline)

end Translation
