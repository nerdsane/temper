// A lamp whose first move is enabled only by a level given as an option, at one or more, and a kind from a set of two:
// the explorer's values for that move's inputs must hold the option's payload compared with and the set's members, or
// its search finishes its bounds with the move never enabled and calls a live lamp dead. Every move of it is live, and
// admission takes it past the vacuity checks. For checks/85-vacuity-and-seeds.
module lamp_record {
  import temper.* from "./temper"

  type LampId = Id
  type Phase = Off | On
  type Row = { phase: Phase, level: int, kind: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type FitIn = { level: Opt[int], kind: str }
  type DimIn = { level: int }

  pure val record: RecordDecl = { name: "Lamp", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "fit", from: FirstMove },
    { name: "switch_on", from: Statuses([Off]) },
    { name: "dim", from: Statuses([On]) },
    { name: "switch_off", from: Statuses([On]) },
  ]

  pure val KINDS: Set[str] = Set("desk", "floor")
  pure def fit_guard(i: FitIn, c: Ctx): bool = require(or_else(i.level, 0) >= 1 and KINDS.contains(i.kind), "A lamp starts at a level of one or more, and is a desk or a floor lamp.")
  pure def fit_apply(i: FitIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Off, level: or_else(i.level, 1), kind: i.kind }, follow: [] }
  pure def switch_on_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def switch_on_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: On }, follow: [] }
  pure def dim_guard(t: Row, i: DimIn, c: Ctx): bool = require(i.level >= 0 and i.level <= 10, "A lamp dims to a level from zero to ten.")
  pure def dim_apply(t: Row, i: DimIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, level: i.level }, follow: [] }
  pure def switch_off_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def switch_off_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Off }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module lamp {
  import temper.* from "./temper"
  import lamp_record as lamp_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Lamp", moves: ["fit", "switch_on", "dim", "switch_off"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
