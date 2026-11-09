// A tally board, for counting what was done: each bump adds exactly one, so "done twice" shows as a number.
module tally_record {
  import temper.* from "./temper"

  type TallyId = Id
  type Phase = Live | Frozen
  type Row = { phase: Phase, count: int, label: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type OpenIn = { label: str }
  type AddIn = { amount: int }

  pure val record: RecordDecl = { name: "Tally", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "open", from: FirstMove },
    { name: "bump", from: Statuses([Live]) },
    { name: "add", from: Statuses([Live]) },
    { name: "freeze", from: Statuses([Live]) },
  ]

  pure def open_guard(i: OpenIn, c: Ctx): bool = true
  pure def open_apply(i: OpenIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Live, count: 0, label: i.label }, follow: [] }
  pure def bump_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def bump_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, count: t.count + 1 }, follow: [] }
  pure def add_guard(t: Row, i: AddIn, c: Ctx): bool = require(i.amount > 0, "An add must add at least one.")
  pure def add_apply(t: Row, i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, count: t.count + i.amount }, follow: [] }
  pure def freeze_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def freeze_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Frozen }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module tallies {
  import temper.* from "./temper"
  import tally_record as tally_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Tally", moves: ["open", "bump", "add", "freeze"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Tally", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
