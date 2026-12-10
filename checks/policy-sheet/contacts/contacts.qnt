// One small app for checks/49-policy-sheet, whose sheet that check reads line by line. It holds a personal field that
// flows into an integration, straight and through a calling module, and one move no statement names. This file and the two
// Rust files beside it are the bundle.
module contact_record {
  import temper.* from "./temper"

  type ContactId = Id
  type Status = Draft | Active | Paused | Retired
  type Row = {
    status: Status,
    last_status: Status,
    owner: User,
    email: Personal[str],
    phone: str,
    score: int,
  }
  type Msg = NoMsgs
  type Ask =
    | AskCrm({ email: Personal[str] })
    | AskMail({ email: Personal[str] })
    | AskLedger({ score: int })
    | AskScore({ score: int })
  type AddIn = { email: str }

  pure val record: RecordDecl = { name: "Contact", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "add", from: FirstMove },
    { name: "activate", from: Statuses([Draft]) },
    { name: "pause", from: Statuses([Active]) },
    { name: "resume", from: Statuses([Paused]) },
    { name: "restore", from: Statuses([Paused]) },
    { name: "retire", from: Statuses([Draft, Active, Paused]) },
    { name: "push", from: Statuses([Active]) },
    { name: "mail", from: Statuses([Active]) },
    { name: "note", from: Statuses([Active]) },
    { name: "rate", from: Statuses([Active]) },
    { name: "share", from: Statuses([Active]) },
    { name: "tidy", from: Statuses([Active]) },
  ]
  pure val marks: List[Mark] = [
    ServerDerived("owner"),
    PersonalTo({ field: "email", owner: "owner" }),
    ThirdParty({ field: "phone", owner: Some("owner"), destroyed_by: Some("retire") }),
    FieldSays({ field: "phone", says: "A phone number someone else gave." }),
    StatusSays({ status: "Retired", says: "Nothing more happens to it." }),
    Superstate({ name: "Open", statuses: ["Draft", "Active", "Paused"] }),
    MoveSays({ move: "retire", says: "The owner ends a contact." }),
    Published("add"),
  ]

  pure def owner_only(t: Row, c: Ctx): bool = person_of(c.principal) == t.owner

  pure def add_guard(i: AddIn, c: Ctx): bool = and {
    require(i.email != "", "A contact has an email."),
    require(is_person(c) or is_agent(c), "A person adds a contact, in person or through an agent."),
  }
  pure def add_apply(i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      status: Draft,
      last_status: Draft,
      owner: person_of(c.principal),
      email: PersonalValue(i.email),
      phone: "",
      score: 0,
    },
    follow: [],
  }
  pure def activate_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def activate_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Active }, follow: [] }
  pure def pause_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def pause_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Paused, last_status: t.status },
    follow: [],
  }
  pure def resume_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def resume_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: if (t.score > 0) Active else Paused },
    follow: [],
  }
  pure def restore_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def restore_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: if (t.last_status == Draft) Active else t.last_status },
    follow: [],
  }
  pure def retire_guard(t: Row, i: NoInput, c: Ctx): bool = require(t.score >= 0, "A contact with a score below zero stays.")
  pure def retire_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Retired }, follow: [] }
  pure def push_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def push_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [CallOutside({ destination: "crm", request: AskCrm({ email: t.email }), paths: no_paths })],
  }
  pure def mail_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def mail_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [RunModule({ mod: "mailer", input: AskMail({ email: t.email }), paths: no_module_paths })],
  }
  pure def note_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def note_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [CallOutside({ destination: "ledger", request: AskLedger({ score: t.score }), paths: no_paths })],
  }
  pure def rate_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def rate_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [RunModule({ mod: "scorer", input: AskScore({ score: t.score }), paths: no_module_paths })],
  }
  pure def share_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def share_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [GiveGrant({ holder: t.owner, what: GrantGroup("staff"), scope: None, expiry: None, budget: None, paths: no_paths })],
  }
  pure def tidy_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def tidy_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phone: "" }, follow: [] }

  val score_not_below_zero: bool = rule(every(contact_record_rows, contact => contact.score >= 0), "A score is never below zero.")
  // temper:generated begin
  // temper:generated end
}

module contacts {
  import temper.* from "./temper"
  import contact_record as contact_record

  type InvoiceIn = { amount: int, who: Personal[str] }
  type MailIn = { email: Personal[str] }
  type MailOut = bool
  type ScoreIn = { score: int }
  type ScoreOut = int

  pure def score_in_range(answer: ScoreOut): bool = answer >= 0
  pure def score_small(answer: ScoreOut): bool = answer < 100

  pure val imports: List[ImportDecl] = [
    { alias: "billing", app: "app-billing", published: [{ move: "invoice", shape: "InvoiceIn", personal: ["who"] }] },
    { alias: "partner", app: "app-partner", published: [] },
  ]
  pure val integrations: List[IntegrationDecl] = [
    Secret({ name: "crm_key" }),
    Route({ name: "crm_hook", path: "/hooks/crm", middleware: "crm_verify", params: [{ name: "digest", value: "sha256" }, { name: "header", value: "x-crm-key" }, { name: "prefix", value: "sha256=" }], keys: ["crm_key"], event_id: None, moves: [{ when: [], move: "pause", id: FromBody("/id"), inputs: [] }] }),
    Destination({
      name: "crm", deadline: seconds(5), honours_keys: false, may_carry_personal_data: true,
      keeps_keys_for: None, status_query: None, at_most_once: false,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: SecureHttp, host: "crm.example.com", port: 443, path_prefix: "/v1/", streamed: None }),
    }),
    Destination({
      name: "ledger", deadline: seconds(2), honours_keys: true, may_carry_personal_data: false,
      keeps_keys_for: Some(whole_days(1)), status_query: Some("/v1/status"), at_most_once: false,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: SecureHttp, host: "ledger.example.com", port: 443, path_prefix: "/v1/", streamed: None }),
    }),
  ]
  pure val modules: List[ModuleDecl] = [
    {
      name: "mailer", source_hash: "85892d8e4359313079a107dd4dd50459ec42c293b852e0418adc150d2355fd39", form: CallingModule(["crm"]), input: "MailIn", answer: "MailOut",
      constraints: [],
    },
    {
      name: "scorer", source_hash: "62b135cf4ef28f259caedee094763344009cb67a5711ed7074461cb2007bed92", form: PureModule, input: "ScoreIn", answer: "ScoreOut",
      constraints: [{ holds: "score_in_range", must_never_fail: false }, { holds: "score_small", must_never_fail: true }],
    },
    {
      name: "crm_verify", source_hash: "bb5e4855d944f40195a5eb2bdcc80a961049c9b8d9a2d06cb6990acf1445e31e", form: VerifyingModule, input: "", answer: "",
      constraints: [],
    },
  ]
  pure val groups: List[str] = ["staff"]
  pure val roles: List[str] = ["manager", "temp"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Contact", moves: ["add"] }), when: Always },
    { decide: Permit, who: InGroup("staff"), what: MovesOf({ record: "Contact", moves: ["activate", "resume", "restore", "push", "mail", "note", "rate"] }), when: Always },
    { decide: Permit, who: HasRole("manager"), what: MovesOf({ record: "Contact", moves: ["retire"] }), when: Always },
    { decide: Forbid, who: HasRole("temp"), what: MovesOf({ record: "Contact", moves: ["retire"] }), when: Always },
    { decide: Permit, who: CallerAgent, what: MovesOf({ record: "Contact", moves: ["retire"] }), when: WhenHolds("owner_only") },
    { decide: Permit, who: AppOwners, what: MovesOf({ record: "Contact", moves: ["share"] }), when: Always },
    { decide: Permit, who: CallerApp, what: MovesOf({ record: "Contact", moves: ["pause"] }), when: Always },
    { decide: Permit, who: ImportedApp("partner"), what: MovesOf({ record: "Contact", moves: ["pause"] }), when: Always },
    { decide: Permit, who: InGroup("staff"), what: ReadsOf({ record: "Contact", fields: OnlyFields(["status", "owner", "email", "score"]) }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Contact", fields: OnlyFields(["status"]) }), when: Always },
    { decide: Forbid, who: HasRole("temp"), what: ReadsOf({ record: "Contact", fields: OnlyFields(["score"]) }), when: Always },
    { decide: Permit, who: AppOwners, what: ReadsOfApp(AppGrants), when: Always },
  ]

  val nobody_unknown_shares: bool = policy_rule(CallerAnonymous, MovesOf({ record: "Contact", moves: ["share"] }), Forbid, "Nobody unknown shares a contact.")
  // temper:generated begin
  // temper:generated end
}
