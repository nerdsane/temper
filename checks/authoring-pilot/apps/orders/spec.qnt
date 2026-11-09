module order_record {
  import temper.* from "./temper"

  type OrderId = Id
  type Status = Draft | Placed | Paid | Shipped | Delivered | Cancelled
  type Row = {
    status: Status, owner: User, quantities: str -> int, prices: str -> int, total: int, line_count: int,
  }
  type AddLineIn = { item: str, quantity: int, unit_price: int }
  type RemoveLineIn = { remove_item: str }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Order", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "add_line", from: Statuses([Draft]) },
    { name: "remove_line", from: Statuses([Draft]) },
    { name: "place", from: Statuses([Draft]) },
    { name: "mark_paid", from: Statuses([Placed]) },
    { name: "ship", from: Statuses([Paid]) },
    { name: "deliver", from: Statuses([Shipped]) },
    { name: "cancel", from: Statuses([Draft, Placed, Paid]) },
    { name: "expire", from: Statuses([Placed]) },
  ]

  pure val timers: List[TimerDecl] = [
    { name: "payment_timeout", fires: "expire", when: WaitFor(hours(24)) },
  ]

  pure def is_owner(t: Row, c: Ctx): bool = t.owner == acting_for(c)

  pure def total_of(qs: str -> int, ps: str -> int): int =
    qs.keys().fold(0, (acc, k) => acc + qs.get(k) * ps.get(k))

  pure def kept_keys(qs: str -> int, name: str): Set[str] =
    qs.keys().filter(k => k != name)

  pure def open_guard(i: NoInput, c: Ctx): bool =
    require(is_person(c), "Only a signed-in person can open an order.")
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      status: Draft, owner: acting_for(c), quantities: Map(), prices: Map(), total: 0, line_count: 0,
    },
    follow: [],
  }

  pure def add_line_guard(t: Row, i: AddLineIn, c: Ctx): bool =
    require(i.quantity >= 1, "A line's quantity must be at least one.")
    and require(i.unit_price >= 0, "A line's price can't be negative.")
  pure def add_line_apply(t: Row, i: AddLineIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      ...t,
      quantities: t.quantities.put(i.item, i.quantity),
      prices: t.prices.put(i.item, i.unit_price),
      total: total_of(t.quantities.put(i.item, i.quantity), t.prices.put(i.item, i.unit_price)),
      line_count: t.quantities.put(i.item, i.quantity).keys().size(),
    },
    follow: [],
  }

  pure def remove_line_guard(t: Row, i: RemoveLineIn, c: Ctx): bool = true
  pure def remove_line_apply(t: Row, i: RemoveLineIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      ...t,
      quantities: kept_keys(t.quantities, i.remove_item).mapBy(k => t.quantities.get(k)),
      prices: kept_keys(t.quantities, i.remove_item).mapBy(k => t.prices.get(k)),
      total: kept_keys(t.quantities, i.remove_item).fold(0, (acc, k) => acc + t.quantities.get(k) * t.prices.get(k)),
      line_count: kept_keys(t.quantities, i.remove_item).size(),
    },
    follow: [],
  }

  pure def place_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(t.line_count > 0, "An order with no lines can't be placed.")
  pure def place_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, status: Placed }, follow: [ArmTimer({ timer: "payment_timeout", input: DoExpire(Nothing) })] }

  pure def mark_paid_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def mark_paid_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, status: Paid }, follow: [CancelTimer("payment_timeout")] }

  pure def ship_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def ship_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, status: Shipped }, follow: [] }

  pure def deliver_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def deliver_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, status: Delivered }, follow: [] }

  pure def cancel_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def cancel_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, status: Cancelled }, follow: [CancelTimer("payment_timeout")] }

  pure def expire_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(by_timer(c), "Only the payment timer expires an order.")
  pure def expire_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, status: Cancelled }, follow: [] }

  // temper:generated begin
  // temper:generated end
}

module orders {
  import temper.* from "./temper"
  import order_record as order_record

  pure val groups: List[str] = ["staff"]

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Order", moves: ["open"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Order", moves: ["add_line", "remove_line", "place", "cancel"] }), when: WhenHolds("is_owner") },
    { decide: Permit, who: InGroup("staff"), what: MovesOf({ record: "Order", moves: ["mark_paid", "ship", "deliver", "cancel"] }), when: Always },
    { decide: Permit, who: CallerPlatform, what: MovesOf({ record: "Order", moves: ["expire"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Order", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerAgent, what: ReadsOf({ record: "Order", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
