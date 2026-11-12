// `checks/48-explorer-same-answer`: a box makes its item if missing, with no path for any outcome, and may ask again.
// The second make finds the item there, so it is told it is there (decision 146): no send of it is refused.
module item_record {
  import temper.* from "./temper"

  type ItemId = Id
  type ItemStatus = | Made
  type Row = { status: ItemStatus }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Item", status: "status" }
  pure val moves: List[MoveDecl[ItemStatus]] = [{ name: "made", from: FirstMove }]
  pure def made_guard(i: NoInput, c: Ctx): bool = true
  pure def made_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Made }, follow: [] }
}

module box_record {
  import temper.* from "./temper"

  type BoxId = Id
  type BoxStatus = | Started
  type Row = { status: BoxStatus }
  type Msg = DoMade(NoInput)
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Box", status: "status" }
  pure val moves: List[MoveDecl[BoxStatus]] = [{ name: "start", from: FirstMove }, { name: "make", from: Statuses([Started]) }]
  pure def start_guard(i: NoInput, c: Ctx): bool = true
  pure def start_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Started }, follow: [] }
  pure def make_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def make_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [MakeIfMissing({ record: "Item", id: own_id(c), msg: DoMade(Nothing), paths: no_paths })],
  }
}

module app {
  import temper.* from "./temper"
  import item_record as item_record
  import box_record as box_record
}
