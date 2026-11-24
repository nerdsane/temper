// `checks/48-explorer-imported-times`: a card comes in only by its import action, with the times V1 kept of it, and a
// rule says a card's first move is never after its last. Production refuses an import whose times are out of order
// before its step (the kernel's `move_of`), so no card breaks the rule, and admission must not reject the app on a run
// production would refuse, nor leave the rule unproven for want of the order production holds it to.
module card_record {
  import temper.* from "./temper"

  type CardId = Id
  type CardStatus = | Open
  type Row = { status: CardStatus, note: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type BringInIn = { note: str, first_at: Time, last_at: Time, entered_at: Time }

  pure val record: RecordDecl = { name: "Card", status: "status" }
  pure val moves: List[MoveDecl[CardStatus]] = [{ name: "bring_in", from: Imported }]

  // Reads now, so the explorer draws each imported time from around now, independently: an out-of-order pair is one
  // of its picks, as an import production would refuse.
  pure def bring_in_guard(i: BringInIn, c: Ctx): bool = require(i.first_at <= c.now, "A card's first move is not after now.")
  pure def bring_in_apply(i: BringInIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open, note: i.note }, follow: [] }

  /// Holds of every import production takes: the kernel refuses one whose first move is after its last.
  val first_move_is_never_after_the_last: bool =
    rule(every(card_record_rows, card => created_at(card) <= updated_at(card)), "A card's first move is never after its last.")
  // temper:generated begin
  // temper:generated end
}

module app {
  import temper.* from "./temper"
  import card_record as card_record
}
