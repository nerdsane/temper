//! Byte for byte the file scenarios/kernel/quint-apps/texts/errands.qnt.

pub const TEXT: &str = r####"// An errand and the desk it is sent to, written for scenarios/kernel/quint-apps and docs/first-run: real Quint through the one
// loader, on the real machine. It says nothing true of any real office. A desk is an actor of its own and an errand another, so an
// errand reaches a desk only by a message, whose end comes back to the errand on the path it declares. A desk tidies itself by a
// timer of its own, which comes due with nothing asking.
module desk_record {
  import temper.* from "./temper"

  type DeskId = Id
  type DeskStatus = Open | Shut
  type Row = { status: DeskStatus, taken: int, last_from: str, tidied: bool }
  type Msg = NoMsgs
  type Ask = NoAsks
  type TakeIn = { from: str }

  pure val record: RecordDecl = { name: "Desk", status: "status" }
  pure val moves: List[MoveDecl[DeskStatus]] = [
    { name: "open_desk", from: FirstMove },
    { name: "take", from: Statuses([Open]) },
    { name: "tidy", from: Statuses([Open]) },
    { name: "shut", from: Statuses([Open]) },
  ]
  pure val timers: List[TimerDecl] = [
    { name: "tidying", fires: "tidy", when: WaitFor(seconds(20)) },
  ]

  pure def open_desk_guard(i: NoInput, c: Ctx): bool = true
  pure def open_desk_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Open, taken: 0, last_from: "", tidied: false },
    follow: [ArmTimer({ timer: "tidying", input: DoTidy(Nothing) })],
  }
  pure def take_guard(t: Row, i: TakeIn, c: Ctx): bool = require(by_message(c), "A desk takes an errand by a message.")
  pure def take_apply(t: Row, i: TakeIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, taken: t.taken + 1, last_from: i.from }, follow: [] }
  pure def tidy_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "A desk tidies by its timer.")
  pure def tidy_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, tidied: true }, follow: [] }
  pure def shut_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def shut_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Shut }, follow: [] }
}

module errand_record {
  import temper.* from "./temper"
  import desk_record as desk_record

  type ErrandId = Id
  type ErrandStatus = Sent | Landed | Turned
  type Row = { status: ErrandStatus, desk: desk_record::DeskId }
  type Msg = DoTake({ from: str })
  type Ask = NoAsks
  type SendIn = { desk: desk_record::DeskId }

  pure val record: RecordDecl = { name: "Errand", status: "status" }
  pure val moves: List[MoveDecl[ErrandStatus]] = [
    { name: "send", from: FirstMove },
    { name: "landed", from: Statuses([Sent]) },
    { name: "turned", from: Statuses([Sent]) },
  ]
  pure val ended: Paths = { applied: Some("landed"), failed: Some("turned"), unknown: Some("turned"), refused: Some("turned") }

  pure def send_guard(i: SendIn, c: Ctx): bool = true
  pure def send_apply(i: SendIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Sent, desk: i.desk },
    follow: [SendToRecord({ to: i.desk, msg: DoTake({ from: "an errand" }), paths: ended })],
  }
  pure def landed_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "An errand lands by how its message ended.")
  pure def landed_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Landed }, follow: [] }
  pure def turned_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "An errand turns back by how its message ended.")
  pure def turned_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Turned }, follow: [] }
}

module errands {
  import temper.* from "./temper"
  import desk_record as desk_record
  import errand_record as errand_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Desk", moves: ["open_desk", "take", "tidy", "shut"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Errand", moves: ["send", "landed", "turned"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Desk", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Errand", fields: AllFields }), when: Always },
  ]
}
"####;
