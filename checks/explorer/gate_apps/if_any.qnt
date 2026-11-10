// Tickets that tell the desk watching them, if one is, for checks/48-explorer-follow-ons: a message to the record an optional id
// names, sent only while it names one (decision 146), as admission's explorer and prover read it. A nudge of a watched ticket
// tells its desk, so `no_desk_hears` is false on a run the explorer finds, and no proof of it may stand: a reading that never
// sent the message would leave every desk unheard. A nudge of a ticket no desk watches sends nothing and still happens, so
// `an_unwatched_ticket_is_never_nudged` is false on a run too: a reading that sent the message with no id would stop that
// nudge. Each nudge sends one message at most, so no run tells a ticket more often than it is nudged; every way a message
// ends has a path, so no run ends on a send with nowhere to go. It says nothing true of any real help desk.
module desk_record {
  import temper.* from "./temper"

  type DeskId = Id
  type DeskStatus = Open | Shut
  type Row = { status: DeskStatus, heard: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Desk", status: "status" }
  pure val moves: List[MoveDecl[DeskStatus]] = [
    { name: "open_desk", from: FirstMove },
    { name: "hear", from: Statuses([Open]) },
  ]

  pure def open_desk_guard(i: NoInput, c: Ctx): bool = true
  pure def open_desk_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open, heard: 0 }, follow: [] }
  pure def hear_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_message(c), "A desk hears of a ticket by a message.")
  pure def hear_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, heard: t.heard + 1 }, follow: [] }

  /// False: a nudge of a watched ticket tells its desk.
  val no_desk_hears: bool = rule(every(desk_record_rows, desk => desk.heard == 0), "No desk hears of a ticket.")
  // temper:generated begin
  // temper:generated end
}

module ticket_record {
  import temper.* from "./temper"
  import desk_record as desk_record

  type TicketId = Id
  type TicketStatus = Raised | Closed
  type Row = { status: TicketStatus, watcher: Opt[desk_record::DeskId], nudged: int, told: int, turned: int, lost: int }
  // A message is the move it asks of the desk, named as the desk's generated `Do` names it, so this is the desk's whole `Do`.
  type Msg = DoOpen_desk(NoInput) | DoHear(NoInput)
  type Ask = NoAsks
  type WatchIn = { desk: desk_record::DeskId }

  pure val record: RecordDecl = { name: "Ticket", status: "status" }
  pure val moves: List[MoveDecl[TicketStatus]] = [
    { name: "raise", from: FirstMove },
    { name: "watch", from: Statuses([Raised]) },
    { name: "nudge", from: Statuses([Raised]) },
    { name: "told", from: Statuses([Raised]) },
    { name: "turned", from: Statuses([Raised]) },
    { name: "lost", from: Statuses([Raised]) },
  ]
  // Every way a message may end goes somewhere, so a desk nobody opened refuses it onto a path of its own.
  pure val told_paths: Paths = { applied: Some("told"), failed: Some("lost"), unknown: Some("lost"), refused: Some("turned") }

  pure def raise_guard(i: NoInput, c: Ctx): bool = true
  pure def raise_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Raised, watcher: None, nudged: 0, told: 0, turned: 0, lost: 0 },
    follow: [],
  }
  pure def watch_guard(t: Row, i: WatchIn, c: Ctx): bool = true
  pure def watch_apply(t: Row, i: WatchIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, watcher: Some(i.desk) }, follow: [] }
  /// The desk watching the ticket hears of it, if one is.
  pure def nudge_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def nudge_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, nudged: t.nudged + 1 },
    follow: [SendToRecordIfAny({ to: t.watcher, msg: DoHear(Nothing), paths: told_paths })],
  }
  pure def told_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A ticket hears how its message ended.")
  pure def told_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, told: t.told + 1 }, follow: [] }
  pure def turned_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A ticket hears how its message ended.")
  pure def turned_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, turned: t.turned + 1 }, follow: [] }
  pure def lost_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A ticket hears how its message ended.")
  pure def lost_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, lost: t.lost + 1 }, follow: [] }

  /// False: a ticket no desk watches may still be nudged, and its nudge sends nothing.
  val an_unwatched_ticket_is_never_nudged: bool = rule(
    every(ticket_record_rows, ticket => ticket.watcher != None or ticket.nudged == 0),
    "A ticket no desk watches is never nudged.",
  )
  /// True: each nudge sends one message at most, and only its applied end tells the ticket. A message to a desk nobody
  /// opened is refused, and goes by its own path, which tells nothing.
  val told_at_most_once_a_nudge: bool = rule(
    every(ticket_record_rows, ticket => ticket.told <= ticket.nudged),
    "A ticket is told no more often than it is nudged.",
  )
  // temper:generated begin
  // temper:generated end
}

module if_any {
  import temper.* from "./temper"
  import desk_record as desk_record
  import ticket_record as ticket_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Desk", moves: ["open_desk", "hear"] }), when: Always },
    {
      decide: Permit,
      who: CallerPerson,
      what: MovesOf({ record: "Ticket", moves: ["raise", "watch", "nudge", "told", "turned", "lost"] }),
      when: Always,
    },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Desk", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Ticket", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
