// A first app with a module: a move asks it, the node runs it off any handler, and its answer is the next move.

module order_record {
  import temper.* from "./temper"

  type OrderId = Id
  type Phase = Asked | Answered | Failed | Refused
  type Row = { phase: Phase, amount: int, answer: int }
  type Msg = NoMsgs
  // What a move asks of a module is that module's input as its contract declares it: here one number.
  type Ask = int
  type AskIn = { amount: int }
  type TookIn = { answer: int }

  pure val record: RecordDecl = { name: "Order", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "ask", from: FirstMove },
    { name: "took", from: Statuses([Asked]) },
    { name: "call_failed", from: Statuses([Asked]) },
    { name: "call_refused", from: Statuses([Asked]) },
  ]
  pure val doubles_paths: ModulePaths = {
    applied: ["took"], failed: ["call_failed"], unknown: [], refused: ["call_refused"],
  }

  pure def ask_guard(i: AskIn, c: Ctx): bool = true
  pure def ask_apply(i: AskIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked, amount: i.amount, answer: 0 },
    follow: [RunModule({ mod: "doubles", input: i.amount, paths: doubles_paths })],
  }
  pure def took_guard(t: Row, i: TookIn, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def took_apply(t: Row, i: TookIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Answered, answer: i.answer }, follow: [] }
  pure def call_failed_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def call_failed_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Failed }, follow: [] }
  pure def call_refused_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def call_refused_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Refused }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module orders {
  import temper.* from "./temper"
  import order_record as order_record

  type DoubleIn = int
  type DoubleOut = int
  pure val modules: List[ModuleDecl] = [
    { name: "doubles", source_hash: "71138b697d3b367b54f550643ccedac359554c0e6e2d182eaa62ebd4080b4c2b", form: PureModule, input: "DoubleIn", answer: "DoubleOut", constraints: [] },
  ]
  pure val roles: List[str] = ["owner"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppPropose), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppDeploy), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppGiveGrant), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppTakeGrant), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Order", moves: ["ask", "took", "call_failed", "call_refused"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Order", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
