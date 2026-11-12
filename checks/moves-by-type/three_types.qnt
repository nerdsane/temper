// Three record types, each with a move named `close`, two of them with a first move named `open` and one a child of another,
// so two of the closes are in one entity group (decision 191 (o)). Only the authored part is here: the check writes the
// marked part as an authoring tool would, and then the one loader reads it.
module line_record {
  import temper.* from "./temper"

  type LineId = Id
  type Status = Live | Done
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Line", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "close", from: Statuses([Live]) },
  ]
  pure val marks: List[Mark] = [ChildOf("Order")]

  pure def close_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Done }, follow: [] }
}

module order_record {
  import temper.* from "./temper"
  import line_record as line_record

  type OrderId = Id
  type Status = Open | Closed
  type Row = { status: Status, note: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type OpenIn = { note: str }
  type AddIn = { part: str }

  pure val record: RecordDecl = { name: "Order", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "add_line", from: Statuses([Open]) },
    { name: "close", from: Statuses([Open]) },
  ]

  pure def open_guard(i: OpenIn, c: Ctx): bool = true
  pure def open_apply(i: OpenIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open, note: i.note }, follow: [] }
  pure def add_line_guard(v: View, i: AddIn, c: Ctx): bool =
    require(not(v.line_record_rows.keys().contains(child_id(v.id, i.part))), "It is a new line.")
  pure def add_line_apply(v: View, i: AddIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, line_record_rows: v.line_record_rows.put(child_id(v.id, i.part), { status: line_record::Live }) },
    follow: [],
  }
  pure def close_guard(v: View, i: NoInput, c: Ctx): bool = true
  pure def close_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, status: Closed } },
    follow: [],
  }
}

module shelf_record {
  import temper.* from "./temper"

  type ShelfId = Id
  type Status = Up | Down
  type Row = { status: Status, note: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type OpenIn = { note: str }

  pure val record: RecordDecl = { name: "Shelf", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "close", from: Statuses([Up]) },
  ]

  pure def open_guard(i: OpenIn, c: Ctx): bool = true
  pure def open_apply(i: OpenIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Up, note: i.note }, follow: [] }
  pure def close_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Down }, follow: [] }
}

module moves_by_type {
  import temper.* from "./temper"
  import line_record as line_record
  import order_record as order_record
  import shelf_record as shelf_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Order", moves: ["open", "add_line", "close"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Line", moves: ["close"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Shelf", moves: ["open", "close"] }), when: Always },
  ]
}
