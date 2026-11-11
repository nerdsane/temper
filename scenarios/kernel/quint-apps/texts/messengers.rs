//! Byte for byte the file scenarios/kernel/quint-apps/texts/messengers.qnt.

pub const TEXT: &str = r####"// Two senders of two types and the desk each sends to, written for scenarios/kernel/quint-apps: real Quint through the one loader,
// on the real machine. It says nothing true of any real office. A runner and a courier are records of two types, so one id may
// name one of each, each in an actor of its own, and each reaches the desk only by a message, whose end comes back to it on the
// path it declares.
module desk_record {
  import temper.* from "./temper"

  type DeskId = Id
  type DeskStatus = Open | Shut
  type Row = { status: DeskStatus, taken: int, last_from: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type TakeIn = { from: str }

  pure val record: RecordDecl = { name: "Desk", status: "status" }
  pure val moves: List[MoveDecl[DeskStatus]] = [
    { name: "open_desk", from: FirstMove },
    { name: "take", from: Statuses([Open]) },
  ]

  pure def open_desk_guard(i: NoInput, c: Ctx): bool = true
  pure def open_desk_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open, taken: 0, last_from: "" }, follow: [] }
  pure def take_guard(t: Row, i: TakeIn, c: Ctx): bool = require(by_message(c), "A desk takes what is sent by a message.")
  pure def take_apply(t: Row, i: TakeIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, taken: t.taken + 1, last_from: i.from }, follow: [] }
}

module runner_record {
  import temper.* from "./temper"
  import desk_record as desk_record

  type RunnerId = Id
  type RunnerStatus = Sent | Landed | Turned
  type Row = { status: RunnerStatus, desk: desk_record::DeskId }
  type Msg = DoTake({ from: str })
  type Ask = NoAsks
  type SendIn = { desk: desk_record::DeskId }

  pure val record: RecordDecl = { name: "Runner", status: "status" }
  pure val moves: List[MoveDecl[RunnerStatus]] = [
    { name: "send_run", from: FirstMove },
    { name: "run_landed", from: Statuses([Sent]) },
    { name: "run_turned", from: Statuses([Sent]) },
  ]
  pure val ended: Paths = { applied: Some("run_landed"), failed: Some("run_turned"), unknown: Some("run_turned"), refused: Some("run_turned") }

  pure def send_run_guard(i: SendIn, c: Ctx): bool = true
  pure def send_run_apply(i: SendIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Sent, desk: i.desk },
    follow: [SendToRecord({ to: i.desk, msg: DoTake({ from: "a runner" }), paths: ended })],
  }
  pure def run_landed_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A runner lands by how its message ended.")
  pure def run_landed_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Landed }, follow: [] }
  pure def run_turned_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A runner turns back by how its message ended.")
  pure def run_turned_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Turned }, follow: [] }
}

module courier_record {
  import temper.* from "./temper"
  import desk_record as desk_record

  type CourierId = Id
  type CourierStatus = Sent | Landed | Turned
  type Row = { status: CourierStatus, desk: desk_record::DeskId }
  type Msg = DoTake({ from: str })
  type Ask = NoAsks
  type SendIn = { desk: desk_record::DeskId }

  pure val record: RecordDecl = { name: "Courier", status: "status" }
  pure val moves: List[MoveDecl[CourierStatus]] = [
    { name: "send_post", from: FirstMove },
    { name: "post_landed", from: Statuses([Sent]) },
    { name: "post_turned", from: Statuses([Sent]) },
  ]
  pure val ended: Paths = { applied: Some("post_landed"), failed: Some("post_turned"), unknown: Some("post_turned"), refused: Some("post_turned") }

  pure def send_post_guard(i: SendIn, c: Ctx): bool = true
  pure def send_post_apply(i: SendIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Sent, desk: i.desk },
    follow: [SendToRecord({ to: i.desk, msg: DoTake({ from: "a courier" }), paths: ended })],
  }
  pure def post_landed_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A courier lands by how its message ended.")
  pure def post_landed_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Landed }, follow: [] }
  pure def post_turned_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A courier turns back by how its message ended.")
  pure def post_turned_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Turned }, follow: [] }
}

module messengers {
  import temper.* from "./temper"
  import desk_record as desk_record
  import runner_record as runner_record
  import courier_record as courier_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Desk", moves: ["open_desk", "take"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Runner", moves: ["send_run", "run_landed", "run_turned"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Courier", moves: ["send_post", "post_landed", "post_turned"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Desk", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Runner", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Courier", fields: AllFields }), when: Always },
  ]
}
"####;
