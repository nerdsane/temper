// refused: MoveValueNotLiteral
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
  type Msg = DoNothingDeclared({ a: int })
  type Ask = NoAsks
  type GoIn = { amount: int, note: str, whom: ThingId }
  pure val record: RecordDecl = { name: "Thing", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "go", from: Statuses([On]) }]
  pure def go_guard(t: Row, i: GoIn, c: Ctx): bool = true
  pure def go_apply(t: Row, i: GoIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [SendToRecord({ to: t.other, msg: DoNothingDeclared({ a: 1 }), paths: no_paths })], // here 47 naming DoNothingDeclared
  }
}

module app {
  import temper.* from "./temper"
  import thing_record as thing_record
}
