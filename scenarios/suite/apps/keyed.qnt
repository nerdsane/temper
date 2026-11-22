// A keyed caller, written for scenarios/suite (S-DOOR-10, S-DOOR-02, decision 173): real Quint through the one loader and
// real admission, whose one move asks a calling module's run. The module, keyed.rs beside this file, makes two door calls
// to the one destination: the first names the key handle the bundle binds to that destination, in a header behind a
// fixed prefix, and the second names none. So the far side should hear the app's key in that header on the first, and
// no key at all on the second, and nothing of the key anywhere else.
module job_record {
  import temper.* from "./temper"

  type JobId = Id
  type Phase = Asked | Answered | Failed | Refused
  type Row = { phase: Phase, keyed_path: str, bare_path: str, status: int }
  type Msg = NoMsgs
  // What a move asks of a module is that module's input as its contract declares it: here keyed's KeyedIn.
  type Ask = { keyed_path: str, keyed_body: str, bare_path: str, bare_body: str, handle: str }
  type AskIn = { keyed_path: str, bare_path: str }
  type TookIn = { answer: int }

  pure val record: RecordDecl = { name: "Job", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "ask", from: FirstMove },
    { name: "took", from: Statuses([Asked]) },
    { name: "call_failed", from: Statuses([Asked]) },
    { name: "call_refused", from: Statuses([Asked]) },
  ]
  pure val keyed_paths: ModulePaths = {
    applied: ["took"], failed: ["call_failed"], unknown: [], refused: ["call_refused"],
  }

  pure def ask_guard(i: AskIn, c: Ctx): bool = true
  pure def ask_apply(i: AskIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked, keyed_path: i.keyed_path, bare_path: i.bare_path, status: 0 },
    follow: [RunModule({
      mod: "keyed",
      input: { keyed_path: i.keyed_path, keyed_body: "keyed", bare_path: i.bare_path, bare_body: "bare", handle: "api_key" },
      paths: keyed_paths,
    })],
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

module keyed {
  import temper.* from "./temper"
  import job_record as job_record

  type KeyedIn = { keyed_path: str, keyed_body: str, bare_path: str, bare_body: str, handle: str }
  type KeyedOut = int

  // Its destination's deadline is longer than any late answer the outside work's storm draws (DestinationsSlow: a module
  // call's deadline and 1 to 5 s more), so its module waits one out, as a calling module's deadline counts what it
  // computes and not what a destination takes (S-MODULE-09).
  pure val doors: List[DoorDecl] = [
    DestinationDoor({
      name: "api", deadline: seconds(15), honours_keys: false, may_carry_personal_data: false,
      keeps_keys_for: None, status_query: None, at_most_once: false,
      reach: ReachEndpoint({ scheme: SecureHttp, host: "api.keyed.example", port: 443, path_prefix: "/v1/", streamed: None }),
    }),
    KeyDoor({ name: "api_key", place: HeaderOf({ destination: "api", header: "authorization", prefix: "Bearer " }) }),
  ]
  pure val modules: List[ModuleDecl] = [
    {
      name: "keyed", source_hash: "72869545db356ab363cc5278e195c0d6990a747e5fa44a65fc818a978c918749", form: CallingModule(["api"]), input: "KeyedIn", answer: "KeyedOut",
      constraints: [],
    },
  ]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Job", moves: ["ask", "took", "call_failed", "call_refused"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Job", fields: AllFields }), when: Always },
    // A person writes the app's own key, which its bundle binds to its destination (S-DOOR-03, S-DOOR-10).
    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppWriteVaultKey), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
