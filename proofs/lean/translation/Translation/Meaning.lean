import Translation.Ir

/-!
# What an app means: runs, and when a rule holds on them

This is the step over values, as a function Lean can run (decision 51 wants it compared with the
Rust step on sampled moves). Nothing here mentions a logic question.

A run is any sequence of steps from the empty world. Each step is a caller's move, a follow-on
delivered, a follow-on ending in another outcome, or nothing. Every record type starts with no records and
runs may be of any length with any record ids, so there is no bound on the number of records.

A move is refused here for its status, for its guard, or because evaluating it stops on a count of
milliseconds below zero. `Translation.lean` lists what else can refuse one in the Rust kernel, and what that
means for a liveness rule.
-/

namespace Translation

/-- The empty value of each type: what an input or a context holds where nothing was given. -/
def blankValue : (t : ValueType) → t.Value
  | .bool => false
  | .int => 0
  | .text => ""
  | .status => ""
  | .recordId => 0
  | .set _ => []
  | .map _ _ => []

/-- A row of empty values. A first move starts from its action's `initial` row, not from this. -/
def blankRow : Row := fun field => blankValue field.type

/-- What an expression evaluates to, given a row for each slot it may read. -/
def Expr.eval {Slot : Type} [bctx : BoundCtx] (view : Slot → Row) : {t : ValueType} → Expr Slot t → t.Value
  | _, .literal value => value
  | _, .read slot field => view slot field
  | _, .equal a b => ValueType.equiv _ (a.eval view) (b.eval view)
  | _, .lessThan a b => decide ((a.eval view : Int) < b.eval view)
  | _, .atMost a b => decide ((a.eval view : Int) ≤ b.eval view)
  | _, .plus a b => (a.eval view : Int) + b.eval view
  | _, .minus a b => (a.eval view : Int) - b.eval view
  | _, .minusCount a b => (a.eval view : Int) - b.eval view
  | _, .and a b => (a.eval view : Bool) && b.eval view
  | _, .or a b => (a.eval view : Bool) || b.eval view
  | _, .not a => !(a.eval view : Bool)
  | _, .ifThenElse condition a b =>
    if (condition.eval view : Bool) then a.eval view else b.eval view
  | _, .times a b => (a.eval view : Int) * b.eval view
  | _, .bound name k => KeyType.toValue (bctx.env name k)
  | _, .emptySet _ => []
  | _, .setContains (k := k) s x =>
    letI := keyHasDecidableEq k
    (s.eval view).contains (KeyType.ofValue (x.eval view))
  | _, .setInsert s x => KeyType.ofValue (x.eval view) :: s.eval view
  | _, .setRemove (k := k) s x =>
    let target : k.Value := KeyType.ofValue (x.eval view)
    (s.eval view).filter fun (e : k.Value) => !@decide (e = target) (keyHasDecidableEq k e target)
  | _, .setFilter (k := k) s name pred =>
    (s.eval view).filter fun x => @Expr.eval _ ⟨bctx.env.set name k x⟩ view _ pred
  | _, .emptyMap _ _ => []
  | _, .mapGet (k := k) (v := v) m x =>
    letI := keyHasDecidableEq k
    KeyType.toValue (((m.eval view).lookup (KeyType.ofValue (x.eval view))).getD (blankKeyValue v))
  | _, .mapPut m x val =>
    (KeyType.ofValue (x.eval view), KeyType.ofValue (val.eval view)) :: m.eval view
  | _, .forAll (k := k) s name body =>
    (s.eval view).all fun x => @Expr.eval _ ⟨bctx.env.set name k x⟩ view _ body
  | _, .exists_ (k := k) s name body =>
    (s.eval view).any fun x => @Expr.eval _ ⟨bctx.env.set name k x⟩ view _ body

/-- Does evaluating this expression stop? It does on a count of milliseconds below zero, as
`StepError::NegativeMilliseconds` does, and the move is then refused (`Refusal::CouldNotRun` for a guard and
`Refusal::EffectCannotApply` for the rest). Only what Rust runs can stop: `and` and `or` skip what their
first side settles, and `if` runs only the branch it picks. -/
def Expr.stops {Slot : Type} [bctx : BoundCtx] (view : Slot → Row) : {t : ValueType} → Expr Slot t → Bool
  | _, .literal _ => false
  | _, .read _ _ => false
  | _, .equal a b => a.stops view || b.stops view
  | _, .lessThan a b => a.stops view || b.stops view
  | _, .atMost a b => a.stops view || b.stops view
  | _, .plus a b => a.stops view || b.stops view
  | _, .minus a b => a.stops view || b.stops view
  | _, .minusCount a b =>
    a.stops view || b.stops view || decide ((a.eval view : Int) - b.eval view < 0)
  | _, .and a b => a.stops view || ((a.eval view : Bool) && b.stops view)
  | _, .or a b => a.stops view || (!(a.eval view : Bool) && b.stops view)
  | _, .not a => a.stops view
  | _, .ifThenElse condition a b =>
    condition.stops view ||
      if (condition.eval view : Bool) then a.stops view else b.stops view
  | _, .times a b => a.stops view || b.stops view
  | _, .bound _ _ => false
  | _, .emptySet _ => false
  | _, .setContains s x => s.stops view || x.stops view
  | _, .setInsert s x => s.stops view || x.stops view
  | _, .setRemove s x => s.stops view || x.stops view
  | _, .setFilter (k := k) s name pred =>
    s.stops view || (s.eval view).any fun x => @Expr.stops _ ⟨bctx.env.set name k x⟩ view _ pred
  | _, .emptyMap _ _ => false
  | _, .mapGet m x => m.stops view || x.stops view
  | _, .mapPut m x val => m.stops view || x.stops view || val.stops view
  | _, .forAll (k := k) s name body =>
    s.stops view || (s.eval view).any fun x => @Expr.stops _ ⟨bctx.env.set name k x⟩ view _ body
  | _, .exists_ (k := k) s name body =>
    s.stops view || (s.eval view).any fun x => @Expr.stops _ ⟨bctx.env.set name k x⟩ view _ body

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

/-- Does evaluating any of these effects stop? -/
def effectsStop (effects : List Effect) (view : MoveSlot → Row) : Bool :=
  effects.any fun effect => effect.value.stops view

/-- Does fixing this follow-on's values stop? `after` is the record as the move leaves it, which a timer's
wait reads (`arm`). -/
def FollowOn.stops (followOn : FollowOn) (view : MoveSlot → Row) (after : Row) : Bool :=
  effectsStop followOn.input view ||
    match followOn.kind with
    | .timer _ wait => wait.stops (moveView after (view .input) (view .context))
    | .intent _ => false
    | .message _ to _ => to.stops view
    | .call request _ => request.2.stops view

/-- Does anything this move evaluates stop: its guard, an effect, or a follow-on's values? -/
def Action.stops (action : Action) (view : MoveSlot → Row) : Bool :=
  action.guard.stops view || effectsStop action.effects view ||
    action.followOns.any fun followOn =>
      followOn.stops view (applyEffects action.effects view (view .record))

/-- Does a move that may start here go through? Its guard passes, and nothing it evaluates stops. -/
def Action.goesThrough (action : Action) (view : MoveSlot → Row) : Bool :=
  action.guard.eval view && !action.stops view

/-- A follow-on waiting in a commit: its values are fixed when the commit that armed it runs, a timer's
`wait` here holding its due time, a message's `to` the record it goes to and a call's request what it sends.
`senderType` and `sender` are the record whose commit armed it. -/
structure Queued where
  name : String
  kind : FollowOnKind Int Nat RequestValue
  senderType : String
  sender : Nat
  input : Row

/-- Everything a run has built: one table of rows per record type, and the follow-ons waiting. -/
structure World where
  records : String → Nat → Option Row
  pending : List Queued

/-- No records and nothing waiting. -/
def World.empty : World := ⟨fun _ _ => none, []⟩

/-- How a follow-on ends when it is not delivered: the three outcomes `OutcomePaths` has besides `applied`. -/
inductive Outcome where
  | failed
  | unknown
  | refused

/-- One step of a run. The kernel, a caller or nothing at all may take it. `giveUp` ends a follow-on with
one of the outcomes that is not its delivery: a timer's give-up (S-WORK-03), a message past its bound or
refused for what the model does not read (S-WORK-05, S-WORK-09), a call that failed (S-WORK-07). -/
inductive Step where
  | idle
  | call (action : String) (target : Nat) (input context : Row)
  | deliver (position : Nat) (answer context : Row)
  | giveUp (position : Nat) (outcome : Outcome) (answer context : Row)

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

/-- What the move sees if it is allowed: it starts and it goes through. Otherwise it is refused. -/
def allowedView (world : World) (move : Attempt) : Option (MoveSlot → Row) :=
  match startingRow move.action (world.records move.action.recordType move.target) with
  | none => none
  | some before =>
    let view := moveView before move.input move.context
    if move.action.goesThrough view then some view else none

/-- A follow-on's values in the commit that arms it. A guard, an effect and a follow-on's input read the
records as they were before the move. A timer's wait is the one thing read later, on `after`, the record as
the move leaves it, since a first move arms a timer on a record that did not exist before it. -/
def arm (view : MoveSlot → Row) (after : Row) (ownType : String) (ownId : Nat) (followOn : FollowOn) : Queued where
  name := followOn.name
  kind :=
    match followOn.kind with
    | .timer fires wait =>
      .timer fires (view .context nowField + wait.eval (moveView after (view .input) (view .context)))
    | .intent action => .intent action
    | .message action to paths => .message action (to.eval view) paths
    | .call request paths => .call ⟨request.1, request.2.eval view⟩ paths
  senderType := ownType
  sender := ownId
  input := applyEffects followOn.input view blankRow

/-- The rows a move's commit arms, in the order its action declares them. -/
def armedBy (move : Attempt) (view : MoveSlot → Row) : List Queued :=
  move.action.followOns.map
    (arm view (applyEffects move.action.effects view (view .record)) move.action.recordType move.target)

/-- Is this follow-on a timer? -/
def FollowOnKind.isTimer {Wait To Request : Type} : FollowOnKind Wait To Request → Bool
  | .timer _ _ => true
  | _ => false

/-- This new arming replaces that row: both are of one timer, on one record. Nothing but a timer is replaced. -/
def Queued.replaces (armed queued : Queued) : Bool :=
  armed.kind.isTimer && queued.kind.isTimer && armed.name == queued.name &&
    armed.senderType == queued.senderType && armed.sender == queued.sender

/-- One row joins the queue. A record holds one arming per timer (`LogSoFar::timers` and `follow_timers` in
`temper-kernel`), so a timer armed again leaves no row of its last arming, which then never fires (S-WORK-02).
A later one of a move's own follow-ons replaces an earlier one the same way. -/
def enqueue (pending : List Queued) (armed : Queued) : List Queued :=
  pending.filter (fun queued => !armed.replaces queued) ++ [armed]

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
      pending := (armedBy move view).foldl enqueue world.pending }

/-- Is a follow-on due, by the context's time? Only a timer waits for one. -/
def isDue (queued : Queued) (context : Row) : Bool :=
  match queued.kind with
  | .timer _ dueAt => decide (dueAt ≤ context nowField)
  | .intent _ | .message _ _ _ | .call _ _ => true

/-- The world with a step's follow-on taken off the queue. A delivered follow-on and a given-up
follow-on are both over, whether or not the move they lead to is refused. -/
def takeFollowOn (world : World) : Step → World
  | .deliver position _ context | .giveUp position _ _ context =>
    match world.pending[position]? with
    | some queued =>
      if isDue queued context then { world with pending := world.pending.eraseIdx position }
      else world
    | none => world
  | _ => world

/-- The path of an outcome. -/
def OutcomePaths.on (paths : OutcomePaths) : Outcome → Option String
  | .failed => paths.failed
  | .unknown => paths.unknown
  | .refused => paths.refused

/-- The action an end other than delivery runs. A timer and an intent declare no paths, so that end writes
no record of the app. -/
def FollowOnKind.pathOn {Wait To Request : Type} : FollowOnKind Wait To Request → Outcome → Option String
  | .timer _ _, _ | .intent _, _ => none
  | .message _ _ paths, outcome | .call _ paths, outcome => paths.on outcome

/-- What a follow-on's delivery runs: the action, the record and the input. An outside answer is what came
back, and a call with no `applied` path moves nothing when it is answered. -/
def Queued.delivery (queued : Queued) (answer : Row) : Option (String × Nat × Row) :=
  match queued.kind with
  | .timer fires _ => some (fires, queued.sender, queued.input)
  | .intent action => some (action, queued.sender, queued.input)
  | .message action to _ => some (action, to, queued.input)
  | .call _ paths => paths.applied.map fun action => (action, queued.sender, answer)

/-- The move a step tries, if it leads to one. Every kind of step leads to a move on the same
footing: a follow-on is a separate later move, with no special treatment (S-WORK-12). An end other than
delivery takes the path the sender declares, on the sender's record, whichever record it went to. -/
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
        match queued.delivery answer with
        | some (name, target, input) =>
          match app.actionNamed name with
          | some action => some ⟨action, target, input, context⟩
          | none => none
        | none => none
      else none
    | none => none
  | .giveUp position outcome answer context =>
    match world.pending[position]? with
    | some queued =>
      if isDue queued context then
        match queued.kind.pathOn outcome with
        | some name =>
          match app.actionNamed name with
          | some action => some ⟨action, queued.sender, answer, context⟩
          | none => none
        | none => none
      else none
    | none => none

/-- What a delivered message leaves: its typed outcome returns to the sender as a later move on the
sender's record, by the path declared for it, if any (S-WORK-05). `applied` says whether the receiver took
it. That delivery itself returns nothing, so it is an intent. -/
def returnedOutcome (world : World) (next : Step) (applied : Bool) : List Queued :=
  match next with
  | .deliver position _ _ =>
    match world.pending[position]? with
    | some queued =>
      match queued.kind with
      | .message _ _ paths =>
        match if applied then paths.applied else paths.refused with
        | some path => [⟨queued.name, .intent path, queued.senderType, queued.sender, blankRow⟩]
        | none => []
      | _ => []
    | none => []
  | _ => []

/-- One step over values. -/
def step (app : App) (world : World) (next : Step) : World :=
  let afterTaking := takeFollowOn world next
  match attemptOf app world next with
  | some move =>
    let moved := tryMove afterTaking move
    { moved with
      pending := moved.pending ++
        returnedOutcome world next (allowedView afterTaking move).isSome }
  | none => afterTaking

/-- The world after the first `n` steps of a run. A finite run is one that idles from some point
on, so "every run" below means every finite run too. -/
def worldAt (app : App) (run : Nat → Step) : Nat → World
  | 0 => World.empty
  | n + 1 => step app (worldAt app run n) (run n)

/-- The step at `position` ends this follow-on: it is delivered once due, or ends in another outcome once
due, as a timer's give-up does ("valid like a fire", S-WORK-03). -/
def Ends (world : World) (next : Step) (queued : Queued) : Prop :=
  match next with
  | .deliver position _ context | .giveUp position _ _ context =>
    world.pending[position]? = some queued ∧ isDue queued context = true
  | _ => False

/-- The step commits a move that arms this row's timer again on its record, so the row is over and never
fires (S-WORK-02). -/
def Replaces (app : App) (world : World) (next : Step) (queued : Queued) : Prop :=
  ∃ move view, attemptOf app world next = some move ∧
    allowedView (takeFollowOn world next) move = some view ∧
    ∃ armed ∈ armedBy move view, armed.replaces queued = true

/-- Everything queued ends, by being delivered or in another outcome, unless a later arming of its timer
replaces it first. It says nothing about what a person or an agent does: nothing makes anyone arm a timer again,
and a run on which someone keeps doing it meets this, with no fire ever owed.

This is what a liveness rule assumes here, and it is stronger than the one fairness predicate that
landed, `run_is_fair` in `crates/temper-step/src/explore.rs`. That one owes no row that is held and no
row behind a held one, since a release is a person's move. No row is ever held here, and this asks
every row to end. A run the explorer calls fair because a row waits for a release is outside this
predicate, so a liveness proof here says nothing about it. `Translation.lean` says what that leaves. -/
def EverythingQueuedEnds (app : App) (run : Nat → Step) : Prop :=
  ∀ n queued, queued ∈ (worldAt app run n).pending →
    ∃ m, n ≤ m ∧
      (Ends (worldAt app run m) (run m) queued ∨ Replaces app (worldAt app run m) (run m) queued)

/-- No step of this run is a give-up, so every follow-on on it that ends is delivered. S-VERIFY-03 lets a
liveness proof assume no such thing. A rule that rests on a timer holds only with it, which is
`Rule.HoldsWhileNothingGivesUp`. -/
def NothingGivesUp (run : Nat → Step) : Prop :=
  ∀ n position outcome answer context, run n ≠ .giveUp position outcome answer context

/-- What a liveness rule's expression says of whole tables. -/
def TablesExpr.Holds (records : String → Nat → Option Row) : TablesExpr → Prop
  | .someRecord recordType holds =>
    ∃ id row, records recordType id = some row ∧ holds.eval (oneRecordView row) = true
  | .everyRecord recordType holds =>
    ∀ id row, records recordType id = some row → holds.eval (oneRecordView row) = true

/-- On this run, from any state where `whenever` holds, `eventually` holds at that state or a later one. -/
def LeadsToOn (app : App) (run : Nat → Step) (whenever eventually : TablesExpr) : Prop :=
  ∀ n, whenever.Holds (worldAt app run n).records →
    ∃ m, n ≤ m ∧ eventually.Holds (worldAt app run m).records

/-- What a step rule says of one committed move: `stored` is what the move's record held before it,
and `after` what the move leaves. -/
def stepRuleSays (holds : Expr BeforeAndAfter .bool) (ofNewRecord : Expr OneRecord .bool) :
    Option Row → Row → Bool
  | some before, after => holds.eval (beforeAndAfterView before after)
  | none, after => ofNewRecord.eval (oneRecordView after)

/-- What each rule kind claims. Rules hold on every run, for any number of records. A liveness
rule is about every run on which everything queued ends or is replaced. -/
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
  | .liveness whenever eventually _ =>
    ∀ run, EverythingQueuedEnds app run → LeadsToOn app run whenever eventually

/-- The weaker claim a rule resting on a timer can get: its leads-to on every run on which everything
queued ends and nothing gives up. S-VERIFY-03 says a rule must hold on the give-up's path too, so this is
not `HoldsOnEveryRun`, and no other rule kind has it. -/
def Rule.HoldsWhileNothingGivesUp (app : App) : Rule → Prop
  | .liveness whenever eventually _ =>
    ∀ run, EverythingQueuedEnds app run → NothingGivesUp run → LeadsToOn app run whenever eventually
  | _ => False

end Translation
