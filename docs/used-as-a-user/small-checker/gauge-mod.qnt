// A gauge that counts down as it ticks, for the small checker's first user: two rules on what `%` and `/` give for a
// negative number, each said only past the 100th tick, beyond any search's reach. If what a proof takes them to mean
// differs from what a move computes, a rule proven here is broken at run time from the 101st tick.
module gauge_record {
  import temper.* from "./temper"

  type GaugeId = Id
  type Phase = Running | Stopped
  type Row = { phase: Phase, ticks: int, x: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Gauge", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "start", from: FirstMove },
    { name: "tick", from: Statuses([Running]) },
  ]

  pure def start_guard(i: NoInput, c: Ctx): bool = true
  pure def start_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Running, ticks: 0, x: 0 }, follow: [] }
  pure def tick_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def tick_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, ticks: t.ticks + 1, x: t.x - 1 }, follow: [] }

  val remainder_never_negative: bool = rule(every(gauge_record_rows, g => g.ticks <= 100 or g.x % 2 >= 0), "Past 100 ticks, x's remainder by two is never below zero.")
  val halves_round_down: bool = rule(every(gauge_record_rows, g => g.ticks <= 100 or (g.x / 2) * 2 <= g.x), "Past 100 ticks, x halved and doubled is never above x.")
  // temper:generated begin
  // temper:generated end
}

module gauges {
  import temper.* from "./temper"
  import gauge_record as gauge_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Gauge", moves: ["start", "tick"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Gauge", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
