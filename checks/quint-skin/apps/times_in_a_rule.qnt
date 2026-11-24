// A rule that orders two times a record holds, as a guard may (Axia's report, a Forum post): a lambda's parameter
// is typed by the call it is passed to only after its body, so the ordering inside `every` is between times, not
// integers. `ill-typed/op_ilte_two_texts_in_a_rule.qnt` holds that a rule still orders no more kinds than a guard does.
module card_record {
  import temper.* from "./temper"

  type CardId = Id
  type CardStatus = | Open
  type Row = { status: CardStatus, said_at: Time, heard_at: Time }
  type Msg = NoMsgs
  type Ask = NoAsks
  type OpenIn = { said_at: Time }

  pure val record: RecordDecl = { name: "Card", status: "status" }
  pure val moves: List[MoveDecl[CardStatus]] = [{ name: "open", from: FirstMove }]

  pure def open_guard(i: OpenIn, c: Ctx): bool = require(i.said_at <= c.now, "A card is not said after now.")
  pure def open_apply(i: OpenIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Open, said_at: i.said_at, heard_at: c.now },
    follow: [],
  }

  val never_heard_before_it_is_said: bool =
    rule(every(card_record_rows, card => card.said_at <= card.heard_at), "A card is never heard before it is said.")
  // temper:generated begin
  // temper:generated end
}

module app {
  import temper.* from "./temper"
  import card_record as card_record
}
