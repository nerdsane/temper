// refused: AmbiguousMove
// Two record modules each declare a move named close, so a message's DoClose names no one move: the skin refuses it rather
// than pick one (S-IR-05, decision 191 (o)), and the author gives one of them another Quint name with its wire name beside it.
module line_record {
  import temper.* from "./temper"

  type LineId = Id
  type Status = Live | Done
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks
  pure val record: RecordDecl = { name: "Line", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "close", from: Statuses([Live]) }]
  pure def close_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Done }, follow: [] }
}

module shelf_record {
  import temper.* from "./temper"

  type ShelfId = Id
  type Status = Up | Down
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks
  pure val record: RecordDecl = { name: "Shelf", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "close", from: Statuses([Up]) }]
  pure def close_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Down }, follow: [] }
}

module desk_record {
  import temper.* from "./temper"
  import line_record as line_record

  type DeskId = Id
  type Status = Open | Shut
  type Row = { status: Status, line: line_record::LineId }
  type Msg = DoClose(NoInput)
  type Ask = NoAsks
  pure val record: RecordDecl = { name: "Desk", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "shut", from: Statuses([Open]) }]
  pure def shut_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def shut_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Shut },
    follow: [SendToRecord({ to: t.line, msg: DoClose(Nothing), paths: no_paths })], // here 46 naming DoClose
  }
}

module app {
  import temper.* from "./temper"
  import line_record as line_record
  import shelf_record as shelf_record
  import desk_record as desk_record
}
