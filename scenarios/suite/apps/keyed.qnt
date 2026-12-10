// A keyed caller, written for scenarios/suite (S-DOOR-10, S-DOOR-02): real Quint through the one loader and real
// admission, whose one move asks a calling module's run. The module, keyed.rs beside this file, makes two egress calls to
// the one destination and names no key in either. The destination names its signing module, bearer.rs beside this file,
// which the node runs at each send with the destination's one key and its plain params, and which puts the key in the
// `authorization` header behind `Bearer `. So the far side should hear the app's key in that header on both calls, and
// nothing of the key anywhere else.
module job_record {
  import temper.* from "./temper"

  type JobId = Id
  type Phase = Asked | Answered | Failed | Refused
  type Row = { phase: Phase, first_path: str, second_path: str, status: int }
  type Msg = NoMsgs
  // What a move asks of a module is that module's input as its contract declares it: here keyed's KeyedIn.
  type Ask = { first_path: str, first_body: str, second_path: str, second_body: str }
  type AskIn = { first_path: str, second_path: str }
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
    next: { phase: Asked, first_path: i.first_path, second_path: i.second_path, status: 0 },
    follow: [RunModule({
      mod: "keyed",
      input: { first_path: i.first_path, first_body: "first", second_path: i.second_path, second_body: "second" },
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

  type KeyedIn = { first_path: str, first_body: str, second_path: str, second_body: str }
  type KeyedOut = int

  // Its destination's deadline is longer than any late answer the outside work's storm draws (DestinationsSlow: a module
  // call's deadline and 1 to 5 s more), so its module waits one out, as a calling module's deadline counts what it
  // computes and not what a destination takes (S-MODULE-09).
  pure val integrations: List[IntegrationDecl] = [
    Destination({
      name: "api", deadline: seconds(15), honours_keys: false, may_carry_personal_data: false,
      keeps_keys_for: None, status_query: None, at_most_once: false,
      reach: ReachEndpoint({ scheme: SecureHttp, host: "api.keyed.example", port: 443, path_prefix: "/v1/", streamed: None }),
      // Every call here is signed at send time by bearer, which alone is handed api_key's value (S-DOOR-10).
      middleware: Some("bearer"),
      params: [{ name: "header", value: "authorization" }, { name: "prefix", value: "Bearer " }],
      keys: ["api_key"],
    }),
    Secret({ name: "api_key" }),
  ]
  pure val modules: List[ModuleDecl] = [
    {
      name: "keyed", source_hash: "efc4f0adb4d0c03d0a5c3256fe90e0cc832b9554422a717a4dbaf6a8e8a450bf", form: CallingModule(["api"]), input: "KeyedIn", answer: "KeyedOut",
      constraints: [],
    },
    {
      name: "bearer", source_hash: "af97e98ca1522c0c7cc6e05b7a70e6105c3ba330e0ecfa5ff4b4437275760699", form: SigningModule, input: "", answer: "",
      constraints: [],
    },
  ]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Job", moves: ["ask", "took", "call_failed", "call_refused"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Job", fields: AllFields }), when: Always },
    // A person writes the app's own key, which its destination hands its signing module alone (S-DOOR-03, S-DOOR-10).
    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppWriteVaultKey), when: Always },
  ]
  // bearer writes each send's random bytes into room for 5 MiB (bearer.rs), so a second call into one instance runs out.
  pure val limits: List[LimitDecl] = [
    ModuleMemoryLimit({ mod: "bearer", bytes: 8388608 }),
  ]
  // temper:generated begin
  // temper:generated end
}
