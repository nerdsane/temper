// An order and its lines, each line a child of its order in one entity group (SPEC section 0, S-IR-04), with no rule
// and no send: a line comes only of its order's moves, so the rules' step still searches the two together, as it
// searches what a record sends. `checks/49-policy-sheet` holds admission to that search and a verdict with no tools
// named to naming it as not run.
module line_record {
  import temper.* from "./temper"

  type LineId = Id
  type Status = Live | Done
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Line", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "close", from: Statuses([Live]) }]
  pure val marks: List[Mark] = [ChildOf("Order")]

  pure def close_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Done }, follow: [] }
}

module order_record {
  import temper.* from "./temper"
  import line_record as line_record

  type OrderId = Id
  type Status = | Open
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddIn = { part: str }

  pure val record: RecordDecl = { name: "Order", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "add_line", from: Statuses([Open]) },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open }, follow: [] }
  pure def add_line_guard(v: View, i: AddIn, c: Ctx): bool =
    require(not(v.line_record_rows.keys().contains(child_id(v.id, i.part))), "It is a new line.")
  pure def add_line_apply(v: View, i: AddIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, line_record_rows: v.line_record_rows.put(child_id(v.id, i.part), { status: line_record::Live }) },
    follow: [],
  }
}

module orders {
  import temper.* from "./temper"
  import line_record as line_record
  import order_record as order_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Order", moves: ["open", "add_line"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Line", moves: ["close"] }), when: Always },
  ]
}
