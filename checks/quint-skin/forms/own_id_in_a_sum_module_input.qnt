// `own_id` in a module call's input where the record's `Ask` is a sum (S-IR-02, S-MODULE-04, decision 193 (a), DST
// findings 195): an entry asks two things, so its Ask is a sum of one variant each, and its first move asks a calling
// module to tell a site of it, handing the module the entry's own id, as it is, as one whole field of the variant's
// payload. The variant only says which ask it is: the module is given the payload, its contract's input record, and
// there the own id is one whole field. The kernel gives the id, as it gives a make's id, and no caller writes it.
// Quint only stands in for it.
module entry_record {
  import temper.* from "./temper"

  type EntryId = Id
  type EntryStatus = Asked | Told
  type Row = { status: EntryStatus, note: str }
  type Msg = NoMsgs
  // What a move asks of a module is one of two asks; the first one's payload is tell's TellIn, as its contract declares it.
  type Ask = AskTell({ entry: EntryId, note: str }) | AskNothing({ why: str })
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
    follow: [RunModule({ mod: "tell", input: AskTell({ entry: own_id(c), note: i.note }), paths: told_paths })],
  }
  pure def told_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_module_answer(c), "An entry is told by its module's answer.")
  pure def told_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Told }, follow: [] }
}

module own_id_in_a_sum_module_input {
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
