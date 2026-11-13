// A tag that is only ever made: its one move is its first, so each ask names a record no one has named, and no actor is
// asked twice for long. A node whose clock runs ahead finds few actors another live node holds, so a takeover is rare,
// and the set of eight reaches none: admission runs seeds past the set until one does (decision 202). For
// checks/85-vacuity-and-seeds.
module tag_record {
  import temper.* from "./temper"

  type TagId = Id
  type Phase = | Made
  type Row = { phase: Phase, mark: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type MakeIn = { mark: int }

  pure val record: RecordDecl = { name: "Tag", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "make", from: FirstMove },
  ]

  pure def make_guard(i: MakeIn, c: Ctx): bool = require(i.mark >= 0, "A tag is made with a mark of zero or more.")
  pure def make_apply(i: MakeIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Made, mark: i.mark }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module tag {
  import temper.* from "./temper"
  import tag_record as tag_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Tag", moves: ["make"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
