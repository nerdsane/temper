// A tag most asks of which are turned away at the door: only its first move, make, is permitted, and mint and poke are
// forbidden to every caller, so few asks reach an actor and few actors are held when a node's clock runs ahead. A
// takeover is rare, and the set of eight reaches none: admission runs seeds past the set until one does (decision 202).
// For checks/85-vacuity-and-seeds.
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
    { name: "mint", from: FirstMove },
    { name: "poke", from: Statuses([Made]) },
  ]

  pure def make_guard(i: MakeIn, c: Ctx): bool = require(i.mark >= 0, "A tag is made with a mark of zero or more.")
  pure def make_apply(i: MakeIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Made, mark: i.mark }, follow: [] }
  pure def mint_guard(i: MakeIn, c: Ctx): bool = require(i.mark >= 0, "A tag is minted with a mark of zero or more.")
  pure def mint_apply(i: MakeIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Made, mark: i.mark }, follow: [] }
  pure def poke_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def poke_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, mark: t.mark + 1 }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module tag {
  import temper.* from "./temper"
  import tag_record as tag_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Tag", moves: ["make"] }), when: Always },
    { decide: Forbid, who: CallerPerson, what: MovesOf({ record: "Tag", moves: ["mint", "poke"] }), when: Always },
    { decide: Forbid, who: CallerAgent, what: MovesOf({ record: "Tag", moves: ["mint", "poke"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
