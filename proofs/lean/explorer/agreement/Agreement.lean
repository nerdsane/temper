import Explorer

/-!
# What Lean's `explore` says of random systems

`check.sh` runs this over each `agreement/*.systems` file and holds what it prints to `agreement/*.endings`.
`checks/explorer/src/lean_agreement.rs` runs the Rust explorer over the same systems and holds that to the
same file. So this is what ties the model to the Rust, on these systems and nothing more: it's a comparison,
and the proof that the Rust does this search is still Verus's (C-12).

`gen.py` wrote the systems, with seed 7.
-/

open Explorer

namespace Agreement

/-- The size of the Rust's table after `n` states: `StateStore::insert` doubles it when a new state wouldn't
fit under three quarters. -/
def tableAfter : Nat → Nat
  | 0 => 0
  | n + 1 =>
    let table := tableAfter n
    if (n + 1) * 4 > table * 3 then max (table * 2) 1 else table

/-- A store that counts as `StateStore::stored_bytes` does: each state's bytes, 16 for its `Entry`, and 8 for
each `Slot` of the table. Only the states it holds can change that count. -/
def store (State : Type) [BEq State] (stateBytes : Nat) : Store State (List State) where
  empty := []
  insert state seen := state :: seen
  contains seen state := seen.contains state
  bytes seen := seen.length * (stateBytes + 16) + tableAfter seen.length * 8

def showEnding {S : Type} (startOf : S → String) : Ending S Nat → String
  | .foundViolation trail => s!"Broken {startOf trail.start} {trail.run}"
  | .exhausted => "Exhausted"
  | .hitDepthBound => "HitDepthBound"
  | .ranOutOfBudget .bytesPerState => "RanOutOfBytes"
  | .ranOutOfBudget (.states _) => "RanOutOfStates"
  | .checkerDefect .stateNotStored => "Defect StateNotStored"
  | .checkerDefect .noRenamingFits => "Defect NoRenamingFits"
  | .checkerDefect .doesNotReplay => "Defect DoesNotReplay"
  | .checkerDefect .ruleNotBroken => "Defect RuleNotBroken"

def actions : List Nat := [0, 1, 2, 3]

def showReport {S : Type} (startOf : S → String) (report : Report S Nat) (never : List Nat) : String :=
  let line := s!"{showEnding startOf report.ending} depth={report.depthReached} \
    states={report.visited.length} never={never}"
  line.replace ", " ","

/-! ### A system with no records: `P depth maxStates bytesPerState states starts edges bad` -/

/-- One move for each edge. An edge going nowhere in the system is a move the step refuses. -/
def plain (states : Nat) (starts : List Nat) (edges : List (Nat × Nat)) : System Nat Nat where
  initial := starts
  moves state := (List.range edges.length).filter fun edge => (edges[edge]!).1 == state
  step state move := match edges[move]? with
    | some (from_, to) => if from_ == state && to < states then some to else none
    | none => none

/-! ### Three records of one type: `S depth maxStates starts guard bad` -/

/-- The ten ways to hold three values of 0, 1 and 2, whichever record holds which. -/
def ways : List (List Nat) :=
  [[0,0,0],[0,0,1],[0,0,2],[0,1,1],[0,1,2],[0,2,2],[1,1,1],[1,1,2],[1,2,2],[2,2,2]]

def sorted (state : List Nat) : List Nat := state.mergeSort

def holding (state : List Nat) : Nat := ways.idxOf (sorted state)

/-- A move writes one value to one record. The guard reads only how many records hold what, so renaming is
harmless. -/
def records (starts : List (List Nat)) (guard : List Bool) : System (List Nat) Nat where
  initial := starts
  moves _ := List.range 9
  step state move :=
    let slot := move / 3
    let value := move % 3
    if guard[holding state * 9 + state[slot]! * 3 + value]! then some (state.set slot value) else none

/-- A renaming, as the Rust's `forward`. -/
def sends (forward : List Nat) (slot : Nat) : Nat := forward[slot]!

def kit : RenamingKit (List Nat) Nat (List Nat) where
  -- The order the Rust's `renamings` builds them in, the identity first.
  all := [[0,1,2],[0,2,1],[2,0,1],[1,0,2],[1,2,0],[2,1,0]]
  rename forward state := (List.range 3).map fun slot => state[forward.idxOf slot]!
  renameMove forward move := sends forward (move / 3) * 3 + move % 3
  undo forward := (List.range 3).map fun slot => forward.idxOf slot
  andThen first next := first.map (sends next)

/-! ### Reading a system -/

def pairs : List Nat → List (Nat × Nat)
  | a :: b :: rest => (a, b) :: pairs rest
  | _ => []

def triples : List Nat → List (List Nat)
  | a :: b :: c :: rest => [a, b, c] :: triples rest
  | _ => []

/-- The Rust's `NO_BYTES_BUDGET`. -/
def noBytesBudget : Nat := 1 <<< 40

def runLine (line : String) : String :=
  match line.splitOn " " with
  | "P" :: rest =>
    match rest.map String.toNat! with
    | depth :: maxStates :: bytesPerState :: states :: count :: rest =>
      let starts := rest.take count
      let rest := rest.drop count
      let edges := pairs (rest.drop 1 |>.take (2 * rest.headD 0))
      let rest := rest.drop (1 + 2 * rest.headD 0)
      let bad := rest.drop 1 |>.take (rest.headD 0)
      let sys := plain states starts edges
      let bounds : Bounds := ⟨depth, maxStates, .perRule, bytesPerState⟩
      let report := explore sys (store Nat 1) (fun state => bad.contains state) bounds id noRenaming
      showReport (fun state => s!"[{state}]") report (report.neverEnabledExpanded sys (· % 3) actions)
    | _ => "not a system"
  | "S" :: rest =>
    match rest.map String.toNat! with
    | depth :: maxStates :: count :: rest =>
      let starts := triples (rest.take (3 * count))
      let rest := rest.drop (3 * count)
      let guard := (rest.take 90).map (· == 1)
      let bad := rest.drop 90 |>.take 10
      let sys := records starts guard
      let bounds : Bounds := ⟨depth, maxStates, .perRule, noBytesBudget⟩
      let isBad state := bad[holding state]! == 1
      let report := explore sys (store (List Nat) 3) isBad bounds sorted kit
      showReport (fun state => s!"{state}") report (report.neverEnabledExpanded sys (· % 3) actions)
    | _ => "not a system"
  | _ => "not a system"

end Agreement

def main (args : List String) : IO Unit := do
  for line in ← IO.FS.lines args[0]! do
    IO.println (Agreement.runLine line)
