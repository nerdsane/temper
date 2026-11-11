//! Byte for byte the file scenarios/kernel/quint-apps/texts/watchers.qnt.

pub const TEXT: &str = r####"// Tickets that tell the desk watching them, if one is, written for scenarios/kernel/quint-apps: real Quint through the one loader,
// on the real machine. It says nothing true of any real help desk. A ticket names the desk that watches it, or none. A nudge tells
// that desk by a message, sent only while the ticket names one and to the desk it names, and how the message ended comes back to the
// ticket on the path it declares. A nudge of a ticket no desk watches sends nothing, and the count it asks for by an intent comes
// either way. Passing a ticket on tells the desk that watched it before the move, if one did, and not the one it is passed to.
module desk_record {
  import temper.* from "./temper"

  type DeskId = Id
  type DeskStatus = Open | Shut
  type Row = { status: DeskStatus, heard: int, last_from: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type HearIn = { from: str }

  pure val record: RecordDecl = { name: "Desk", status: "status" }
  pure val moves: List[MoveDecl[DeskStatus]] = [
    { name: "open_desk", from: FirstMove },
    { name: "hear", from: Statuses([Open]) },
    { name: "shut", from: Statuses([Open]) },
  ]

  pure def open_desk_guard(i: NoInput, c: Ctx): bool = true
  pure def open_desk_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open, heard: 0, last_from: "" }, follow: [] }
  pure def hear_guard(t: Row, i: HearIn, c: Ctx): bool = require(by_message(c), "A desk hears of a ticket by a message.")
  pure def hear_apply(t: Row, i: HearIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, heard: t.heard + 1, last_from: i.from },
    follow: [],
  }
  pure def shut_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def shut_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Shut }, follow: [] }
}

module ticket_record {
  import temper.* from "./temper"
  import desk_record as desk_record

  type TicketId = Id
  type TicketStatus = Raised | Closed
  type Row = { status: TicketStatus, watcher: Opt[desk_record::DeskId], nudged: int, counted: int, told: int, turned: int, lost: int }
  // A message is the move it asks of the desk, named as the desk's generated `Do` names it. Quint keeps one name for each
  // variant across a file's modules, so this sum is the desk's whole `Do`. The loader reads what each send names, never this.
  type Msg = DoOpen_desk(NoInput) | DoHear({ from: str }) | DoShut(NoInput)
  type Ask = NoAsks
  type WatchIn = { desk: desk_record::DeskId }

  pure val record: RecordDecl = { name: "Ticket", status: "status" }
  pure val moves: List[MoveDecl[TicketStatus]] = [
    { name: "raise", from: FirstMove },
    { name: "watch", from: Statuses([Raised]) },
    { name: "unwatch", from: Statuses([Raised]) },
    { name: "nudge", from: Statuses([Raised]) },
    { name: "pass_on", from: Statuses([Raised]) },
    { name: "count", from: Statuses([Raised]) },
    { name: "told", from: Statuses([Raised]) },
    { name: "turned", from: Statuses([Raised]) },
    { name: "lost", from: Statuses([Raised]) },
    { name: "close", from: Statuses([Raised]) },
  ]
  pure val told_paths: Paths = { applied: Some("told"), failed: Some("lost"), unknown: Some("lost"), refused: Some("turned") }

  pure def raise_guard(i: NoInput, c: Ctx): bool = true
  pure def raise_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Raised, watcher: None, nudged: 0, counted: 0, told: 0, turned: 0, lost: 0 },
    follow: [],
  }
  pure def watch_guard(t: Row, i: WatchIn, c: Ctx): bool = true
  pure def watch_apply(t: Row, i: WatchIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, watcher: Some(i.desk) }, follow: [] }
  pure def unwatch_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def unwatch_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, watcher: None }, follow: [] }
  /// The desk watching the ticket hears of it, if one is, and the count comes either way.
  pure def nudge_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def nudge_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, nudged: t.nudged + 1 },
    follow: [
      SendToRecordIfAny({ to: t.watcher, msg: DoHear({ from: "a nudge" }), paths: told_paths }),
      Intent(DoCount(Nothing)),
    ],
  }
  /// The desk that watched the ticket before this move hears it was passed on, if one did, and the desk it goes to hears nothing yet.
  pure def pass_on_guard(t: Row, i: WatchIn, c: Ctx): bool = true
  pure def pass_on_apply(t: Row, i: WatchIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, watcher: Some(i.desk) },
    follow: [SendToRecordIfAny({ to: t.watcher, msg: DoHear({ from: "a hand-over" }), paths: told_paths })],
  }
  pure def count_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_intent(c), "A ticket counts its nudges by its own intent.")
  pure def count_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, counted: t.counted + 1 }, follow: [] }
  pure def told_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A ticket hears how its message ended.")
  pure def told_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, told: t.told + 1 }, follow: [] }
  pure def turned_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A ticket hears how its message ended.")
  pure def turned_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, turned: t.turned + 1 }, follow: [] }
  pure def lost_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A ticket hears how its message ended.")
  pure def lost_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, lost: t.lost + 1 }, follow: [] }
  pure def close_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Closed }, follow: [] }
}

module watchers {
  import temper.* from "./temper"
  import desk_record as desk_record
  import ticket_record as ticket_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Desk", moves: ["open_desk", "hear", "shut"] }), when: Always },
    {
      decide: Permit,
      who: CallerPerson,
      what: MovesOf({
        record: "Ticket",
        moves: ["raise", "watch", "unwatch", "nudge", "pass_on", "count", "told", "turned", "lost", "close"],
      }),
      when: Always,
    },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Desk", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Ticket", fields: AllFields }), when: Always },
  ]
}
"####;
