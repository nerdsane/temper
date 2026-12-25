// One group with one over-budget action (bulk: 15 switches read in its guard -> 32,768 assignments, past the 15,000
// budget) beside two small actions (open, close). The search stops on bulk while still showing open and close enabled,
// and a run a solver plans, replayed through the step, shows bulk enabled too. For checks/85-vacuity-bound.
module gate_record {
  import temper.* from "./temper"

  type GateId = Id
  type Phase = Open | Closed
  type Row = { phase: Phase, level: int, s1: bool, s2: bool, s3: bool, s4: bool, s5: bool, s6: bool, s7: bool, s8: bool, s9: bool, s10: bool, s11: bool, s12: bool, s13: bool, s14: bool, s15: bool }
  type Msg = NoMsgs
  type Ask = NoAsks
  type OpenIn = { level: int }
  type BulkIn = { s1: bool, s2: bool, s3: bool, s4: bool, s5: bool, s6: bool, s7: bool, s8: bool, s9: bool, s10: bool, s11: bool, s12: bool, s13: bool, s14: bool, s15: bool }

  pure val record: RecordDecl = { name: "Gate", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "open", from: FirstMove },
    { name: "bulk", from: Statuses([Open]) },
    { name: "close", from: Statuses([Open]) },
  ]

  pure def open_guard(i: OpenIn, c: Ctx): bool = require(i.level >= 0, "A gate opens at zero or more.")
  pure def open_apply(i: OpenIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Open, level: i.level, s1: false, s2: false, s3: false, s4: false, s5: false, s6: false, s7: false, s8: false, s9: false, s10: false, s11: false, s12: false, s13: false, s14: false, s15: false }, follow: [] }
  pure def bulk_guard(t: Row, i: BulkIn, c: Ctx): bool = require(i.s1 or i.s2 or i.s3 or i.s4 or i.s5 or i.s6 or i.s7 or i.s8 or i.s9 or i.s10 or i.s11 or i.s12 or i.s13 or i.s14 or i.s15, "At least one switch is on.")
  pure def bulk_apply(t: Row, i: BulkIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, s1: i.s1, s2: i.s2, s3: i.s3, s4: i.s4, s5: i.s5, s6: i.s6, s7: i.s7, s8: i.s8, s9: i.s9, s10: i.s10, s11: i.s11, s12: i.s12, s13: i.s13, s14: i.s14, s15: i.s15 }, follow: [] }
  pure def close_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Closed }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module gate {
  import temper.* from "./temper"
  import gate_record as gate_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Gate", moves: ["open", "bulk", "close"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
