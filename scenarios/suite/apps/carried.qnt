// Cards brought in from a V1 app, written for scenarios/migrate: real Quint through the generator and the one loader, on
// the real machine through the seam. It says nothing true of any real card. A card comes in only by its import action,
// open or done, with the times V1 kept of it: its first move, its last, and when it entered the status it is in. An open
// card that has waited a minute in Open goes late by its timer, counted from when it entered Open, not from when it came
// in, so a card V1 had left waiting is late at once. A person finishes an open card.
module card_record {
  import temper.* from "./temper"

  type CardId = Id
  type CardStatus = Open | Late | Done
  type Row = { status: CardStatus, note: str, lates: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type BringInIn = { into: str, note: str, first_at: Time, last_at: Time, entered_at: Time }

  pure val record: RecordDecl = { name: "Card", status: "status" }
  pure val moves: List[MoveDecl[CardStatus]] = [
    { name: "bring_in", from: Imported },
    { name: "finish", from: Statuses([Open, Late]) },
    { name: "late", from: Statuses([Open]) },
  ]
  pure val status_timers: List[StatusTimer[CardStatus]] = [
    { name: "lateness", while_in: Open, after: seconds(60), fires: "late" },
  ]

  pure def bring_in_guard(i: BringInIn, c: Ctx): bool = require(i.into == "open" or i.into == "done", "A card comes in open or done.")
  pure def bring_in_apply(i: BringInIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: if (i.into == "done") Done else Open, note: i.note, lates: 0 },
    follow: [],
  }
  pure def finish_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def finish_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Done }, follow: [] }
  pure def late_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "A card goes late only by its timer.")
  pure def late_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Late, lates: t.lates + 1 }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module carried {
  import temper.* from "./temper"
  import card_record as card_record

  pure val statements: List[Statement] = [
    {
      decide: Permit,
      who: CallerPerson,
      what: MovesOf({ record: "Card", moves: ["bring_in", "finish", "late"] }),
      when: Always,
    },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Card", fields: AllFields }), when: Always },
  ]
}
