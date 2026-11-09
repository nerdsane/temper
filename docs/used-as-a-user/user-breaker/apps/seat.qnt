// A seat on a small ferry: one person books a free seat, and a second booking of it has to lose.
module seat_record {
  import temper.* from "./temper"

  type SeatId = Id
  type Phase = Free | Booked
  type Row = { phase: Phase, holder: str, bookings: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type BookIn = { holder: str }

  pure val record: RecordDecl = { name: "Seat", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "offer", from: FirstMove },
    { name: "book", from: Statuses([Free]) },
    { name: "release", from: Statuses([Booked]) },
  ]

  pure def offer_guard(i: NoInput, c: Ctx): bool = true
  pure def offer_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Free, holder: "", bookings: 0 }, follow: [] }
  pure def book_guard(t: Row, i: BookIn, c: Ctx): bool = true
  pure def book_apply(t: Row, i: BookIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Booked, holder: i.holder, bookings: t.bookings + 1 }, follow: [] }
  pure def release_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def release_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Free, holder: "" }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module seats {
  import temper.* from "./temper"
  import seat_record as seat_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Seat", moves: ["offer", "book", "release"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Seat", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
