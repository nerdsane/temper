// refused: FollowOnNotLiteral
module desk_record {
  import temper.* from "./temper"

  type DeskId = Id
  type DeskStatus = Open | Shut
  type Row = { status: DeskStatus }
  type Msg = NoMsgs
  type Ask = NoAsks
  pure val record: RecordDecl = { name: "Desk", status: "status" }
  pure val moves: List[MoveDecl[DeskStatus]] = [{ name: "open_desk", from: FirstMove }, { name: "hear", from: Statuses([Open]) }]
  pure def open_desk_guard(i: NoInput, c: Ctx): bool = true
  pure def open_desk_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open }, follow: [] }
  pure def hear_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def hear_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
}

module ticket_record {
  import temper.* from "./temper"
  import desk_record as desk_record

  type TicketId = Id
  type TicketStatus = Raised | Closed
  type Row = { status: TicketStatus, watcher: Opt[desk_record::DeskId] }
  type Msg = DoOpen_desk(NoInput) | DoHear(NoInput)
  type Ask = NoAsks
  pure val record: RecordDecl = { name: "Ticket", status: "status" }
  pure val moves: List[MoveDecl[TicketStatus]] = [{ name: "raise", from: FirstMove }, { name: "nudge", from: Statuses([Raised]) }]
  pure def raise_guard(i: NoInput, c: Ctx): bool = true
  pure def raise_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Raised, watcher: None }, follow: [] }
  pure def nudge_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def nudge_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: if (t.status == Raised) [
      SendToRecordIfAny({ to: t.watcher, msg: DoHear(Nothing), paths: no_paths }), // here 7 naming SendToRecordIfAny
    ] else [],
  }
}

module app {
  import temper.* from "./temper"
  import desk_record as desk_record
  import ticket_record as ticket_record
}
