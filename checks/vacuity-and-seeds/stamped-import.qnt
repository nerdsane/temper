// Cards brought in from a V1 app whose last move the kernel stamps with the commit's time (KeyCommitTime), and whose
// import a guard refuses unless it comes in open or done. A refusal's records are compared at a time at or before the
// kernel's, which the seed check never hears, so the stamped time is not what the kernel stamped: admission takes it,
// its seeds comparing only what does not hang on the kernel's now. For checks/85-vacuity-and-seeds.
module card_record {
  import temper.* from "./temper"

  type CardId = Id
  type CardStatus = Open | Done
  type Row = { status: CardStatus, note: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type BringInIn = { into: str, note: str, first_at: Time, last_at: Time, entered_at: Time }

  pure val record: RecordDecl = { name: "Card", status: "status" }
  pure val moves: List[MoveDecl[CardStatus]] = [
    { name: "bring_in", from: Imported },
    { name: "finish", from: Statuses([Open]) },
  ]
  pure val marks: List[Mark] = [KeyCommitTime({ move: "bring_in", key: "last_at" })]

  pure def bring_in_guard(i: BringInIn, c: Ctx): bool = require(i.into == "open" or i.into == "done", "A card comes in open or done.")
  pure def bring_in_apply(i: BringInIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: if (i.into == "done") Done else Open, note: i.note },
    follow: [],
  }
  pure def finish_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def finish_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Done }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module stamped_import {
  import temper.* from "./temper"
  import card_record as card_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Card", moves: ["bring_in", "finish"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
