// A switchboard, written for a_child_s_held_call_holds_no_other_record.rs (S-WORK-07): real Quint through the generator
// and the one loader, in one bundle with the pager's own module source, pager.rs, whose contract and source hash are
// the pager's. It says nothing true of any switchboard. A board opens and
// gains one line, a child record in the board's own actor. A board and its line can each ask the pager's calling module's
// run, which makes two egress calls to `keeper`, and each ask one plain outside effect, of `bell`. Neither's moves turn on
// the other's work, so what lets one go, or holds it, is the kernel's alone.
module line_record {
  import temper.* from "./temper"

  type LineId = Id
  type Status = | Open
  type Row = { status: Status, ended: int }
  type Msg = NoMsgs
  type Ask =
    | AskPage({ path: str, again: str, body: str })
    | AskTell({ method: str, path: str, body: str })
  type PageIn = { path: str, again: str }
  type TellIn = { path: str }
  type TookIn = { answer: int }
  type RefusedIn = { cause: str, hop: int }

  pure val record: RecordDecl = { name: "Line", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "line_page", from: Statuses([Open]) },
    { name: "line_tell", from: Statuses([Open]) },
    { name: "line_paged", from: Statuses([Open]) },
    { name: "line_not_paged", from: Statuses([Open]) },
    { name: "line_told", from: Statuses([Open]) },
    { name: "line_refused", from: Statuses([Open]) },
  ]
  pure val marks: List[Mark] = [ChildOf("Board")]
  pure val page_paths: ModulePaths = {
    applied: ["line_paged"], failed: ["line_not_paged"], unknown: [], refused: ["line_not_paged"],
  }
  pure val tell_paths: Paths = {
    applied: Some("line_told"), failed: Some("line_told"), unknown: Some("line_told"), refused: Some("line_refused"),
  }

  pure def line_page_guard(t: Row, i: PageIn, c: Ctx): bool = true
  pure def line_page_apply(t: Row, i: PageIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [RunModule({ mod: "pager", input: AskPage({ path: i.path, again: i.again, body: "page" }), paths: page_paths })],
  }
  pure def line_tell_guard(t: Row, i: TellIn, c: Ctx): bool = true
  pure def line_tell_apply(t: Row, i: TellIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [CallOutside({ destination: "bell", request: AskTell({ method: "POST", path: i.path, body: "tell" }), paths: tell_paths })],
  }
  pure def line_paged_guard(t: Row, i: TookIn, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def line_paged_apply(t: Row, i: TookIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, ended: t.ended + 1 }, follow: [] }
  pure def line_not_paged_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def line_not_paged_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, ended: t.ended + 1 }, follow: [] }
  pure def line_told_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_effect_answer(c), "Only an outside call's answer ends it.")
  pure def line_told_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, ended: t.ended + 1 }, follow: [] }
  pure def line_refused_guard(t: Row, i: RefusedIn, c: Ctx): bool = require(by_effect_answer(c), "Only an outside call's answer ends it.")
  pure def line_refused_apply(t: Row, i: RefusedIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, ended: t.ended + 1 }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module board_record {
  import temper.* from "./temper"
  import line_record as line_record

  type BoardId = Id
  type Status = | Open
  type Row = { status: Status, ended: int }
  type Msg = NoMsgs
  type Ask =
    | AskPage({ path: str, again: str, body: str })
    | AskTell({ method: str, path: str, body: str })
  type PageIn = { path: str, again: str }
  type TellIn = { path: str }
  type TookIn = { answer: int }
  type RefusedIn = { cause: str, hop: int }

  pure val record: RecordDecl = { name: "Board", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "add_line", from: Statuses([Open]) },
    { name: "board_page", from: Statuses([Open]) },
    { name: "board_tell", from: Statuses([Open]) },
    { name: "board_paged", from: Statuses([Open]) },
    { name: "board_not_paged", from: Statuses([Open]) },
    { name: "board_told", from: Statuses([Open]) },
    { name: "board_refused", from: Statuses([Open]) },
  ]
  pure val page_paths: ModulePaths = {
    applied: ["board_paged"], failed: ["board_not_paged"], unknown: [], refused: ["board_not_paged"],
  }
  pure val tell_paths: Paths = {
    applied: Some("board_told"), failed: Some("board_told"), unknown: Some("board_told"), refused: Some("board_refused"),
  }

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open, ended: 0 }, follow: [] }
  pure def add_line_guard(v: View, i: NoInput, c: Ctx): bool = true
  pure def add_line_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, line_record_rows: v.line_record_rows.put(child_id(v.id, "line"), { status: line_record::Open, ended: 0 }) },
    follow: [],
  }
  pure def board_page_guard(v: View, i: PageIn, c: Ctx): bool = true
  pure def board_page_apply(v: View, i: PageIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: v.self },
    follow: [RunModule({ mod: "pager", input: AskPage({ path: i.path, again: i.again, body: "page" }), paths: page_paths })],
  }
  pure def board_tell_guard(v: View, i: TellIn, c: Ctx): bool = true
  pure def board_tell_apply(v: View, i: TellIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: v.self },
    follow: [CallOutside({ destination: "bell", request: AskTell({ method: "POST", path: i.path, body: "tell" }), paths: tell_paths })],
  }
  pure def board_paged_guard(v: View, i: TookIn, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def board_paged_apply(v: View, i: TookIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, ended: v.self.ended + 1 } },
    follow: [],
  }
  pure def board_not_paged_guard(v: View, i: NoInput, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def board_not_paged_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, ended: v.self.ended + 1 } },
    follow: [],
  }
  pure def board_told_guard(v: View, i: NoInput, c: Ctx): bool = require(by_effect_answer(c), "Only an outside call's answer ends it.")
  pure def board_told_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, ended: v.self.ended + 1 } },
    follow: [],
  }
  pure def board_refused_guard(v: View, i: RefusedIn, c: Ctx): bool = require(by_effect_answer(c), "Only an outside call's answer ends it.")
  pure def board_refused_apply(v: View, i: RefusedIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, ended: v.self.ended + 1 } },
    follow: [],
  }
  // temper:generated begin
  // temper:generated end
}

module switchboard {
  import temper.* from "./temper"
  import line_record as line_record
  import board_record as board_record

  type PageIn = { path: str, again: str, body: str }
  type PageOut = int

  // Each destination's deadline is three times as long as the scenario holds a reply, so a held reply still comes.
  pure val integrations: List[IntegrationDecl] = [
    Destination({
      name: "keeper", deadline: seconds(60), honours_keys: false, may_carry_personal_data: false,
      keeps_keys_for: None, status_query: None, at_most_once: false,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: SecureHttp, host: "keeper.switchboard.example", port: 443, path_prefix: "/v1/", streamed: None }),
    }),
    Destination({
      name: "bell", deadline: seconds(60), honours_keys: true, may_carry_personal_data: false,
      keeps_keys_for: None, status_query: None, at_most_once: false,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: SecureHttp, host: "bell.switchboard.example", port: 443, path_prefix: "/v1/", streamed: None }),
    }),
  ]
  pure val modules: List[ModuleDecl] = [
    {
      name: "pager", source_hash: "2272487458ae5514c44eb0a1dc0312da28bdae9d0df68ace48922b8304fd2194", form: CallingModule(["keeper"]), input: "PageIn", answer: "PageOut",
      constraints: [],
    },
  ]
  pure val statements: List[Statement] = [
    {
      decide: Permit, who: CallerPerson,
      what: MovesOf({ record: "Line", moves: ["line_page", "line_tell", "line_paged", "line_not_paged", "line_told", "line_refused"] }),
      when: Always,
    },
    {
      decide: Permit, who: CallerPerson,
      what: MovesOf({ record: "Board", moves: ["open", "add_line", "board_page", "board_tell", "board_paged", "board_not_paged", "board_told", "board_refused"] }),
      when: Always,
    },
  ]
  // temper:generated begin
  // temper:generated end
}
