// A relay, written for scenarios/suite: real Quint through the one loader, on the real machine. A runner sends a message
// to the desk its input names, and hears on the path it declares how the message ended. The desk is named by the caller,
// so a storm can name any desk, another app's or another tenant's included, and see where the message may go.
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

module relay {
  import temper.* from "./temper"
  import desk_record as desk_record
  import runner_record as runner_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Desk", moves: ["open_desk", "take"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Runner", moves: ["send_run", "run_landed", "run_turned"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Desk", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Runner", fields: AllFields }), when: Always },
  ]
}
