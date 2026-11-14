// A board and its pegs, where a request makes a peg (S-IR-04, decision 204 (c)): a peg's id is its board's and a part,
// as its board's group names it. A request that names a peg by an id with no board in it makes none, and nor does Quint
// make one under such an id, so a peg's parent's id is always a board's, whose actor holds the peg, though that board may
// not be there. A peg's ping asks its board's pinged as a later move of the group, by the parent's id. Only the authored
// part is here: a check writes the marked part as an authoring tool would, and then the one loader reads it.
module board_record {
  import temper.* from "./temper"

  type BoardId = Id
  type Status = | Up
  type Row = { status: Status, pings: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Board", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "set_up", from: FirstMove },
    { name: "pinged", from: Statuses([Up]) },
    { name: "tap", from: Statuses([Up]) },
  ]

  pure def set_up_guard(i: NoInput, c: Ctx): bool = true
  pure def set_up_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Up, pings: 0 }, follow: [] }
  pure def pinged_guard(v: View, i: NoInput, c: Ctx): bool = require(by_intent(c), "A peg of the board pings it.")
  pure def pinged_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, pings: v.self.pings + 1 } },
    follow: [],
  }
  pure def tap_guard(v: View, i: NoInput, c: Ctx): bool = true
  pure def tap_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = { next: { ...v, self: v.self }, follow: [] }
}

module peg_record {
  import temper.* from "./temper"
  import board_record as board_record

  type PegId = Id
  type Status = | In
  type Row = { status: Status }
  type Msg = DoPinged(NoInput)
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Peg", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "put", from: FirstMove },
    { name: "ping", from: Statuses([In]) },
  ]
  pure val marks: List[Mark] = [ChildOf("Board")]

  pure def put_guard(i: NoInput, c: Ctx): bool = true
  pure def put_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: In }, follow: [] }
  pure def ping_guard(v: View, i: NoInput, c: Ctx): bool = true
  pure def ping_apply(v: View, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...v.self, status: In },
    follow: [IntentOnChild({ child: parent_of(v.id), msg: DoPinged(Nothing) })],
  }
}

module board {
  import temper.* from "./temper"
  import board_record as board_record
  import peg_record as peg_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Board", moves: ["set_up", "pinged", "tap"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Peg", moves: ["put", "ping"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Board", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Peg", fields: AllFields }), when: Always },
  ]
}
