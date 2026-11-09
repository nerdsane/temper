// ill-typed: type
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
}

module app {
  import temper.* from "./temper"
  import thing_record as thing_record
  pure val statements: List[Statement] = [{ decide: Permit, who: CallerAgentOfKind(1), what: MovesOf({ record: "Thing", moves: [] }), when: Always }]
}
