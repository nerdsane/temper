// A desk whose take only a runner's message runs, and whose guard reads thirteen switches, so as a request it has 8,192
// assignments on each desk: within the 15,000 moves a search may try for one action, but two open desks' requests of
// it, every one of which the step refuses, use up the search a level before its rule breaks. A taken desk may be
// stamped, and its rule says a stamped desk is approved, which a runner's take, carrying approved false, then a stamp
// breaks. Admission refuses it, naming the rule, on a run that delivers the take: no request of take is offered, so
// the search's budget goes on moves that can run (t-v2-broken-rule-admitted). For checks/85-vacuity-and-seeds.
module desk_record {
  import temper.* from "./temper"

  type DeskId = Id
  type DeskStatus = Open | Taken
  type Row = { status: DeskStatus, approved: bool, stamped: bool, s1: bool, s2: bool, s3: bool, s4: bool, s5: bool, s6: bool, s7: bool, s8: bool, s9: bool, s10: bool, s11: bool, s12: bool }
  type Msg = NoMsgs
  type Ask = NoAsks
  type TakeIn = { approved: bool, s1: bool, s2: bool, s3: bool, s4: bool, s5: bool, s6: bool, s7: bool, s8: bool, s9: bool, s10: bool, s11: bool, s12: bool }

  pure val record: RecordDecl = { name: "Desk", status: "status" }
  pure val moves: List[MoveDecl[DeskStatus]] = [
    { name: "open_desk", from: FirstMove },
    { name: "take", from: Statuses([Open]) },
    { name: "stamp", from: Statuses([Taken]) },
  ]

  pure def open_desk_guard(i: NoInput, c: Ctx): bool = true
  pure def open_desk_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open, approved: false, stamped: false, s1: false, s2: false, s3: false, s4: false, s5: false, s6: false, s7: false, s8: false, s9: false, s10: false, s11: false, s12: false }, follow: [] }
  pure def take_guard(t: Row, i: TakeIn, c: Ctx): bool = require(by_message(c) and (i.approved or i.s1 or i.s2 or i.s3 or i.s4 or i.s5 or i.s6 or i.s7 or i.s8 or i.s9 or i.s10 or i.s11 or i.s12), "A desk takes what a message sends, approved or with a switch on.")
  pure def take_apply(t: Row, i: TakeIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Taken, approved: i.approved, s1: i.s1, s2: i.s2, s3: i.s3, s4: i.s4, s5: i.s5, s6: i.s6, s7: i.s7, s8: i.s8, s9: i.s9, s10: i.s10, s11: i.s11, s12: i.s12 }, follow: [] }
  pure def stamp_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def stamp_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, stamped: true }, follow: [] }

  val stamped_is_approved: bool = rule(every(desk_record_rows, desk => desk.stamped implies desk.approved), "A stamped desk is approved.")
  // temper:generated begin
  // temper:generated end
}

module runner_record {
  import temper.* from "./temper"
  import desk_record as desk_record

  type RunnerId = Id
  type RunnerStatus = Sent | Landed | Turned
  type Row = { status: RunnerStatus, desk: desk_record::DeskId }
  type Msg = DoTake({ approved: bool, s1: bool, s2: bool, s3: bool, s4: bool, s5: bool, s6: bool, s7: bool, s8: bool, s9: bool, s10: bool, s11: bool, s12: bool })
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
    follow: [SendToRecord({ to: i.desk, msg: DoTake({ approved: false, s1: true, s2: false, s3: false, s4: false, s5: false, s6: false, s7: false, s8: false, s9: false, s10: false, s11: false, s12: false }), paths: ended })],
  }
  pure def run_landed_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A runner lands by how its message ended.")
  pure def run_landed_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Landed }, follow: [] }
  pure def run_turned_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A runner turns back by how its message ended.")
  pure def run_turned_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Turned }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module desk {
  import temper.* from "./temper"
  import desk_record as desk_record
  import runner_record as runner_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Desk", moves: ["open_desk", "take", "stamp"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Runner", moves: ["send_run", "run_landed", "run_turned"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
