// A ticket, written for scenarios/suite's inv_policy: real Quint through the one loader, on the real machine. A person
// opens a ticket and only an app closes one, so its policy lets a kind of caller other than a person make a move no
// person may, and lets a person make one no app may: a door asked of a move under any kind but the caller's own
// decides one of the two wrongly, whichever kind it takes.
module ticket_record {
  import temper.* from "./temper"

  type TicketId = Id
  type TicketStatus = Open | Closed
  type Row = { status: TicketStatus }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Ticket", status: "status" }
  pure val moves: List[MoveDecl[TicketStatus]] = [
    { name: "open_ticket", from: FirstMove },
    { name: "close_ticket", from: Statuses([Open]) },
  ]

  pure def open_ticket_guard(i: NoInput, c: Ctx): bool = true
  pure def open_ticket_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open }, follow: [] }
  pure def close_ticket_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_ticket_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Closed }, follow: [] }
}

module ticket {
  import temper.* from "./temper"
  import ticket_record as ticket_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Ticket", moves: ["open_ticket"] }), when: Always },
    { decide: Permit, who: CallerApp, what: MovesOf({ record: "Ticket", moves: ["close_ticket"] }), when: Always },
  ]
}
