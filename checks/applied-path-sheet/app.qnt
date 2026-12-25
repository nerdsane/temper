// The fixture of checks/49-applied-path-sheet (S-MODULE-06's reading, 29 November): admission's policy sheet lists each
// applied path whose from holds no status its run starts from, and refuses nothing for it.
// A Session is Seed's v83 session: its connect leaves it Connecting and runs the module, whose one applied path,
// answered, holds only from Acting, so an answer that comes while the session is still Connecting takes no applied path.
// Its refused and failed paths, gave_up, hold from Connecting. A Steady's ask leaves it Asked, and its applied path, done,
// holds from Asked, so the sheet lists nothing of it.
module session_record {
  import temper.* from "./temper"

  type SessionId = Id
  type Phase = Connecting | Acting | Done | GaveUp
  type Row = { phase: Phase, said: str }
  type Msg = NoMsgs
  type Ask = { n: int }
  type AskIn = { n: int }
  type ResultIn = { ok: bool, said: str }

  pure val record: RecordDecl = { name: "Session", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "connect", from: FirstMove },
    { name: "act", from: Statuses([Connecting]) },
    { name: "answered", from: Statuses([Acting]) },
    { name: "gave_up", from: Statuses([Connecting]) },
  ]
  pure val answer_paths: ModulePaths = { applied: ["answered"], failed: ["gave_up"], unknown: [], refused: ["gave_up"] }

  pure def connect_guard(i: AskIn, c: Ctx): bool = true
  pure def connect_apply(i: AskIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Connecting, said: "" },
    follow: [RunModule({ mod: "worker", input: { n: i.n }, paths: answer_paths })],
  }
  pure def act_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def act_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Acting }, follow: [] }
  pure def answered_guard(t: Row, i: ResultIn, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def answered_apply(t: Row, i: ResultIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Done, said: i.said }, follow: [] }
  pure def gave_up_guard(t: Row, i: ResultIn, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def gave_up_apply(t: Row, i: ResultIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: GaveUp, said: i.said }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module steady_record {
  import temper.* from "./temper"

  type SteadyId = Id
  type Phase = Asked | Done
  type Row = { phase: Phase, said: str }
  type Msg = NoMsgs
  type Ask = { n: int }
  type AskIn = { n: int }
  type ResultIn = { ok: bool, said: str }

  pure val record: RecordDecl = { name: "Steady", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "ask", from: FirstMove },
    { name: "done", from: Statuses([Asked]) },
  ]
  pure val answer_paths: ModulePaths = { applied: ["done"], failed: [], unknown: [], refused: [] }

  pure def ask_guard(i: AskIn, c: Ctx): bool = true
  pure def ask_apply(i: AskIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked, said: "" },
    follow: [RunModule({ mod: "worker", input: { n: i.n }, paths: answer_paths })],
  }
  pure def done_guard(t: Row, i: ResultIn, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def done_apply(t: Row, i: ResultIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Done, said: i.said }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module applied_path_sheet {
  import temper.* from "./temper"
  import session_record as session_record
  import steady_record as steady_record

  type WorkIn = { n: int }
  type WorkOut = { ok: bool, said: str }
  pure val modules: List[ModuleDecl] = [
    { name: "worker", source_hash: "79c45a3c2253bd9c098de6d25e031f9f75d7b71135056f087cfb3aa6f2798592", form: PureModule, input: "WorkIn", answer: "WorkOut", constraints: [] },
  ]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Session", moves: ["connect", "act", "answered", "gave_up"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Steady", moves: ["ask", "done"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
