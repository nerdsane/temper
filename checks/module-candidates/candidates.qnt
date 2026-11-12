// The fixture of checks/49-module-candidates (S-MODULE-06, decision 191 (g)): each outcome of a module call names an ordered
// list of candidate moves, and the first whose guard holds over the result is taken. A Job's module answers whether it
// worked, and its answer's two candidates are done, guarded on success, and failed, guarded on failure, so a failed
// result takes the app's own failed move. A Probe's first candidate's guard holds but no statement permits it, and its
// second is not taken. A Picky's two candidates each want another answer than the one it gets, so nothing moves. A
// Single names one move for its answer, as a one-move list reads: a failure its guard refuses moves nothing. A Late
// is cancelled before its answer comes, so its first candidate, from the status that asked, does not hold, and its
// second, from Cancelled, is taken: the late outcome, decided against the current state. A Shaped's first candidate
// takes a count the answer does not hold, so its second, which takes what the answer says, is taken.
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

module late_record {
  import temper.* from "./temper"

  type LateId = Id
  type Phase = Asked | Cancelled | Finished | FinishedLate
  type Row = { phase: Phase, said: str }
  type Msg = NoMsgs
  type Ask = { n: int }
  type AskIn = { n: int }
  type ResultIn = { ok: bool, said: str }

  pure val record: RecordDecl = { name: "Late", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "ask", from: FirstMove },
    { name: "cancel", from: Statuses([Asked]) },
    { name: "finish", from: Statuses([Asked]) },
    { name: "finish_late", from: Statuses([Cancelled]) },
  ]
  pure val on_time_or_late: ModulePaths = { applied: ["finish", "finish_late"], failed: [], unknown: [], refused: [] }

  pure def ask_guard(i: AskIn, c: Ctx): bool = true
  pure def ask_apply(i: AskIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked, said: "" },
    follow: [RunModule({ mod: "worker", input: { n: i.n }, paths: on_time_or_late })],
  }
  pure def cancel_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def cancel_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Cancelled }, follow: [] }
  pure def finish_guard(t: Row, i: ResultIn, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def finish_apply(t: Row, i: ResultIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Finished, said: i.said }, follow: [] }
  pure def finish_late_guard(t: Row, i: ResultIn, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def finish_late_apply(t: Row, i: ResultIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: FinishedLate, said: i.said }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module shaped_record {
  import temper.* from "./temper"

  type ShapedId = Id
  type Phase = Asked | Counted | Said
  type Row = { phase: Phase, said: str, count: int }
  type Msg = NoMsgs
  type Ask = { n: int }
  type AskIn = { n: int }
  type CountIn = { count: int }
  type SaidIn = { said: str }

  pure val record: RecordDecl = { name: "Shaped", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "ask", from: FirstMove },
    { name: "counted", from: Statuses([Asked]) },
    { name: "said_it", from: Statuses([Asked]) },
  ]
  pure val count_or_said: ModulePaths = { applied: ["counted", "said_it"], failed: [], unknown: [], refused: [] }

  pure def ask_guard(i: AskIn, c: Ctx): bool = true
  pure def ask_apply(i: AskIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked, said: "", count: 0 },
    follow: [RunModule({ mod: "worker", input: { n: i.n }, paths: count_or_said })],
  }
  pure def counted_guard(t: Row, i: CountIn, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def counted_apply(t: Row, i: CountIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Counted, count: i.count }, follow: [] }
  pure def said_it_guard(t: Row, i: SaidIn, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def said_it_apply(t: Row, i: SaidIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Said, said: i.said }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module candidates {
  import temper.* from "./temper"
  import job_record as job_record
  import probe_record as probe_record
  import picky_record as picky_record
  import single_record as single_record
  import late_record as late_record
  import shaped_record as shaped_record

  type WorkIn = { n: int }
  type WorkOut = { ok: bool, said: str }
  pure val modules: List[ModuleDecl] = [
    { name: "worker", source_hash: "79c45a3c2253bd9c098de6d25e031f9f75d7b71135056f087cfb3aa6f2798592", form: PureModule, input: "WorkIn", answer: "WorkOut", constraints: [] },
  ]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Job", moves: ["ask", "done", "failed"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Probe", moves: ["ask", "fallback"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Picky", moves: ["ask", "take_a", "take_b"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Single", moves: ["ask", "done_only"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Late", moves: ["ask", "cancel", "finish", "finish_late"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Shaped", moves: ["ask", "counted", "said_it"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
