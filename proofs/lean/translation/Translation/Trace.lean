import Translation.Meaning

/-!
# What the checks' comparison prints

`checks/49-lean-meaning` (decision 51) sends sampled moves through `Meaning` and through the Rust step, and
compares what each side prints. A generated file gives this the app and the steps, and this prints what
`Meaning` makes of them. Nothing here decides anything and no proof reads it.
-/

namespace Translation.Trace

/-- One field of a row, with its value. -/
structure Given where
  field : Field
  value : field.type.Value

/-- A row with these values and blanks elsewhere. -/
def rowFrom : List Given → Row
  | [] => blankRow
  | given :: rest => fun field =>
    if same : given.field = field then same ▸ given.value else rowFrom rest field

/-- The time as a context. -/
def atTime (now : Int) : Row := rowFrom [⟨nowField, now⟩]

def showKeyValue : (k : KeyType) → k.Value → String
  | .bool, value => toString value
  | .int, value => toString value
  | .text, value => value
  | .status, value => value
  | .recordId, value => toString value

def showValue : (t : ValueType) → t.Value → String
  | .bool, value => toString value
  | .int, value => toString value
  | .text, value => value
  | .status, value => value
  | .recordId, value => toString value
  | .set k, xs => "{" ++ ",".intercalate (xs.map (showKeyValue k)) ++ "}"
  | .map k v, entries =>
    "{" ++ ",".intercalate (entries.map fun p => showKeyValue k p.1 ++ "->" ++ showKeyValue v p.2) ++ "}"

def showRow (fields : List Field) (row : Row) : String :=
  " ".intercalate (fields.map fun field => field.name ++ "=" ++ showValue field.type (row field))

def showName : Option String → String
  | some name => name
  | none => "-"

def showPaths (paths : OutcomePaths) : String :=
  "/".intercalate [showName paths.applied, showName paths.failed, showName paths.unknown,
    showName paths.refused]

/-- A call shows the request its commit fixed, and no input: its move gets the answer. -/
def showQueued (inputs : List Field) (queued : Queued) : String :=
  let sender := s!"sender={queued.sender}"
  match queued.kind with
  | .timer fires dueAt => s!"timer fires={fires} due={dueAt} {sender} {showRow inputs queued.input}"
  | .intent action => s!"intent action={action} {sender} {showRow inputs queued.input}"
  | .message action to paths =>
    s!"message action={action} to={to} paths={showPaths paths} {sender} {showRow inputs queued.input}"
  | .call request paths =>
    s!"call request={showValue request.1 request.2} paths={showPaths paths} {sender}"

/-- What a step did: its move applied, its move refused, or no move. -/
def showResult (app : App) (world : World) (next : Step) : String :=
  match attemptOf app world next with
  | none => "none"
  | some move =>
    match allowedView (takeFollowOn world next) move with
    | some _ => "applied"
    | none => "refused"

/-- The line a move that stops prints, as the Rust side prints `Refusal::CouldNotRun` for a guard and
`Refusal::EffectCannotApply` for an effect or a follow-on. The status comes first and then the guard, so a move
refused for either has not reached what would stop later. -/
def showStop (app : App) (world : World) (next : Step) : List String :=
  match attemptOf app world next with
  | none => []
  | some move =>
    match startingRow move.action (world.records move.action.recordType move.target) with
    | none => []
    | some before =>
      let view := moveView before move.input move.context
      if move.action.guard.stops view then
        [s!"could not run {move.action.name}: NegativeMilliseconds"]
      else if move.action.guard.eval view && move.action.stops view then
        [s!"could not run {move.action.name}: an effect"]
      else []

def showWorld (types : List String) (ids : List Nat) (fields inputs : List Field) (world : World) :
    List String :=
  let rows := types.flatMap fun recordType => ids.filterMap fun id =>
    (world.records recordType id).map fun row => s!" {recordType} {id} {showRow fields row}"
  rows ++ world.pending.map fun queued => " row " ++ showQueued inputs queued

/-- Every line of one sample. -/
def showRun (types : List String) (ids : List Nat) (fields inputs : List Field) (app : App)
    (steps : List Step) : List String :=
  let (_, _, lines) := steps.foldl (init := (0, World.empty, ([] : List String)))
    fun (number, world, lines) next =>
      let after := step app world next
      let stepLine := s!"step {number} {showResult app world next}"
      (number + 1, after, lines ++ showStop app world next ++ stepLine :: showWorld types ids fields inputs after)
  lines

end Translation.Trace
