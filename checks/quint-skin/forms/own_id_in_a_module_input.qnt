// `own_id` in a module call's input (S-IR-02, S-MODULE-04, decision 193 (a)): an
// entry's first move asks a calling module to tell a site of it and hands the module the entry's own id, as it is, as one
// whole field of what it asks, typed as an id of the entry's own type, which the module's contract declares. The kernel
// gives the id, as it gives a make's id, and no caller writes it. Quint only stands in for it.
module entry_record {
  import temper.* from "./temper"

  type EntryId = Id
  type EntryStatus = Asked | Told
  type Row = { status: EntryStatus, note: str }
  type Msg = NoMsgs
  // What a move asks of a module is that module's input as its contract declares it: here tell's TellIn.
  type Ask = { entry: EntryId, note: str }
  type AddIn = { note: str }

  pure val record: RecordDecl = { name: "Entry", status: "status" }
  pure val moves: List[MoveDecl[EntryStatus]] = [
    { name: "add", from: FirstMove },
    { name: "told", from: Statuses([Asked]) },
  ]
  pure val told_paths: ModulePaths = { applied: ["told"], failed: [], unknown: [], refused: [] }

  pure def add_guard(i: AddIn, c: Ctx): bool = true
  pure def add_apply(i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Asked, note: i.note },
    follow: [RunModule({ mod: "tell", input: { entry: own_id(c), note: i.note }, paths: told_paths })],
  }
  pure def told_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_module_answer(c), "An entry is told by its module's answer.")
  pure def told_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Told }, follow: [] }
}

module own_id_in_a_module_input {
  import temper.* from "./temper"
  import entry_record as entry_record

  type EntryId = Id
  type TellIn = { entry: EntryId, note: str }
  type TellOut = bool

  pure val integrations: List[IntegrationDecl] = [
    Destination({
      name: "site", deadline: seconds(5), honours_keys: true, may_carry_personal_data: false,
      keeps_keys_for: Some(whole_days(1)), status_query: Some("/v1/status"), at_most_once: false,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: SecureHttp, host: "site.example.com", port: 443, path_prefix: "/v1/", streamed: None }),
    }),
  ]
  pure val modules: List[ModuleDecl] = [
    {
      name: "tell", source_hash: "1e691d548772624cb143e7fb76aa9558c7f68128de4654c364d74b793769f75c", form: CallingModule(["site"]), input: "TellIn", answer: "TellOut",
      constraints: [],
    },
  ]
}
