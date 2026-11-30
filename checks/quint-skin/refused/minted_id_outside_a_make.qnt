// refused: MintedIdOutsideAMake
// `minted_id` says a make leaves its id to the kernel, and stands for no value anywhere else (decisions 174 and 191 (p)).
module note_record {
  import temper.* from "./temper"

  type NoteId = Id
  type Status = | Current
  type Row = { status: Status, at: NoteId }
  type Msg = NoMsgs
  type Ask = NoAsks
  pure val record: RecordDecl = { name: "Note", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "add", from: FirstMove }]
  pure def add_guard(i: NoInput, c: Ctx): bool = true
  pure def add_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Current, at: minted_id(c) }, follow: [] } // here 100 naming minted_id
}

module app {
  import temper.* from "./temper"
  import note_record as note_record
}
