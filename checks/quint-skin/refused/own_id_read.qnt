// refused: OwnIdRead
module part_record {
  import temper.* from "./temper"

  type PartId = Id
  type Status = | Here
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks
  pure val record: RecordDecl = { name: "Part", status: "status" }
  pure val moves: List[MoveDecl[Status]] = []
  pure val marks: List[Mark] = [ChildOf("Thing")]
}

module thing_record {
  import temper.* from "./temper"
  import part_record as part_record

  type ThingId = Id
  type Status = | On
  type Row = { status: Status, other: ThingId }
  type Msg = NoMsgs
  type Ask = NoAsks
  pure val record: RecordDecl = { name: "Thing", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "go", from: Statuses([On]) }]
  pure def go_guard(v: View, i: NoInput, c: Ctx): bool = require(v.id == v.self.other, "It holds.") // here 66
  pure def go_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = { next: v, follow: [] }
}

module app {
  import temper.* from "./temper"
  import part_record as part_record
  import thing_record as thing_record
}
