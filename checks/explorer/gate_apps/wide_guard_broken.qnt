// An app for the install gate's second search (S-VERIFY-04), written for checks/82-proof-budget: tune takes six
// numbers, each compared with constants, so the inputs a search would try of it are past a rule's budget, and the first
// search of level_holds stops with none of its states explored. Its tune lets a level below the floor through, on
// inputs the solver proposes.
module gauge_record {
  import temper.* from "./temper"

  type GaugeId = Id
  type Status = Idle | Tuned
  type Row = { status: Status, level: int, a: int, b: int, c: int, d: int, e: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type TuneIn = { level: int, a: int, b: int, c: int, d: int, e: int }
  type NudgeIn = { up: bool }

  pure val record: RecordDecl = { name: "Gauge", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "install", from: FirstMove },
    { name: "tune", from: Statuses([Idle, Tuned]) },
    { name: "nudge", from: Statuses([Idle, Tuned]) },
  ]

  pure def install_guard(i: NoInput, c: Ctx): bool = true
  pure def install_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Idle, level: 10, a: 0, b: 0, c: 0, d: 0, e: 0 },
    follow: [],
  }
  pure def tune_guard(t: Row, i: TuneIn, c: Ctx): bool = and {
    require(i.level >= 5, "A gauge is tuned to its floor or above."),
    require(i.a >= 0 and i.a <= 100, "Part a is a percentage."),
    require(i.b >= 0 and i.b <= 100, "Part b is a percentage."),
    require(i.c >= 0 and i.c <= 100, "Part c is a percentage."),
    require(i.d >= 0 and i.d <= 100, "Part d is a percentage."),
    require(i.e >= 0 and i.e <= 100, "Part e is a percentage."),
  }
  pure def tune_apply(t: Row, i: TuneIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Tuned, level: i.level, a: i.a, b: i.b, c: i.c, d: i.d, e: i.e },
    follow: [],
  }
  pure def nudge_guard(t: Row, i: NudgeIn, c: Ctx): bool = true
  pure def nudge_apply(t: Row, i: NudgeIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, level: if (i.up) t.level + 1 else t.level },
    follow: [],
  }

  /// False: tune lets a level of five through, which only a second search on inputs the solver proposes reaches.
  val level_holds: bool = rule(every(gauge_record_rows, gauge => gauge.level >= 10), "A gauge's level is never below ten.")
  // temper:generated begin
  // temper:generated end
}

module gauges {
  import temper.* from "./temper"
  import gauge_record as gauge_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Gauge", moves: ["install", "tune", "nudge"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
