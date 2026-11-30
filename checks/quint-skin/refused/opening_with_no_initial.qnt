// refused: MissingDeclaration
module thing_record { // here 1 naming initial
  import temper.* from "./temper"

  type ThingId = Id
  type Status = On | Off
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks
  pure val record: RecordDecl = { name: "Thing", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "go", from: Opening([On]) }]
  pure def go_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def go_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
}

module app {
  import temper.* from "./temper"
  import thing_record as thing_record
}
