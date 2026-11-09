// A lamp with a rule no move can affect (L2-160): it reads only the maker, which the first move sets to "" and no move
// changes, so it holds whatever the moves do. Admission refuses it at the vacuity checks as vacuous. For
// checks/85-vacuity-and-seeds.
module lamp_record {
  import temper.* from "./temper"

  type LampId = Id
  type Phase = Off | On
  type Row = { phase: Phase, level: int, maker: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type FitIn = { level: int }
  type DimIn = { level: int }

  pure val record: RecordDecl = { name: "Lamp", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "fit", from: FirstMove },
    { name: "switch_on", from: Statuses([Off]) },
    { name: "dim", from: Statuses([On]) },
    { name: "switch_off", from: Statuses([On]) },
  ]

  pure def fit_guard(i: FitIn, c: Ctx): bool = require(i.level >= 0, "A lamp starts at a level of zero or more.")
  pure def fit_apply(i: FitIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Off, level: i.level, maker: "" }, follow: [] }
  pure def switch_on_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def switch_on_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: On }, follow: [] }
  pure def dim_guard(t: Row, i: DimIn, c: Ctx): bool = require(i.level >= 0 and i.level <= 10, "A lamp dims to a level from zero to ten.")
  pure def dim_apply(t: Row, i: DimIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, level: i.level }, follow: [] }
  pure def switch_off_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def switch_off_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Off }, follow: [] }

  val maker_stays_blank: bool = rule(every(lamp_record_rows, lamp => lamp.maker == ""), "A lamp's maker stays blank.")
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
