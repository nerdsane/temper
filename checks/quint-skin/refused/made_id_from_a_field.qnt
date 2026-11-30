// refused: MadeIdNotOwnOrMinted
// A make's id is the maker's own id or one the kernel mints (decision 191 (p)): an id a field holds, though typed, is
// neither, and one record per natural key is what a unique value's claim is for (S-COMMIT-04).
module entry_record {
  import temper.* from "./temper"

  type EntryId = Id
  type Status = | Logged
  type Row = { status: Status, note: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type LogIn = { note: str }
  pure val record: RecordDecl = { name: "Entry", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "log", from: FirstMove }]
  pure def log_guard(i: LogIn, c: Ctx): bool = true
  pure def log_apply(i: LogIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Logged, note: i.note }, follow: [] }
}

module note_record {
  import temper.* from "./temper"
  import entry_record as entry_record

  type NoteId = Id
  type Status = | Current
  type Row = { status: Status, entry: entry_record::EntryId }
  type Msg = DoLog({ note: str })
  type Ask = NoAsks
  type AddIn = { entry: entry_record::EntryId }
  pure val record: RecordDecl = { name: "Note", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "add", from: FirstMove }]
  pure def add_guard(i: AddIn, c: Ctx): bool = true
  pure def add_apply(i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Current, entry: i.entry },
    follow: [Make({ record: "Entry", id: i.entry, msg: DoLog({ note: "first" }), paths: no_paths })], // here 42
  }
}

module app {
  import temper.* from "./temper"
  import entry_record as entry_record
  import note_record as note_record
}
