// The fixture of checks/49-module-candidates (S-MODULE-06, decision 191 (g)): each outcome of a module call names an ordered
// list of candidate moves, and the first whose guard holds over the result is taken. A Job's module answers whether it
// worked, and its answer's two candidates are done, guarded on success, and failed, guarded on failure, so a failed
// result takes the app's own failed move. A Probe's first candidate's guard holds but no statement permits it, and its
// second is not taken. A Picky's two candidates each want another answer than the one it gets, so nothing moves. A
// Single names one move for its answer, as a one-move list reads: a failure its guard refuses moves nothing.
module job_record {
  import temper.* from "./temper"

  type JobId = Id
  type Phase = Asked | Done | Failed
  type Row = { phase: Phase, said: str }
  type Msg = NoMsgs
  type Ask = { n: int }
  type AskIn = { n: int }
  type ResultIn = { ok: bool, said: str }

  pure val record: RecordDecl = { name: "Job", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "ask", from: FirstMove },
    { name: "done", from: Statuses([Asked]) },
    { name: "failed", from: Statuses([Asked]) },
  ]
  pure val worked_or_not: ModulePaths = { applied: ["done", "failed"], failed: [], unknown: [], refused: [] }

  pure def ask_guard(i: AskIn, c: Ctx): bool = true
  pure def ask_apply(i: AskIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked, said: "" },
    follow: [RunModule({ mod: "worker", input: { n: i.n }, paths: worked_or_not })],
  }
  pure def done_guard(t: Row, i: ResultIn, c: Ctx): bool = and {
    require(by_module_answer(c), "Only the module's answer ends it."),
    require(i.ok, "Done takes a result that worked."),
  }
  pure def done_apply(t: Row, i: ResultIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Done, said: i.said }, follow: [] }
  pure def failed_guard(t: Row, i: ResultIn, c: Ctx): bool = and {
    require(by_module_answer(c), "Only the module's answer ends it."),
    require(not(i.ok), "Failed takes a result that did not work."),
  }
  pure def failed_apply(t: Row, i: ResultIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Failed, said: i.said }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module probe_record {
  import temper.* from "./temper"

  type ProbeId = Id
  type Phase = Asked | Forbidden | Fallen
  type Row = { phase: Phase, said: str }
  type Msg = NoMsgs
  type Ask = { n: int }
  type AskIn = { n: int }
  type ResultIn = { ok: bool, said: str }

  pure val record: RecordDecl = { name: "Probe", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "ask", from: FirstMove },
    { name: "forbidden", from: Statuses([Asked]) },
    { name: "fallback", from: Statuses([Asked]) },
  ]
  pure val first_is_refused: ModulePaths = { applied: ["forbidden", "fallback"], failed: [], unknown: [], refused: [] }

  pure def ask_guard(i: AskIn, c: Ctx): bool = true
  pure def ask_apply(i: AskIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked, said: "" },
    follow: [RunModule({ mod: "worker", input: { n: i.n }, paths: first_is_refused })],
  }
  pure def forbidden_guard(t: Row, i: ResultIn, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def forbidden_apply(t: Row, i: ResultIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Forbidden, said: i.said }, follow: [] }
  pure def fallback_guard(t: Row, i: ResultIn, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def fallback_apply(t: Row, i: ResultIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Fallen, said: i.said }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module picky_record {
  import temper.* from "./temper"

  type PickyId = Id
  type Phase = Asked | TookA | TookB
  type Row = { phase: Phase, said: str }
  type Msg = NoMsgs
  type Ask = { n: int }
  type AskIn = { n: int }
  type ResultIn = { ok: bool, said: str }

  pure val record: RecordDecl = { name: "Picky", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "ask", from: FirstMove },
    { name: "take_a", from: Statuses([Asked]) },
    { name: "take_b", from: Statuses([Asked]) },
  ]
  pure val a_or_b: ModulePaths = { applied: ["take_a", "take_b"], failed: [], unknown: [], refused: [] }

  pure def ask_guard(i: AskIn, c: Ctx): bool = true
  pure def ask_apply(i: AskIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked, said: "" },
    follow: [RunModule({ mod: "worker", input: { n: i.n }, paths: a_or_b })],
  }
  pure def take_a_guard(t: Row, i: ResultIn, c: Ctx): bool = and {
    require(by_module_answer(c), "Only the module's answer ends it."),
    require(i.said == "a", "Take a wants a."),
  }
  pure def take_a_apply(t: Row, i: ResultIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: TookA, said: i.said }, follow: [] }
  pure def take_b_guard(t: Row, i: ResultIn, c: Ctx): bool = and {
    require(by_module_answer(c), "Only the module's answer ends it."),
    require(i.said == "b", "Take b wants b."),
  }
  pure def take_b_apply(t: Row, i: ResultIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: TookB, said: i.said }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module single_record {
  import temper.* from "./temper"

  type SingleId = Id
  type Phase = Asked | Done
  type Row = { phase: Phase, said: str }
  type Msg = NoMsgs
  type Ask = { n: int }
  type AskIn = { n: int }
  type ResultIn = { ok: bool, said: str }

  pure val record: RecordDecl = { name: "Single", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "ask", from: FirstMove },
    { name: "done_only", from: Statuses([Asked]) },
  ]
  pure val one_move: ModulePaths = { applied: ["done_only"], failed: [], unknown: [], refused: [] }

  pure def ask_guard(i: AskIn, c: Ctx): bool = true
  pure def ask_apply(i: AskIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked, said: "" },
    follow: [RunModule({ mod: "worker", input: { n: i.n }, paths: one_move })],
  }
  pure def done_only_guard(t: Row, i: ResultIn, c: Ctx): bool = and {
    require(by_module_answer(c), "Only the module's answer ends it."),
    require(i.ok, "Done only takes a result that worked."),
  }
  pure def done_only_apply(t: Row, i: ResultIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Done, said: i.said }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module candidates {
  import temper.* from "./temper"
  import job_record as job_record
  import probe_record as probe_record
  import picky_record as picky_record
  import single_record as single_record

  type WorkIn = { n: int }
  type WorkOut = { ok: bool, said: str }
  pure val modules: List[ModuleDecl] = [
    { name: "worker", source_hash: "4f1b2c0d8a9e7f6b5c4d3e2f1a0b9c8d7e6f5a4b3c2d1e0f9a8b7c6d5e4f3a2b", form: PureModule, input: "WorkIn", answer: "WorkOut", constraints: [] },
  ]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Job", moves: ["ask", "done", "failed"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Probe", moves: ["ask", "fallback"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Picky", moves: ["ask", "take_a", "take_b"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Single", moves: ["ask", "done_only"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
