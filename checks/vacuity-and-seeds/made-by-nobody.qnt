// A tag no caller may make, so no record is made, no actor is held, and no seed can reach a takeover. For checks/85-vacuity-and-seeds.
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
    { decide: Forbid, who: CallerPerson, what: MovesOf({ record: "Tag", moves: ["make"] }), when: Always },
    { decide: Forbid, who: CallerAgent, what: MovesOf({ record: "Tag", moves: ["make"] }), when: Always },
    { decide: Forbid, who: CallerApp, what: MovesOf({ record: "Tag", moves: ["make"] }), when: Always },
    { decide: Forbid, who: CallerAnonymous, what: MovesOf({ record: "Tag", moves: ["make"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
