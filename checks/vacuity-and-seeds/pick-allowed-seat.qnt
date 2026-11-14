// A space and its seats, as pick-a-seat.qnt, but `pick` is guarded on a seat id the space allows, which `allow` adds
// apart from making the seat, so a seat can be allowed and not there. Its intent names no path for a refusal, so it
// claims none will come (S-WORK-12). For checks/85-vacuity-and-seeds: refused for that intent to a seat that isn't
// there, which the explorer finds only if a caller's child id can be one no record holds.
module seat_record {
  import temper.* from "./temper"

  type SeatId = Id
  type Status = Free | Taken
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Seat", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "take", from: Statuses([Free, Taken]) }]
  pure val marks: List[Mark] = [ChildOf("Space")]

  pure def take_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_intent(c), "A seat is taken when its space picks it.")
  pure def take_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Taken }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module space_record {
  import temper.* from "./temper"
  import seat_record as seat_record

  type SpaceId = Id
  type Status = | Open
  type Row = { status: Status, allowed: Set[seat_record::SeatId] }
  type Msg = DoTake(NoInput)
  type Ask = NoAsks
  type AddIn = { part: str }
  type PickIn = { seat: seat_record::SeatId }

  pure val record: RecordDecl = { name: "Space", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "add_seat", from: Statuses([Open]) },
    { name: "allow", from: Statuses([Open]) },
    { name: "pick", from: Statuses([Open]) },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open, allowed: Set() }, follow: [] }
  pure def add_seat_guard(v: View, i: AddIn, c: Ctx): bool =
    require(not(v.seat_record_rows.keys().contains(child_id(v.id, i.part))), "It is a new seat.")
  pure def add_seat_apply(v: View, i: AddIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, seat_record_rows: v.seat_record_rows.put(child_id(v.id, i.part), { status: seat_record::Free }) },
    follow: [],
  }
  pure def allow_guard(v: View, i: AddIn, c: Ctx): bool = true
  pure def allow_apply(v: View, i: AddIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, allowed: v.self.allowed.union(Set(child_id(v.id, i.part))) } },
    follow: [],
  }
  pure def pick_guard(v: View, i: PickIn, c: Ctx): bool = require(v.self.allowed.contains(i.seat), "It is a seat this space allows.")
  pure def pick_apply(v: View, i: PickIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, status: Open } },
    follow: [IntentOnChild({ child: i.seat, msg: DoTake(Nothing) })],
  }
  // temper:generated begin
  // temper:generated end
}

module seats {
  import temper.* from "./temper"
  import seat_record as seat_record
  import space_record as space_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Space", moves: ["open", "add_seat", "allow", "pick"] }), when: Always },
  ]
}
