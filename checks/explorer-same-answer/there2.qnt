// `checks/48-explorer-same-answer`: a box makes its item if missing, once by a message the item takes and once by one
// it refuses. The refused one, sent before the item is there, is refused by the item's guard and goes back by
// `on_miss`; sent after, it finds the item there and goes back by its applied path, `on_hit` (decision 146). Both are
// one refused delivery of one row on the same lanes, so only the records tell them apart (1e9689abe).
module item_record {
  import temper.* from "./temper"

  type ItemId = Id
  type ItemStatus = | Made
  type Row = { status: ItemStatus }
  type Msg = NoMsgs
  type Ask = NoAsks
  type MadeIn = { ok: bool }

  pure val record: RecordDecl = { name: "Item", status: "status" }
  pure val moves: List[MoveDecl[ItemStatus]] = [{ name: "made", from: FirstMove }]
  pure def made_guard(i: MadeIn, c: Ctx): bool = require(i.ok, "An item is made only when its maker says so.")
  pure def made_apply(i: MadeIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Made }, follow: [] }
}

module box_record {
  import temper.* from "./temper"

  type BoxId = Id
  type BoxStatus = | Started
  type Row = { status: BoxStatus, hit: int }
  type Msg = DoMade({ ok: bool })
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Box", status: "status" }
  pure val moves: List[MoveDecl[BoxStatus]] = [
    { name: "start", from: FirstMove },
    { name: "make_ok", from: Statuses([Started]) },
    { name: "make_bad", from: Statuses([Started]) },
    { name: "on_hit", from: Statuses([Started]) },
    { name: "on_miss", from: Statuses([Started]) },
  ]
  pure def start_guard(i: NoInput, c: Ctx): bool = true
  pure def start_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Started, hit: 0 }, follow: [] }
  pure def make_ok_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def make_ok_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [MakeIfMissing({ record: "Item", id: own_id(c), msg: DoMade({ ok: true }), paths: no_paths })],
  }
  pure def make_bad_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def make_bad_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [
      MakeIfMissing({
        record: "Item",
        id: own_id(c),
        msg: DoMade({ ok: false }),
        paths: { applied: Some("on_hit"), failed: None, unknown: None, refused: Some("on_miss") },
      }),
    ],
  }
  pure def on_hit_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_message(c), "A box hears by a message.")
  pure def on_hit_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, hit: t.hit + 1 }, follow: [] }
  pure def on_miss_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_message(c), "A box hears by a message.")
  pure def on_miss_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }

  /// False: the item is made, then the refused make finds it there and goes back by `on_hit`.
  val a_box_is_never_hit: bool = rule(every(box_record_rows, box => box.hit == 0), "A box is never hit.")
}

module app {
  import temper.* from "./temper"
  import item_record as item_record
  import box_record as box_record
}
