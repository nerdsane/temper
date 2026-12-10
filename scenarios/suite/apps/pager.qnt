// A pager, written for scenarios/suite (S-MODULE-11, DST findings 184): real Quint through the one loader and real
// admission, whose one move asks a calling module's run. The module, pager.rs beside this file, makes two egress calls to
// the one destination, which does not honour keys, so a second request of one call would be a second effect; its
// answer is the last reply's status. The storm installs it through the front, after its nodes boot, so a node finds it
// in its store as it runs.
module page_record {
  import temper.* from "./temper"

  type PageId = Id
  type Phase = Asked | Answered | Failed | Refused
  type Row = { phase: Phase, path: str, status: int, asked: int }
  type Msg = NoMsgs
  // What a move asks of a module is that module's input as its contract declares it: here pager's PageIn.
  type Ask = { path: str, again: str, body: str }
  type AskIn = { path: str }
  type TookIn = { answer: int }

  pure val record: RecordDecl = { name: "Page", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "ask", from: FirstMove },
    { name: "ask_again", from: Statuses([Answered, Failed, Refused]) },
    { name: "took", from: Statuses([Asked]) },
    { name: "call_failed", from: Statuses([Asked]) },
    { name: "call_refused", from: Statuses([Asked]) },
  ]
  pure val pager_paths: ModulePaths = {
    applied: ["took"], failed: ["call_failed"], unknown: [], refused: ["call_refused"],
  }

  pure def ask_guard(i: AskIn, c: Ctx): bool = true
  pure def ask_apply(i: AskIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked, path: i.path, status: 0, asked: 1 },
    follow: [RunModule({ mod: "pager", input: { path: i.path, again: i.path, body: "page" }, paths: pager_paths })],
  }
  pure def ask_again_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def ask_again_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, phase: Asked, asked: t.asked + 1 },
    follow: [RunModule({ mod: "pager", input: { path: t.path, again: t.path, body: "again" }, paths: pager_paths })],
  }
  pure def took_guard(t: Row, i: TookIn, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def took_apply(t: Row, i: TookIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Answered, status: i.answer }, follow: [] }
  pure def call_failed_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def call_failed_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Failed }, follow: [] }
  pure def call_refused_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def call_refused_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Refused }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module pager {
  import temper.* from "./temper"
  import page_record as page_record

  type PageIn = { path: str, again: str, body: str }
  type PageOut = int

  pure val integrations: List[IntegrationDecl] = [
    Destination({
      name: "keeper", deadline: seconds(5), honours_keys: false, may_carry_personal_data: false,
      keeps_keys_for: None, status_query: None, at_most_once: false,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: SecureHttp, host: "keeper.declared.example", port: 443, path_prefix: "/v1/", streamed: None }),
    }),
  ]
  pure val modules: List[ModuleDecl] = [
    {
      name: "pager", source_hash: "2272487458ae5514c44eb0a1dc0312da28bdae9d0df68ace48922b8304fd2194", form: CallingModule(["keeper"]), input: "PageIn", answer: "PageOut",
      constraints: [],
    },
  ]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Page", moves: ["ask", "ask_again", "took", "call_failed", "call_refused"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Page", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
