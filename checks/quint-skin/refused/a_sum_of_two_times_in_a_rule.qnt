// refused: TypeMismatch
module thing_record {
  import temper.* from "./temper"

  type ThingId = Id
  type Status = On | Off
  type Row = {
    status: Status,
    count: int,
    label: str,
    tags: Set[str],
    items: List[int],
    table: str -> int,
    flag: bool,
    moment: Time,
    gap: Millis,
    owner: User,
    maybe: Opt[int],
    other: ThingId,
  }
  type Msg = NoMsgs
  type Ask = NoAsks
  type GoIn = { amount: int, note: str, whom: ThingId }
  pure val record: RecordDecl = { name: "Thing", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "go", from: Statuses([On]) }]
  pure def go_guard(t: Row, i: GoIn, c: Ctx): bool = true
  pure def go_apply(t: Row, i: GoIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [],
  }

  // A rule sums what a guard does: its lambda's parameter is typed after its body, and two times are still refused, though
  // an ordering of them stands. Quint takes it (a time is an integer to Quint), so it is v2's own refusal, held here.
  val moments_summed: bool = rule(every(thing_record_rows, thing => thing.moment + thing.moment >= thing.moment), "It holds.") // here 69
  // temper:generated begin
  // temper:generated end
}

module app {
  import temper.* from "./temper"
  import thing_record as thing_record
}
