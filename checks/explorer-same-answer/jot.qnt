// `checks/48-explorer-same-answer`: a desk mints a note at its first move and again at a later move that leaves its
// row as it was, so two states with one desk row and other notes leave the same pending make, under stand-in ids the
// explorer reads from what each state names (77c878698). No make lands on a note that is there, so no send is refused.
module note_record {
  import temper.* from "./temper"

  type NoteId = Id
  type NoteStatus = | Written
  type Row = { status: NoteStatus, line: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type WriteIn = { line: int }
  pure val record: RecordDecl = { name: "Note", status: "status" }
  pure val moves: List[MoveDecl[NoteStatus]] = [{ name: "write", from: FirstMove }]
  pure def write_guard(i: WriteIn, c: Ctx): bool = true
  pure def write_apply(i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Written, line: i.line }, follow: [] }
}

module desk_record {
  import temper.* from "./temper"

  type DeskId = Id
  type DeskStatus = | Open
  type Row = { status: DeskStatus }
  type Msg = DoWrite({ line: int })
  type Ask = NoAsks
  pure val record: RecordDecl = { name: "Desk", status: "status" }
  pure val moves: List[MoveDecl[DeskStatus]] = [{ name: "open_desk", from: FirstMove }, { name: "jot", from: Statuses([Open]) }]
  pure def open_desk_guard(i: NoInput, c: Ctx): bool = true
  pure def open_desk_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Open },
    follow: [Make({ record: "Note", id: minted_id(c), msg: DoWrite({ line: 1 }), paths: no_paths })],
  }
  pure def jot_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def jot_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [Make({ record: "Note", id: minted_id(c), msg: DoWrite({ line: 1 }), paths: no_paths })],
  }
}

module app {
  import temper.* from "./temper"
  import note_record as note_record
  import desk_record as desk_record
}
