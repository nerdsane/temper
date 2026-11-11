// refused: OwnIdRead
// A message's input never holds its sender's own id: the receiver reads `sender(c)` from the kernel (decision 191 (j)).
module entry_record {
  import temper.* from "./temper"

  type EntryId = Id
  type Status = | Logged
  type Row = { status: Status, note: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type LogIn = { note: str }
  pure val record: RecordDecl = { name: "Entry", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "log", from: FirstMove }, { name: "again", from: Statuses([Logged]) }]
  pure def log_guard(i: LogIn, c: Ctx): bool = true
  pure def log_apply(i: LogIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Logged, note: i.note }, follow: [] }
  pure def again_guard(t: Row, i: LogIn, c: Ctx): bool = true
  pure def again_apply(t: Row, i: LogIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
}

module note_record {
  import temper.* from "./temper"
  import entry_record as entry_record

  type NoteId = Id
  type Status = | Current
  type Row = { status: Status, said: str }
  type Msg = DoAgain({ note: str })
  type Ask = NoAsks
  pure val record: RecordDecl = { name: "Note", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "add", from: FirstMove }, { name: "touch", from: Statuses([Current]) }]
  pure def add_guard(i: NoInput, c: Ctx): bool = true
  pure def add_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Current, said: "" }, follow: [] }
  type TouchIn = { entry: entry_record::EntryId }
  pure def touch_guard(t: Row, i: TouchIn, c: Ctx): bool = true
  pure def touch_apply(t: Row, i: TouchIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [SendToRecord({ to: i.entry, msg: DoAgain({ note: format("{}", [as_text(own_id(c))]) }), paths: no_paths })], // here 85 naming own_id
  }
}

module app {
  import temper.* from "./temper"
  import entry_record as entry_record
  import note_record as note_record
}
