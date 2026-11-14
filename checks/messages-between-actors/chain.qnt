// One record whose moves ask later moves of it by intents, each run by the one before it (S-WORK-05: "every effect on a
// record of its own actor that the spec declares as a later move ... is an intent in the move's commit"): a start by
// request asks the step, and the step, which that intent runs, asks the finish. Only the authored part is here: the check
// writes the marked part as an authoring tool would, and then the one loader reads it.
module chain_record {
  import temper.* from "./temper"

  type ChainId = Id
  type Status = Idle | Started | Stepped | Done
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Chain", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "start", from: Statuses([Idle]) },
    { name: "step", from: Statuses([Started]) },
    { name: "finish", from: Statuses([Stepped]) },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Idle }, follow: [] }
  pure def start_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_request(c), "A caller starts a chain.")
  pure def start_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Started },
    follow: [Intent(DoStep(Nothing))],
  }
  pure def step_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_intent(c), "The start's intent steps a chain.")
  pure def step_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Stepped },
    follow: [Intent(DoFinish(Nothing))],
  }
  pure def finish_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_intent(c), "The step's intent finishes a chain.")
  pure def finish_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Done }, follow: [] }
}

module chain {
  import temper.* from "./temper"
  import chain_record as chain_record
}
