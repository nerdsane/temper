// A note its policy lets be touched while open, and once closed only after the time it was closed: so the kernel, its
// now past the close, lets a touch through its policy and the step refuses it for the note's status, where the step,
// asked at the close's own time, finds the policy refusing. Touching reads no clock, so only the policy's reading of it
// leaves that refusal uncompared. For checks/85-vacuity-and-seeds.
module note_record {
  import temper.* from "./temper"

  type NoteId = Id
  type Status = Open | Closed
  type Row = { status: Status, last: Time, touches: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Note", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "write", from: FirstMove },
    { name: "touch", from: Statuses([Open]) },
    { name: "close", from: Statuses([Open]) },
  ]

  pure def touchable(t: Row, c: Ctx): bool = t.status == Open or c.now > t.last

  pure def write_guard(i: NoInput, c: Ctx): bool = true
  pure def write_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open, last: c.now, touches: 0 }, follow: [] }
  pure def touch_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def touch_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, touches: t.touches + 1 }, follow: [] }
  pure def close_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Closed, last: c.now }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module notes {
  import temper.* from "./temper"
  import note_record as note_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Note", moves: ["write", "close"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Note", moves: ["touch"] }), when: WhenHolds("touchable") },
  ]
  // temper:generated begin
  // temper:generated end
}
