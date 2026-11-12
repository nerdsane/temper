// An app with rules, written for docs/used-as-a-user/admit-with-rules.md: a show sells seats up to its capacity. Its marked
// parts are left to the real generator, as an author's tool writes them before proposing it.
module show_record {
  import temper.* from "./temper"

  type ShowId = Id
  type Phase = Selling | SoldOut | Cancelled
  type Row = { phase: Phase, capacity: int, sold: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type OpenIn = { capacity: int }
  type SellIn = { seats: int }

  pure val record: RecordDecl = { name: "Show", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "open", from: FirstMove },
    { name: "sell", from: Statuses([Selling]) },
    { name: "close_sales", from: Statuses([Selling]) },
    { name: "cancel", from: Statuses([Selling, SoldOut]) },
  ]

  pure def open_guard(i: OpenIn, c: Ctx): bool = require(i.capacity > 0, "A show has at least one seat.")
  pure def open_apply(i: OpenIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Selling, capacity: i.capacity, sold: 0 }, follow: [] }
  pure def sell_guard(t: Row, i: SellIn, c: Ctx): bool = and {
    require(i.seats > 0, "A sale is of one seat or more."),
    require(t.sold + i.seats <= t.capacity, "A sale fits in the seats left."),
  }
  pure def sell_apply(t: Row, i: SellIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, sold: t.sold + i.seats }, follow: [] }
  pure def close_sales_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_sales_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: SoldOut }, follow: [] }
  pure def cancel_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def cancel_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Cancelled }, follow: [] }

  val never_oversold: bool = rule(every(show_record_rows, show => show.sold <= show.capacity), "A show never sells more seats than it has.")
  val sold_is_never_negative: bool = rule(every(show_record_rows, show => show.sold >= 0), "A show's seats sold are never below zero.")
  // temper:generated begin
  // temper:generated end
}

module shows {
  import temper.* from "./temper"
  import show_record as show_record

  pure val roles: List[str] = ["owner"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppPropose), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppDeploy), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppGiveGrant), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppTakeGrant), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Show", moves: ["open", "sell", "close_sales", "cancel"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Show", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
