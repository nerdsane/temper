// gauge.qnt with one more rule, across two gauges, false only once two have ticked 1000 times between them.
module gauge_record {
  import temper.* from "./temper"

  type GaugeId = Id
  type Phase = Running | Stopped
  type Row = { phase: Phase, ticks: int, lag: int, lead: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Gauge", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "start", from: FirstMove },
    { name: "tick", from: Statuses([Running]) },
    { name: "stop", from: Statuses([Running]) },
  ]

  pure def start_guard(i: NoInput, c: Ctx): bool = true
  pure def start_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Running, ticks: 0, lag: 0, lead: 0 }, follow: [] }
  pure def tick_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def tick_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, ticks: t.ticks + 1, lag: t.lead, lead: t.lead + 1 }, follow: [] }
  pure def stop_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def stop_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Stopped }, follow: [] }

  val ticks_never_negative: bool = rule(every(gauge_record_rows, g => g.ticks >= 0), "A gauge's ticks are never below zero.")
  val lag_never_negative: bool = rule(every(gauge_record_rows, g => g.lag >= 0), "A gauge's lag is never below zero.")
  val under_500_ticks: bool = rule(every(gauge_record_rows, g => g.ticks < 500), "A gauge ticks fewer than 500 times.")
  // temper:generated begin
  // temper:generated end
}

module gauges {
  import temper.* from "./temper"
  import gauge_record as gauge_record

  val two_under_1000: bool = rule(
    every_two(gauge_record::gauge_record_rows, (one, other) => one.ticks + other.ticks < 1000),
    "Two gauges tick fewer than 1000 times between them.",
  )

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Gauge", moves: ["start", "tick", "stop"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Gauge", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
