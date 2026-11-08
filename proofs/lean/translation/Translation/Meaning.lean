import Translation.Ir

/-!
# What an app means: runs, and when a rule holds on them

This is the step over values, as a function Lean can run (decision 51 wants it compared with the
Rust step on sampled moves). Nothing here mentions a logic question.

A run is any sequence of steps from the empty world. Each step is a caller's move, a follow-on
delivered, a follow-on given up, or nothing. Every record type starts with no records and runs
may be of any length with any record ids, so there is no bound on the number of records.

A move is refused here only for its status or its guard. `Translation.lean` lists what else can refuse
one in the real kernel, and what that means for a liveness rule.
-/

namespace Translation

/-- The empty value of each type: what an input or a context holds where nothing was given. -/
def blankValue : (t : ValueType) → t.Value
  | .bool => false
  | .int => 0
  | .text => ""
  | .status => ""
  | .recordId => 0

/-- A row of empty values. A first move starts from its action's `initial` row, not from this. -/
def blankRow : Row := fun field => blankValue field.type

/-- What an expression evaluates to, given a row for each slot it may read. -/
def Expr.eval {Slot : Type} (view : Slot → Row) : {t : ValueType} → Expr Slot t → t.Value
  | _, .literal value => value
  | _, .read slot field => view slot field
  | _, .equal a b => decide (a.eval view = b.eval view)
  | _, .lessThan a b => decide ((a.eval view : Int) < b.eval view)
  | _, .atMost a b => decide ((a.eval view : Int) ≤ b.eval view)
  | _, .plus a b => (a.eval view : Int) + b.eval view
  | _, .minus a b => (a.eval view : Int) - b.eval view
  | _, .and a b => (a.eval view : Bool) && b.eval view
  | _, .or a b => (a.eval view : Bool) || b.eval view
  | _, .not a => !(a.eval view : Bool)
  | _, .ifThenElse condition a b =>
    if (condition.eval view : Bool) then a.eval view else b.eval view

/-- What a guard or an effect sees. -/
def moveView (record input context : Row) : MoveSlot → Row
  | .record => record
  | .input => input
  | .context => context

/-- What a single-record rule sees. -/
def oneRecordView (record : Row) : OneRecord → Row
  | .record => record

/-- What a cross-record rule sees. -/
def twoRecordsView (left right : Row) : TwoRecords → Row
  | .left => left
  | .right => right

/-- What a step rule sees. -/
def beforeAndAfterView (before after : Row) : BeforeAndAfter → Row
  | .before => before
  | .after => after

/-- The effect a list of effects has on one field, if any. A loader refuses two effects on one
field, so which of two would win does not matter. -/
def effectOn : List Effect → (field : Field) → Option (Expr MoveSlot field.type)
  | [], _ => none
  | effect :: rest, field =>
    if same : effect.field = field then some (same ▸ effect.value) else effectOn rest field

/-- A row with effects applied. Every effect reads `view`, the records as they were before the
move, and never what another effect wrote (S-IR-04). -/
def applyEffects (effects : List Effect) (view : MoveSlot → Row) (base : Row) : Row :=
  fun field =>
    match effectOn effects field with
    | some value => value.eval view
    | none => base field

/-- A follow-on waiting in a commit: its values are fixed when the commit that armed it runs. -/
structure Queued where
  name : String
  action : String
  giveUpAction : Option String
  target : Nat
  dueAt : Int
  input : Row
  answeredOutside : Bool

/-- Everything a run has built: one table of rows per record type, and the follow-ons waiting. -/
structure World where
  records : String → Nat → Option Row
  pending : List Queued

/-- No records and nothing waiting. -/
def World.empty : World := ⟨fun _ _ => none, []⟩

/-- One step of a run. The kernel, a caller or nothing at all may take it. -/
inductive Step where
  | idle
  | call (action : String) (target : Nat) (input context : Row)
  | deliver (position : Nat) (answer context : Row)
  | giveUp (position : Nat) (answer context : Row)

/-- A move about to be decided. -/
structure Attempt where
  action : Action
  target : Nat
  input : Row
  context : Row

def App.actionNamed (app : App) (name : String) : Option Action :=
  app.actions.find? (·.name == name)

/-- The row a move starts from, if its action may start on what is stored. -/
def startingRow (action : Action) (stored : Option Row) : Option Row :=
  match action.start, stored with
  | .firstMove initial, none => some initial
  | .fromStatuses statuses, some row =>
    if statuses.contains (row statusField) then some row else none
  | _, _ => none

/-- What the move sees if it is allowed: it starts and its guard passes. Otherwise it is refused. -/
def allowedView (world : World) (move : Attempt) : Option (MoveSlot → Row) :=
  match startingRow move.action (world.records move.action.recordType move.target) with
  | none => none
  | some before =>
    let view := moveView before move.input move.context
    if move.action.guard.eval view then some view else none

/-- The value of one follow-on in the commit that arms it. -/
def arm (view : MoveSlot → Row) (ownId : Nat) (followOn : FollowOn) : Queued where
  name := followOn.name
  action := followOn.action
  giveUpAction := followOn.giveUpAction
  target :=
    match followOn.target with
    | .ownRecord => ownId
    | .recordAt id => id.eval view
  dueAt := followOn.dueAt.eval view
  input := applyEffects followOn.input view blankRow
  answeredOutside := followOn.answeredOutside

/-- One table with one row replaced. -/
def putRow (records : String → Nat → Option Row) (recordType : String) (id : Nat) (row : Row) :
    String → Nat → Option Row :=
  fun otherType otherId =>
    if otherType = recordType ∧ otherId = id then some row else records otherType otherId

/-- Decide a move and commit it. A refused move leaves the world as it was (S-COMMIT-02). -/
def tryMove (world : World) (move : Attempt) : World :=
  match allowedView world move with
  | none => world
  | some view =>
    { records := putRow world.records move.action.recordType move.target
        (applyEffects move.action.effects view (view .record))
      pending := world.pending ++ move.action.followOns.map (arm view move.target) }

/-- Is a follow-on due, by the context's time? -/
def isDue (queued : Queued) (context : Row) : Bool :=
  decide (queued.dueAt ≤ context nowField)

/-- The world with a step's follow-on taken off the queue. A delivered follow-on and a given-up
follow-on are both over, whether or not the move they lead to is refused. -/
def takeFollowOn (world : World) : Step → World
  | .deliver position _ context =>
    match world.pending[position]? with
    | some queued =>
      if isDue queued context then { world with pending := world.pending.eraseIdx position }
      else world
    | none => world
  | .giveUp position _ _ => { world with pending := world.pending.eraseIdx position }
  | _ => world

/-- The move a step tries, if it leads to one. Every kind of step leads to a move on the same
footing: a follow-on is a separate later move, with no special treatment (S-WORK-12). -/
def attemptOf (app : App) (world : World) : Step → Option Attempt
  | .idle => none
  | .call name target input context =>
    match app.actionNamed name with
    | some action => some ⟨action, target, input, context⟩
    | none => none
  | .deliver position answer context =>
    match world.pending[position]? with
    | some queued =>
      if isDue queued context then
        match app.actionNamed queued.action with
        | some action =>
          some ⟨action, queued.target, if queued.answeredOutside then answer else queued.input,
            context⟩
        | none => none
      else none
    | none => none
  | .giveUp position answer context =>
    match world.pending[position]? with
    | some queued =>
      match queued.giveUpAction with
      | some name =>
        match app.actionNamed name with
        | some action => some ⟨action, queued.target, answer, context⟩
        | none => none
      | none => none
    | none => none

/-- One step over values. -/
def step (app : App) (world : World) (next : Step) : World :=
  let afterTaking := takeFollowOn world next
  match attemptOf app world next with
  | some move => tryMove afterTaking move
  | none => afterTaking

/-- The world after the first `n` steps of a run. A finite run is one that idles from some point
on, so "every run" below means every finite run too. -/
def worldAt (app : App) (run : Nat → Step) : Nat → World
  | 0 => World.empty
  | n + 1 => step app (worldAt app run n) (run n)

/-- The step at `position` ends this follow-on: it is delivered once due, or given up. -/
def Ends (world : World) (next : Step) (queued : Queued) : Prop :=
  match next with
  | .deliver position _ context => world.pending[position]? = some queued ∧ isDue queued context = true
  | .giveUp position _ _ => world.pending[position]? = some queued
  | _ => False

/-- Everything queued ends, by being delivered or by being given up. It says nothing about what a
person or an agent does.

This is what a liveness rule assumes here, and it is stronger than the one fairness predicate that
landed, `run_is_fair` in `crates/temper-step/src/explore.rs`. That one owes no row that is held and no
row behind a held one, since a release is a person's move. No row is ever held here, and this asks
every row to end. A run the explorer calls fair because a row waits for a release is outside this
predicate, so a liveness proof here says nothing about it. `Translation.lean` says what that leaves. -/
def EverythingQueuedEnds (app : App) (run : Nat → Step) : Prop :=
  ∀ n queued, queued ∈ (worldAt app run n).pending →
    ∃ m, n ≤ m ∧ Ends (worldAt app run m) (run m) queued

/-- What a step rule says of one committed move: `stored` is what the move's record held before it,
and `after` what the move leaves. -/
def stepRuleSays (holds : Expr BeforeAndAfter .bool) (ofNewRecord : Expr OneRecord .bool) :
    Option Row → Row → Bool
  | some before, after => holds.eval (beforeAndAfterView before after)
  | none, after => ofNewRecord.eval (oneRecordView after)

/-- What each rule kind claims. Rules hold on every run, for any number of records. A liveness
rule is about every run on which everything queued ends. -/
def Rule.HoldsOnEveryRun (app : App) : Rule → Prop
  | .singleRecord recordType holds _ =>
    ∀ run n id row, (worldAt app run n).records recordType id = some row →
      holds.eval (oneRecordView row) = true
  | .crossRecord leftType rightType holds _ _ =>
    ∀ run n leftId rightId left right,
      (worldAt app run n).records leftType leftId = some left →
      (worldAt app run n).records rightType rightId = some right →
      ¬(leftType = rightType ∧ leftId = rightId) →
      holds.eval (twoRecordsView left right) = true
  | .stepRule recordType holds ofNewRecord =>
    ∀ run n move view,
      attemptOf app (worldAt app run n) (run n) = some move →
      move.action.recordType = recordType →
      allowedView (takeFollowOn (worldAt app run n) (run n)) move = some view →
      stepRuleSays holds ofNewRecord ((worldAt app run n).records recordType move.target)
        (applyEffects move.action.effects view (view .record)) = true
  | .liveness recordType whenever eventually _ =>
    ∀ run, EverythingQueuedEnds app run → ∀ n id row,
      (worldAt app run n).records recordType id = some row →
      whenever.eval (oneRecordView row) = true →
      ∃ m, n ≤ m ∧ ∃ later, (worldAt app run m).records recordType id = some later ∧
        eventually.eval (oneRecordView later) = true

end Translation
