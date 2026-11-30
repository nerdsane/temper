// `checks/48-explorer-same-answer`: a box makes its item if missing, with a path only for a refusal, and may ask again.
// The item takes every make, so none is refused; the second finds the item there and is told so, which goes back by
// its applied path, and it has none (decision 146). So the refusal's path never runs, and a box never misses.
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
  type Row = { status: BoxStatus, missed: int }
  type Msg = DoMade(NoInput)
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Box", status: "status" }
  pure val moves: List[MoveDecl[BoxStatus]] = [
    { name: "start", from: FirstMove },
    { name: "make", from: Statuses([Started]) },
    { name: "on_miss", from: Statuses([Started]) },
  ]
  pure def start_guard(i: NoInput, c: Ctx): bool = true
  pure def start_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Started, missed: 0 }, follow: [] }
  pure def make_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def make_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [
      MakeIfMissing({
        record: "Item",
        id: own_id(c),
        msg: DoMade(Nothing),
        paths: { applied: None, failed: None, unknown: None, refused: Some("on_miss") },
      }),
    ],
  }
  pure def on_miss_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_message(c), "A box hears by a message.")
  pure def on_miss_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, missed: t.missed + 1 }, follow: [] }

  /// True: the item takes every make, and one that finds it there goes back by no path.
  val a_box_never_misses: bool = rule(every(box_record_rows, box => box.missed == 0), "A box never misses.")
}

module app {
  import temper.* from "./temper"
  import item_record as item_record
  import box_record as box_record
}
