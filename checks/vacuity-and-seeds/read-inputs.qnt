// A lamp like many-inputs.qnt whose first move's guard reads every one of its fourteen switches, so the explorer has 16,384
// assignments of that move's inputs to try, past the 15,000 a search may: its search stops at its budget before it reaches
// any state, and shows nothing dead. Admission takes it past the vacuity checks, its basis saying the vacuity of each move
// was not shown (decision 153). For checks/85-vacuity-and-seeds.
module lamp_record {
  import temper.* from "./temper"

  type LampId = Id
  type Phase = Off | On
  type Row = { phase: Phase, level: int, s1: bool, s2: bool, s3: bool, s4: bool, s5: bool, s6: bool, s7: bool, s8: bool, s9: bool, s10: bool, s11: bool, s12: bool, s13: bool, s14: bool }
  type Msg = NoMsgs
  type Ask = NoAsks
  type FitIn = { level: int, s1: bool, s2: bool, s3: bool, s4: bool, s5: bool, s6: bool, s7: bool, s8: bool, s9: bool, s10: bool, s11: bool, s12: bool, s13: bool, s14: bool }
  type DimIn = { level: int }

  pure val record: RecordDecl = { name: "Lamp", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "fit", from: FirstMove },
    { name: "switch_on", from: Statuses([Off]) },
    { name: "dim", from: Statuses([On]) },
    { name: "switch_off", from: Statuses([On]) },
  ]

  pure def fit_guard(i: FitIn, c: Ctx): bool = require(i.level >= 0 or i.s1 or i.s2 or i.s3 or i.s4 or i.s5 or i.s6 or i.s7 or i.s8 or i.s9 or i.s10 or i.s11 or i.s12 or i.s13 or i.s14, "A lamp starts at a level of zero or more, or with a switch on.")
  pure def fit_apply(i: FitIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Off, level: i.level, s1: i.s1, s2: i.s2, s3: i.s3, s4: i.s4, s5: i.s5, s6: i.s6, s7: i.s7, s8: i.s8, s9: i.s9, s10: i.s10, s11: i.s11, s12: i.s12, s13: i.s13, s14: i.s14 }, follow: [] }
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
