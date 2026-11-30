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
  type Msg = NoMsgs
  type Ask = NoAsks
  type GoIn = { amount: int, note: str, whom: ThingId }
  pure val record: RecordDecl = { name: "Thing", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "go", from: Statuses([On]) }, { name: "stop", from: Statuses([On]) }]
  pure val timers: List[TimerDecl] = [{ name: "later", fires: "stop", when: WaitFor(hours(1)) }]
  pure def stop_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def stop_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def go_guard(t: Row, i: GoIn, c: Ctx): bool = true
  pure def go_apply(t: Row, i: GoIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [ArmTimer({ timer: "later", input: DoGo({ amount: 1, note: "n", whom: t.other }) })], // here 14 naming go
  }
}

module app {
  import temper.* from "./temper"
  import thing_record as thing_record
}
