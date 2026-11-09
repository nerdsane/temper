// refused: VerifierNotShipped
module thing_record {
  import temper.* from "./temper"

  type ThingId = Id
  type Status = On | Off
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks
  pure val record: RecordDecl = { name: "Thing", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "go", from: Statuses([On]) }]
  pure def go_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def go_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [],
  }
}

module app {
  import temper.* from "./temper"
  import thing_record as thing_record
  pure val doors: List[DoorDecl] = [
    KeyDoor({ name: "k", place: InHeader("x-key") }),
    RouteDoor({ name: "in", path: "/in", verifier: "no_such_verifier", key: "k", move: "go" }), // here 52 naming no_such_verifier
  ]
}
