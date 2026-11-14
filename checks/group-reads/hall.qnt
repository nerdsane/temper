// A hall, its rooms and their seats, three types deep (S-IR-04: a guard reads any record of its action's entity
// group, which is every record the group's root holds; decision 204 (c)). A room adds a seat only while its hall has
// fewer than three, so a room's guard reads the seats of every room of its hall, not its own alone. Only the authored
// part is here: a check writes the marked part as an authoring tool would, and then the one loader reads it.
module seat_record {
  import temper.* from "./temper"

  type SeatId = Id
  type Status = | Free
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Seat", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "sit", from: Statuses([Free]) },
  ]
  pure val marks: List[Mark] = [ChildOf("Room")]

  pure def sit_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def sit_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
}

module room_record {
  import temper.* from "./temper"
  import seat_record as seat_record

  type RoomId = Id
  type Status = | Open
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks
  type PartIn = { part: str }

  pure val record: RecordDecl = { name: "Room", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "add_seat", from: Statuses([Open]) },
  ]
  pure val marks: List[Mark] = [ChildOf("Hall")]

  pure def add_seat_guard(v: View, i: PartIn, c: Ctx): bool = and {
    require(i.part != "", "A seat has a part."),
    require(not(v.seat_record_rows.keys().contains(child_id(v.id, i.part))), "It is a new seat."),
    require(v.seat_record_rows.keys().size() < 3, "A hall seats three at most."),
  }
  pure def add_seat_apply(v: View, i: PartIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, seat_record_rows: v.seat_record_rows.put(child_id(v.id, i.part), { status: seat_record::Free }) },
    follow: [],
  }
}

module hall_record {
  import temper.* from "./temper"
  import room_record as room_record

  type HallId = Id
  type Status = | Up
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks
  type PartIn = { part: str }

  pure val record: RecordDecl = { name: "Hall", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "build", from: FirstMove },
    { name: "add_room", from: Statuses([Up]) },
  ]

  pure def build_guard(i: NoInput, c: Ctx): bool = true
  pure def build_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Up }, follow: [] }
  pure def add_room_guard(v: View, i: PartIn, c: Ctx): bool = and {
    require(i.part != "", "A room has a part."),
    require(not(v.room_record_rows.keys().contains(child_id(v.id, i.part))), "It is a new room."),
  }
  pure def add_room_apply(v: View, i: PartIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, room_record_rows: v.room_record_rows.put(child_id(v.id, i.part), { status: room_record::Open }) },
    follow: [],
  }
}

module hall {
  import temper.* from "./temper"
  import seat_record as seat_record
  import room_record as room_record
  import hall_record as hall_record

  pure val statements: List[Statement] = [
    {
      decide: Permit, who: CallerPerson, what: MovesOf({ record: "Hall", moves: ["build", "add_room"] }), when: Always,
    },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Room", moves: ["add_seat"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Seat", moves: ["sit"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Room", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Seat", fields: AllFields }), when: Always },
  ]
}
