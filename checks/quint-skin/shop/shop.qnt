// One app that uses every form the Temper library lists, and must load. Only this file and modules/ are the bundle.
module item_record {
  import temper.* from "./temper"

  type ItemId = Id
  type Status = Held | Returned
  type Row = { status: Status, quantity: int, file: Blob }
  type Msg = NoMsgs
  type Ask = NoAsks
  type ChangeIn = { quantity: int }
  type AttachIn = { file: Blob }

  pure val record: RecordDecl = { name: "Item", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "change_item", from: Statuses([Held]) },
    { name: "attach", from: Statuses([Held]) },
  ]
  pure val marks: List[Mark] = [
    ChildOf("Order"),
    ServerDerived("file"),
    KeyStoredBytes({ move: "attach", key: "file" }),
  ]

  pure def change_item_guard(t: Row, i: ChangeIn, c: Ctx): bool = require(i.quantity > 0, "An item has a quantity.")
  pure def change_item_apply(t: Row, i: ChangeIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, quantity: i.quantity },
    follow: [],
  }
  pure def attach_guard(t: Row, i: AttachIn, c: Ctx): bool = true
  pure def attach_apply(t: Row, i: AttachIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, file: i.file }, follow: [] }
}

module customer_record {
  import temper.* from "./temper"

  type CustomerId = Id
  type Status = Active | Gone
  type Row = { status: Status, nick: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type GreetIn = { note: str, sent_by: Opt[str] }
  type JoinIn = { nick: str }

  pure val record: RecordDecl = { name: "Customer", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "join", from: FirstMove },
    { name: "greet", from: Statuses([Active]) },
  ]
  pure val marks: List[Mark] = [Published("greet")]

  pure def join_guard(i: JoinIn, c: Ctx): bool = require(i.nick != "", "A customer has a nickname.")
  pure def join_apply(i: JoinIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Active, nick: i.nick }, follow: [] }
  pure def greet_guard(t: Row, i: GreetIn, c: Ctx): bool = true
  pure def greet_apply(t: Row, i: GreetIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, nick: or_else(i.sent_by, i.note) },
    follow: [],
  }
}

module order_record {
  import temper.* from "./temper"
  import item_record as item_record
  import customer_record as customer_record

  type OrderId = Id
  type Status = Open | Paid | Closed
  /// Region and history are plain fields, so a statechart stays a flat machine.
  type Shipping = NotShipped | OnTheWay | Arrived
  type Row = {
    status: Status,
    shipping: Shipping,
    last_status: Status,
    total: int,
    code: str,
    owner: User,
    email: str,
    summary: str,
    customer: customer_record::CustomerId,
    notes: List[str],
    note_owners: List[User],
    guest_phone: str,
    access_code: str,
    due: Time,
    wait: Millis,
    tags: Set[str],
    counts: str -> int,
    settled_with: Opt[str],
  }
  type Msg =
    | DoGreet({ note: str })
    | DoChange_item({ quantity: int })
    | DoInvoice({ amount: int })
  type Ask = AskCharge({ amount: int }) | AskScore({ total: int })
  type OpenIn = {
    total: int,
    code: str,
    email: str,
    customer: customer_record::CustomerId,
    tags: Set[str],
    at: Time,
    who: Principal,
    for_whom: User,
    rate: int,
  }
  type PayIn = { amount: int }
  type AddIn = { part: str, quantity: int }
  type OldRow = { amount: int }

  pure val record: RecordDecl = { name: "Order", status: "status" }
  pure val wire_names: List[WireName] = [
    { quint: "open_order", wire: "OpenOrder" },
    { quint: "Open", wire: "Opened" },
  ]
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open_order", from: FirstMove },
    { name: "pay", from: Statuses([Open]) },
    { name: "close", from: Statuses([Paid]) },
    { name: "settled", from: Statuses([Paid]) },
    { name: "remind", from: Statuses([Open, Paid]) },
    { name: "add_item", from: Statuses([Open]) },
    { name: "change_some_item", from: Statuses([Open]) },
  ]
  pure val marks: List[Mark] = [
    Indexed("total"),
    ServerDerived("owner"),
    PersonalTo({ field: "email", owner: "owner" }),
    ElementsOwnedBy({ field: "notes", owners: "note_owners" }),
    ThirdParty({ field: "guest_phone", owner: Some("owner"), destroyed_by: Some("close") }),
    ShortLived({ field: "access_code", destroyed_by: Some("close"), expires_after: Some(minutes(1)) }),
    FieldSays({ field: "notes", says: "Notes, each its owner's." }),
    StatusSays({ status: "Closed", says: "Nothing more happens to it." }),
    Superstate({ name: "Live", statuses: ["Open", "Paid"] }),
    AlternateId({ name: "by_code", fields: ["code"] }),
    MoveSays({ move: "pay", says: "The customer pays the order." }),
    KeyCommitTime({ move: "open_order", key: "at" }),
    KeyFromPrincipal({ move: "open_order", key: "who" }),
    KeyActingFor({ move: "open_order", key: "for_whom" }),
    KeyFromSpec({ move: "open_order", key: "rate", value: SpecInt(5) }),
  ]
  pure val initial: { summary: str, notes: List[str], settled_with: Opt[str] } = { summary: "", notes: [], settled_with: None }
  pure val timers: List[TimerDecl] = [
    { name: "reminder", fires: "remind", when: WaitFor(hours(1)) },
    { name: "by_field", fires: "remind", when: WaitFromRecord },
    { name: "nightly", fires: "remind", when: CronAt({ schedule: "0 0 * * *", zone: "UTC" }) },
  ]
  pure val MINIMUM: int = 0

  pure def by_field_wait(t: Row): Millis = t.wait
  pure def is_live(v: View): bool = v.self.status == Open or v.self.status == Paid
  pure def owner_only(t: Row, c: Ctx): bool = person_of(c.principal) == t.owner
  pure def total_kept(t: Row): int = larger(t.total, MINIMUM)
  pure def to_the_settled_path(): Paths = {
    applied: Some("settled"), failed: Some("settled"), unknown: Some("settled"), refused: Some("settled"),
  }

  pure def open_order_guard(i: OpenIn, c: Ctx): bool = and {
    require(i.total >= 0, "A total is never below zero."),
    require(is_person(c) or is_agent(c), "A person opens an order, in person or through an agent."),
    require(by_request(c), "An order opens by a request."),
  }
  pure def open_order_apply(i: OpenIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      status: Open,
      shipping: NotShipped,
      last_status: Open,
      total: i.total,
      code: i.code,
      owner: person_of(c.principal),
      email: i.email,
      summary: format("opened at {}", [as_text(i.at)]),
      customer: i.customer,
      notes: [],
      note_owners: [],
      guest_phone: "",
      access_code: "",
      due: after(c.now, whole_days(7)),
      wait: seconds(30),
      tags: i.tags.union(Set("new")),
      counts: Map("lines" -> 0),
      settled_with: None,
    },
    follow: [ArmTimer({ timer: "reminder", input: DoRemind(Nothing) })],
  }

  pure def pay_guard(v: View, i: PayIn, c: Ctx): bool = and {
    require(is_live(v), "A live order can be paid."),
    require(i.amount == v.self.total, "The amount paid is the order's total."),
    require(v.item_record_rows.keys().forall(k => v.item_record_rows.get(k).quantity >= 0), "No item's quantity is below zero."),
    require(not(is_anonymous(c)) and not(is_platform(c)) and not(is_app(c)), "Someone known pays."),
  }
  pure def pay_apply(v: View, i: PayIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    val paths: Paths = to_the_settled_path()
    {
      next: { ...v, self: { ...v.self, status: Paid, last_status: v.self.status, summary: format("paid {}", [as_text(i.amount)]) } },
      follow: [
        Intent(DoClose(Nothing)),
        IntentOnChild({ child: child_id(v.id, "first"), msg: DoChange_item({ quantity: 1 }) }),
        SendToRecord({ to: v.self.customer, msg: DoGreet({ note: "thanks" }), paths: paths }),
        SendToApp({ alias: "billing", msg: DoInvoice({ amount: i.amount }), foreign_id: None, paths: paths }),
        ArmTimer({ timer: "by_field", input: DoRemind(Nothing) }),
        CancelTimer("nightly"),
        CallOutside({ destination: "payments", request: AskCharge({ amount: i.amount }), paths: paths }),
        RunModule({ mod: "score", input: AskScore({ total: v.self.total }), paths: paths }),
        GiveGrant({ holder: v.self.owner, what: GrantGroup("staff"), scope: None, expiry: Some(c.now), budget: None, paths: paths }),
        TakeGrant({ holder: v.self.owner, what: GrantKeyUse({ mod: "charge", destination: "payments" }), scope: None, expiry: None, budget: Some(3), paths: no_paths }),
      ],
    }
  }

  pure def close_guard(v: View, i: NoInput, c: Ctx): bool = require(by_intent(c) or by_timer(c) or by_message(c) or by_module_answer(c) or by_effect_answer(c), "A move of the kernel closes an order.")
  pure def close_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: {
      ...v,
      self: { ...v.self, status: Closed, shipping: if (v.self.total > 100) OnTheWay else Arrived, wait: between(c.now, v.self.due) },
    },
    follow: [],
  }
  pure def settled_guard(v: View, i: NoInput, c: Ctx): bool = require(updated_at(v.self) >= created_at(v.self), "Time goes forward.")
  pure def settled_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, settled_with: if (v.self.total > 0) Some("money") else None, due: cron_next("nightly", c.now) } },
    follow: [],
  }
  pure def remind_guard(v: View, i: NoInput, c: Ctx): bool = true
  pure def remind_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, total: total_kept(v.self) } },
    follow: [],
  }
  pure def add_item_guard(v: View, i: AddIn, c: Ctx): bool = require(i.quantity > 0, "An item has a quantity.")
  pure def add_item_apply(v: View, i: AddIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, item_record_rows: v.item_record_rows.put(child_id(v.id, i.part), { status: item_record::Held, quantity: i.quantity, file: v.item_record_rows.get(child_id(v.id, i.part)).file }) },
    follow: [],
  }
  pure def change_some_item_guard(v: View, i: AddIn, c: Ctx): bool = true
  pure def change_some_item_apply(v: View, i: AddIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, item_record_rows: v.item_record_rows.set(child_id(v.id, i.part), { ...v.item_record_rows.get(child_id(v.id, i.part)), quantity: i.quantity }) },
    follow: [],
  }

  /// Single-record: it reads only the one record.
  val total_not_below_zero: bool = rule(every(order_record_rows, o => o.total >= 0), "A total is never below zero.")
  pure def total_never_falls(before: Row, after_move: Row): bool = step_rule(after_move.total >= before.total, "A total never falls.")
  pure def order_from_old(old: OldRow): Row = {
    status: Open,
    shipping: NotShipped,
    last_status: Open,
    total: old.amount,
    code: "",
    owner: old.owner,
    email: "",
    summary: "",
    customer: old.customer,
    notes: [],
    note_owners: [],
    guest_phone: "",
    access_code: "",
    due: old.due,
    wait: seconds(1),
    tags: Set(),
    counts: Map(),
    settled_with: None,
  }
}

module shop {
  import temper.* from "./temper"
  import item_record as item_record
  import customer_record as customer_record
  import order_record as order_record

  type InvoiceIn = { amount: int, who: Opt[str] }
  type ScoreIn = { total: int }
  type ScoreOut = int
  type ChargeIn = { amount: int }
  type ChargeOut = bool

  pure def score_in_range(answer: ScoreOut): bool = answer >= 0

  pure val imports: List[ImportDecl] = [
    { alias: "billing", app: "app-billing", published: [{ move: "invoice", shape: "InvoiceIn", personal: ["who"] }] },
    { alias: "partner", app: "app-partner", published: [] },
  ]
  pure val doors: List[DoorDecl] = [
    KeyDoor({ name: "hook_key", place: InHeader("x-signature") }),
    KeyDoor({ name: "query_key", place: InQuery("key") }),
    RouteDoor({ name: "paid_hook", path: "/hooks/paid", verifier: "hmac", key: "hook_key", move: "remind" }),
    DestinationDoor({
      name: "payments", deadline: seconds(5), honours_keys: true, may_carry_personal_data: false,
      keeps_keys_for: Some(whole_days(1)), status_query: Some("/v1/status"), at_most_once: false,
      reach: ReachEndpoint({ scheme: SecureHttp, host: "pay.example.com", port: 443, path_prefix: "/v1/", streamed: None }),
    }),
    DestinationDoor({
      name: "stream_out", deadline: seconds(5), honours_keys: false, may_carry_personal_data: true,
      keeps_keys_for: None, status_query: None, at_most_once: true,
      reach: ReachEndpoint({ scheme: PlainHttp, host: "local.example.com", port: 8080, path_prefix: "/", streamed: Some(DeltasInNewlineJson) }),
    }),
    DestinationDoor({
      name: "calendar", deadline: milliseconds(500), honours_keys: true, may_carry_personal_data: true,
      keeps_keys_for: None, status_query: None, at_most_once: false,
      reach: ReachService({ service: "google", tool: "add_event" }),
    }),
  ]
  pure val modules: List[ModuleDecl] = [
    {
      name: "score", source_hash: "ef218e2c7f7e82ecd358a2accece9fb2a2cf8485fb72c7e599f417bb80563c00", form: PureModule, input: "ScoreIn", answer: "ScoreOut",
      constraints: [{ holds: "score_in_range", must_never_fail: false }],
    },
    {
      name: "charge", source_hash: "88d5e5b5f7de85c285e4da62c4ec4234d69497e91fd90f4d8119b91a135b0c0b", form: CallingModule(["payments"]), input: "ChargeIn", answer: "ChargeOut",
      constraints: [],
    },
  ]
  pure val converters: List[ConverterDecl] = [
    { record: "Order", from_version: "00ff", by: "order_from_old" },
  ]
  pure val groups: List[str] = ["staff"]
  pure val roles: List[str] = ["manager"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Order", moves: ["open_order"] }), when: Always },
    { decide: Permit, who: CallerAgent, what: MovesOf({ record: "Order", moves: ["pay"] }), when: WhenHolds("owner_only") },
    { decide: Permit, who: InGroup("staff"), what: ReadsOf({ record: "Order", fields: AllFields }), when: Always },
    { decide: Permit, who: HasRole("manager"), what: ReadsOf({ record: "Order", fields: OnlyFields(["total", "code"]) }), when: Always },
    { decide: Permit, who: ImportedApp("partner"), what: MovesOf({ record: "Customer", moves: ["greet"] }), when: Always },
    { decide: Forbid, who: CallerAnonymous, what: MovesOf({ record: "Order", moves: ["close"] }), when: Always },
    { decide: Permit, who: CallerApp, what: MovesOf({ record: "Customer", moves: ["greet"] }), when: Always },
    { decide: Permit, who: CallerPlatform, what: MovesOf({ record: "Customer", moves: ["join"] }), when: Always },
  ]
  pure val limits: List[LimitDecl] = [
    ModuleFuelLimit({ mod: "score", fuel: 1000 }),
    ModuleMemoryLimit({ mod: "score", bytes: 65536 }),
    ModuleCallsLimit({ mod: "charge", calls: 3 }),
    ChainBoundLimit(10),
    BlobSizeLimit({ record: "Item", field: "file", bytes: 1024 }),
  ]
  pure val templates: List[TemplateUse] = [{ prefix: "member", hash: "abcd" }]

  /// Cross-record: it reads two tables.
  val totals_and_customers: bool = rule(
    every_pair(order_record::order_record_rows, customer_record::customer_record_rows, (o, k) => o.total >= 0 or k.nick != ""),
    "An order has a total or its customer a nickname.",
  )
  val with_a_proof: bool = rule_proved(
    every(order_record::order_record_rows, o => o.total >= 0),
    "A total is never below zero, by a helper fact.",
    [
      HelperFact({ name: "every_total", holds: every(order_record::order_record_rows, o => o.total >= 0) }),
      ProofStep({ claim: every(order_record::order_record_rows, o => o.total >= 0), cites: ["every_total"] }),
    ],
  )
  val paid_closes: bool = leads_to(
    every(order_record::order_record_rows, o => o.status == order_record::Paid),
    every(order_record::order_record_rows, o => o.status == order_record::Closed),
    "A paid order closes.",
  )
  val paid_closes_by: bool = leads_to_by(
    every(order_record::order_record_rows, o => o.status == order_record::Paid),
    every(order_record::order_record_rows, o => o.status == order_record::Closed),
    [every(order_record::order_record_rows, o => o.total >= 0)],
    "A paid order closes, through its own close.",
  )
}
