// A rule that adds and takes away two durations a record holds, as a guard may: a lambda's parameter is typed by the call
// it is passed to only after its body, so the sum inside `every` is of durations, not integers.
// `ill-typed/op_iadd_two_texts_in_a_rule.qnt` holds that a rule still sums no more kinds than a guard does.
module card_record {
  import temper.* from "./temper"

  type CardId = Id
  type CardStatus = | Open
  type Row = { status: CardStatus, wait: Millis, step: Millis }
  type Msg = NoMsgs
  type Ask = NoAsks
  type OpenIn = { wait: Millis }

  pure val record: RecordDecl = { name: "Card", status: "status" }
  pure val moves: List[MoveDecl[CardStatus]] = [{ name: "open", from: FirstMove }]

  // A guard's sum of durations through a fold from seconds(0) types too, as the queue settles its lambda's sum.
  pure def open_guard(i: OpenIn, c: Ctx): bool =
    require([i.wait, seconds(1)].foldl(seconds(0), (total, one) => total + one) > i.wait, "A wait grows by a second.")
  pure def open_apply(i: OpenIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Open, wait: i.wait, step: seconds(1) },
    follow: [],
  }

  val a_step_never_shortens_a_wait: bool =
    rule(every(card_record_rows, card => card.wait + card.step - card.step <= card.wait + card.step), "A step never shortens a wait.")
  // temper:generated begin
  // temper:generated end
}

module app {
  import temper.* from "./temper"
  import card_record as card_record
}
