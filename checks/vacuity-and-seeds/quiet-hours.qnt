// A gate that may be aimed at a runway and told the time of day, each move with fourteen switches beside, and whose
// rule says that runway 7 is held in the quiet hours, from 12:00 to 19:00 (43,200 to 68,400 seconds into the day).
// Nothing holds it: aiming at 7, then telling a time in those hours, breaks the rule. Each move is 49,152 assignments
// as a request, past one action's budget, so the first search stops before any state; no guard compares the runway or
// the time, so a search narrowed to the budget tries one value of each; and the solver's proposals for one move, on rows
// the other moves reach, never see both set. Only the rule names 7 and the hours. Admission refuses it, naming the rule,
// on a run that aims at 7 and then tells a time in the hours: the solver plans that run backward from the move that
// breaks the rule, and it replays through the whole app's step (t-v2-missing-guard-bmc). main 80580db36 admits it,
// the rule runtime-enforced. For checks/85-vacuity-and-seeds.
module gate_record {
  import temper.* from "./temper"

  type GateId = Id
  type GateStatus = Open | Closed
  type Row = { status: GateStatus, runway: int, clock: int, held: bool, tuned: bool }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AimIn = { runway: int, s1: bool, s2: bool, s3: bool, s4: bool, s5: bool, s6: bool, s7: bool, s8: bool, s9: bool, s10: bool, s11: bool, s12: bool, s13: bool, s14: bool }
  type TellIn = { clock: int, s1: bool, s2: bool, s3: bool, s4: bool, s5: bool, s6: bool, s7: bool, s8: bool, s9: bool, s10: bool, s11: bool, s12: bool, s13: bool, s14: bool }

  pure val record: RecordDecl = { name: "Gate", status: "status" }
  pure val moves: List[MoveDecl[GateStatus]] = [
    { name: "open_gate", from: FirstMove },
    { name: "aim", from: Statuses([Open]) },
    { name: "tell", from: Statuses([Open]) },
    { name: "close_gate", from: Statuses([Open]) },
  ]

  pure def open_gate_guard(i: NoInput, c: Ctx): bool = true
  pure def open_gate_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open, runway: 0, clock: 0, held: false, tuned: false }, follow: [] }
  pure def aim_guard(t: Row, i: AimIn, c: Ctx): bool = true
  pure def aim_apply(t: Row, i: AimIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, runway: i.runway, tuned: i.s1 or i.s2 or i.s3 or i.s4 or i.s5 or i.s6 or i.s7 or i.s8 or i.s9 or i.s10 or i.s11 or i.s12 or i.s13 or i.s14 }, follow: [] }
  pure def tell_guard(t: Row, i: TellIn, c: Ctx): bool = true
  pure def tell_apply(t: Row, i: TellIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, clock: i.clock, tuned: i.s1 or i.s2 or i.s3 or i.s4 or i.s5 or i.s6 or i.s7 or i.s8 or i.s9 or i.s10 or i.s11 or i.s12 or i.s13 or i.s14 }, follow: [] }
  pure def close_gate_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_gate_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Closed }, follow: [] }

  val quiet_hours_hold_runway_7: bool = rule(every(gate_record_rows, gate => (gate.runway == 7 and gate.clock >= 43200 and gate.clock < 68400) implies gate.held), "Runway 7 is held in the quiet hours.")
  // temper:generated begin
  // temper:generated end
}

module quiet_hours {
  import temper.* from "./temper"
  import gate_record as gate_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Gate", moves: ["open_gate", "aim", "tell", "close_gate"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
