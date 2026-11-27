// A guarded counter, written for scenarios/suite: real Quint through the one loader, on the real machine. A person starts
// and bumps it, and only a holder of the role "stopper" stops it, so its policy reads a grant: a node decides any of its
// moves only under what it has heard of its app's control actor's log (S-POLICY-04), and a start of one of its counters
// on a node that has heard nothing of that log yet waits for it (S-CLUSTER-03).
module guarded_record {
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
  // temper:generated begin
  // temper:generated end
}

module guarded {
  import temper.* from "./temper"
  import guarded_record as guarded_record

  pure val roles: List[str] = ["stopper"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Counter", moves: ["start", "bump"] }), when: Always },
    { decide: Permit, who: HasRole("stopper"), what: MovesOf({ record: "Counter", moves: ["stop"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Counter", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
