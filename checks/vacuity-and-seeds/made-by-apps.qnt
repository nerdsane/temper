// A tag only an app may make: a person and an agent are turned away at the door, so few records are made, few actors are held, and a takeover is rare. For checks/85-vacuity-and-seeds.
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
    { decide: Permit, who: CallerApp, what: MovesOf({ record: "Tag", moves: ["make"] }), when: Always },
    { decide: Forbid, who: CallerPerson, what: MovesOf({ record: "Tag", moves: ["make"] }), when: Always },
    { decide: Forbid, who: CallerAgent, what: MovesOf({ record: "Tag", moves: ["make"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
