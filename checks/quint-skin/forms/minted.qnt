// What `checks/49-quint-forms` works out of a make's id, through the real loader, the real step and the kernel's own
// delivery: the maker's own id, and an id it leaves to the kernel by `minted_id`, called and as a method, which the step
// plans by the type it makes and the sender's commit mints from that make's stored key (decisions 174 and 191 (p)). A
// shelf under a desk's id makes a note under its own id and one under a minted id, at the steps the desk's are, so only its
// type keeps its minted id apart from the desk's. A note may be written again once it is there. The desk's and the
// shelf's Msg each name the note's write alone: a sum of one variant whose label the note's Do of two declares too, which
// Quint 0.33 types as the note's Do unless the generator names that Do's variants apart (DST findings 192).
module note_record {
  import temper.* from "./temper"

  type NoteId = Id
  type NoteStatus = | Written
  type Row = { status: NoteStatus, line: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type WriteIn = { line: int }
  pure val record: RecordDecl = { name: "Note", status: "status" }
  pure val moves: List[MoveDecl[NoteStatus]] = [{ name: "write", from: FirstMove }, { name: "rewrite", from: Statuses([Written]) }]
  pure def write_guard(i: WriteIn, c: Ctx): bool = true
  pure def write_apply(i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Written, line: i.line }, follow: [] }
  pure def rewrite_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def rewrite_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
}

module desk_record {
  import temper.* from "./temper"

  type DeskId = Id
  type DeskStatus = | Open
  type Row = { status: DeskStatus }
  type Msg = DoWrite({ line: int })
  type Ask = NoAsks
  pure val record: RecordDecl = { name: "Desk", status: "status" }
  pure val moves: List[MoveDecl[DeskStatus]] = [{ name: "open_desk", from: FirstMove }]
  pure def open_desk_guard(i: NoInput, c: Ctx): bool = true
  pure def open_desk_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Open },
    follow: [
      Make({ record: "Note", id: own_id(c), msg: DoWrite({ line: 1 }), paths: no_paths }),
      Make({ record: "Note", id: minted_id(c), msg: DoWrite({ line: 2 }), paths: no_paths }),
      MakeIfMissing({ record: "Note", id: c.minted_id(), msg: DoWrite({ line: 3 }), paths: no_paths }),
    ],
  }
}

module shelf_record {
  import temper.* from "./temper"

  type ShelfId = Id
  type ShelfStatus = | Stocked
  type Row = { status: ShelfStatus }
  type Msg = DoWrite({ line: int })
  type Ask = NoAsks
  pure val record: RecordDecl = { name: "Shelf", status: "status" }
  pure val moves: List[MoveDecl[ShelfStatus]] = [{ name: "stock", from: FirstMove }]
  pure def stock_guard(i: NoInput, c: Ctx): bool = true
  pure def stock_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Stocked },
    follow: [
      Make({ record: "Note", id: own_id(c), msg: DoWrite({ line: 4 }), paths: no_paths }),
      Make({ record: "Note", id: minted_id(c), msg: DoWrite({ line: 5 }), paths: no_paths }),
    ],
  }
}

module app {
  import temper.* from "./temper"
  import note_record as note_record
  import desk_record as desk_record
  import shelf_record as shelf_record
}
