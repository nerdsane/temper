// A dial whose set move takes twelve switches its guard reads, 4,096 assignments, within the 15,000 states a search may
// try, and whose timer is armed only five moves in: the steady-input walk (steady::starts_of) meets its bound of states
// a level before it would find the timer, a level whose thousands of states each offer thousands of moves. Admitted, in
// seconds: a walk that steps each move of that level after its bound held 20 GB for v2-control's bundle (37473f88) and
// for this dial passed 8 GB in 105 s. For checks/85-vacuity-and-seeds. It says nothing of any dial.
module dial_record {
  import temper.* from "./temper"

  type DialId = Id
  type Phase = Open | Sealed | Closed | Ticking
  type Row = { phase: Phase, sealed: bool, s1: bool, s2: bool, s3: bool, s4: bool, s5: bool, s6: bool, s7: bool, s8: bool, s9: bool, s10: bool, s11: bool, s12: bool }
  type Msg = NoMsgs
  type Ask = NoAsks
  type SetIn = { s1: bool, s2: bool, s3: bool, s4: bool, s5: bool, s6: bool, s7: bool, s8: bool, s9: bool, s10: bool, s11: bool, s12: bool }

  pure val record: RecordDecl = { name: "Dial", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "open", from: FirstMove },
    { name: "set", from: Statuses([Open]) },
    { name: "seal", from: Statuses([Open]) },
    { name: "close", from: Statuses([Sealed]) },
    { name: "start", from: Statuses([Closed]) },
    { name: "tick", from: Statuses([Ticking]) },
  ]
  pure val timers: List[TimerDecl] = [
    { name: "every_minute", fires: "tick", when: WaitFor(seconds(60)) },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Open, sealed: false, s1: false, s2: false, s3: false, s4: false, s5: false, s6: false, s7: false, s8: false, s9: false, s10: false, s11: false, s12: false },
    follow: [],
  }
  pure def set_guard(t: Row, i: SetIn, c: Ctx): bool = require(i.s1 or i.s2 or i.s3 or i.s4 or i.s5 or i.s6 or i.s7 or i.s8 or i.s9 or i.s10 or i.s11 or i.s12 or not(t.s1), "A dial is set with a switch on, or while its first is off.")
  pure def set_apply(t: Row, i: SetIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, s1: i.s1, s2: i.s2, s3: i.s3, s4: i.s4, s5: i.s5, s6: i.s6, s7: i.s7, s8: i.s8, s9: i.s9, s10: i.s10, s11: i.s11, s12: i.s12 }, follow: [] }
  pure def seal_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def seal_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Sealed, sealed: true }, follow: [] }
  pure def close_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Closed }, follow: [] }
  pure def start_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def start_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, phase: Ticking },
    follow: [ArmTimer({ timer: "every_minute", input: DoTick(Nothing) })],
  }
  pure def tick_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "Only its timer ticks a dial.")
  pure def tick_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [ArmTimer({ timer: "every_minute", input: DoTick(Nothing) })],
  }

  val closed_dials_are_sealed: bool =
    rule(every(dial_record_rows, dial => dial.phase == Closed implies dial.sealed), "A closed dial was sealed.")
  // temper:generated begin
  // temper:generated end
}

module dials {
  import temper.* from "./temper"
  import dial_record as dial_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Dial", moves: ["open", "set", "seal", "close", "start", "tick"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
