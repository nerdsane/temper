// The first version of a person's own app in scenarios/lists/approver.rs: the counter of checks/admission-binary/app.qnt,
// whose people may also propose and deploy a version of it and read its proposals, so a second can be proposed at all.
module counter_record {
  import temper.* from "./temper"

  type CounterId = Id
  type Phase = Counting | Stopped
  type Row = { phase: Phase, count: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type StartIn = { from_count: int }
  type BumpIn = { amount: int }

  pure val record: RecordDecl = { name: "Counter", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "start", from: FirstMove },
    { name: "bump", from: Statuses([Counting]) },
    { name: "stop", from: Statuses([Counting]) },
  ]

  pure def start_guard(i: StartIn, c: Ctx): bool = require(i.from_count >= 0, "A count starts at zero or more.")
  pure def start_apply(i: StartIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Counting, count: i.from_count }, follow: [] }
  pure def bump_guard(t: Row, i: BumpIn, c: Ctx): bool = require(i.amount > 0, "A bump adds something.")
  pure def bump_apply(t: Row, i: BumpIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, count: t.count + i.amount }, follow: [] }
  pure def stop_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def stop_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Stopped }, follow: [] }

  val count_stays_positive: bool = rule(every(counter_record_rows, counter => counter.count >= 0), "A count is never below zero.")
  // temper:generated begin
  // temper:generated end
}

module counter {
  import temper.* from "./temper"
  import counter_record as counter_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Counter", moves: ["start", "bump", "stop"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppPropose), when: Always },
    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppDeploy), when: Always },
    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppReadProposals), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
