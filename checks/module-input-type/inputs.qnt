// The fixture of checks/49-module-input-type (DST findings 195): what a module call gives its module is of the
// contract's input type. A Wrapped record asks two things, so its Ask is a sum of one variant each, and its module
// call's input is the variant whose payload is the contract's input record; a Plain record's Ask is that record itself.
// Each one's call must give the module its declared input, n.
module wrapped_record {
  import temper.* from "./temper"

  type WrappedId = Id
  type Phase = Asked | Done
  type Row = { phase: Phase }
  type Msg = NoMsgs
  type Ask = AskWork({ n: int }) | AskNothing({ why: str })
  type AskIn = { n: int }
  type ResultIn = { answer: int }

  pure val record: RecordDecl = { name: "Wrapped", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "ask", from: FirstMove },
    { name: "done", from: Statuses([Asked]) },
  ]
  pure val to_done: ModulePaths = { applied: ["done"], failed: [], unknown: [], refused: [] }

  pure def ask_guard(i: AskIn, c: Ctx): bool = true
  pure def ask_apply(i: AskIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked },
    follow: [RunModule({ mod: "worker", input: AskWork({ n: i.n }), paths: to_done })],
  }
  pure def done_guard(t: Row, i: ResultIn, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def done_apply(t: Row, i: ResultIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Done }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module plain_record {
  import temper.* from "./temper"

  type PlainId = Id
  type Phase = Asked | Done
  type Row = { phase: Phase }
  type Msg = NoMsgs
  type Ask = { n: int }
  type AskIn = { n: int }
  type ResultIn = { answer: int }

  pure val record: RecordDecl = { name: "Plain", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "ask", from: FirstMove },
    { name: "done", from: Statuses([Asked]) },
  ]
  pure val to_done: ModulePaths = { applied: ["done"], failed: [], unknown: [], refused: [] }

  pure def ask_guard(i: AskIn, c: Ctx): bool = true
  pure def ask_apply(i: AskIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked },
    follow: [RunModule({ mod: "worker", input: { n: i.n }, paths: to_done })],
  }
  pure def done_guard(t: Row, i: ResultIn, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def done_apply(t: Row, i: ResultIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Done }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module inputs {
  import temper.* from "./temper"
  import wrapped_record as wrapped_record
  import plain_record as plain_record

  type WorkIn = { n: int }
  type WorkOut = int
  pure val modules: List[ModuleDecl] = [
    { name: "worker", source_hash: "429866830aa2fb23284cd98cc98e79510398436e60299eea3c0c9481ddc31e8b", form: PureModule, input: "WorkIn", answer: "WorkOut", constraints: [] },
  ]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Wrapped", moves: ["ask", "done"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Plain", moves: ["ask", "done"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
