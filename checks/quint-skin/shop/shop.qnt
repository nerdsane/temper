// One app that uses every form the Temper library lists, and must load. Only this file and the two Rust files beside it are the bundle.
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
  // temper:generated begin
  type Do =
    | DoChange_item(ChangeIn)
    | DoAttach(AttachIn)
  var item_record_rows: ItemId -> Row
  var item_record_out: List[Follow[Do, Msg, Ask]]
  action item_record_init: bool = all {
    item_record_rows' = Map(),
    item_record_out' = [],
  }
  action item_record_keep: bool = all {
    item_record_rows' = item_record_rows,
    item_record_out' = [],
  }
  action do_change_item(id: ItemId, i: ChangeIn, c: Ctx): bool = {
    all {
      item_record_rows.keys().contains(id),
      Set(Held).contains(item_record_rows.get(id).status),
      change_item_guard(item_record_rows.get(id), i, c),
      item_record_rows' = item_record_rows.put(id, change_item_apply(item_record_rows.get(id), i, c).next),
      item_record_out' = change_item_apply(item_record_rows.get(id), i, c).follow,
    }
  }
  action do_attach(id: ItemId, i: AttachIn, c: Ctx): bool = {
    all {
      item_record_rows.keys().contains(id),
      Set(Held).contains(item_record_rows.get(id).status),
      attach_guard(item_record_rows.get(id), i, c),
      item_record_rows' = item_record_rows.put(id, attach_apply(item_record_rows.get(id), i, c).next),
      item_record_out' = attach_apply(item_record_rows.get(id), i, c).follow,
    }
  }
  action item_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids.union(item_record_rows.keys()))
    any {
      { nondet k_quantity = oneOf(Set(0, 1, 2)) do_change_item(id, { quantity: k_quantity, }, c) },
      { nondet k_file = oneOf(wrapper_blobs) do_attach(id, { file: k_file, }, c) },
    }
  }
  // temper:generated end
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
  // temper:generated begin
  type Do =
    | DoJoin(JoinIn)
    | DoGreet(GreetIn)
  var customer_record_rows: CustomerId -> Row
  var customer_record_out: List[Follow[Do, Msg, Ask]]
  action customer_record_init: bool = all {
    customer_record_rows' = Map(),
    customer_record_out' = [],
  }
  action customer_record_keep: bool = all {
    customer_record_rows' = customer_record_rows,
    customer_record_out' = [],
  }
  action do_join(id: CustomerId, i: JoinIn, c: Ctx): bool = {
    all {
      not(customer_record_rows.keys().contains(id)),
      join_guard(i, c),
      customer_record_rows' = customer_record_rows.put(id, join_apply(i, c).next),
      customer_record_out' = join_apply(i, c).follow,
    }
  }
  action do_greet(id: CustomerId, i: GreetIn, c: Ctx): bool = {
    all {
      customer_record_rows.keys().contains(id),
      Set(Active).contains(customer_record_rows.get(id).status),
      greet_guard(customer_record_rows.get(id), i, c),
      customer_record_rows' = customer_record_rows.put(id, greet_apply(customer_record_rows.get(id), i, c).next),
      customer_record_out' = greet_apply(customer_record_rows.get(id), i, c).follow,
    }
  }
  action customer_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_nick = oneOf(Set("a", "b")) do_join(id, { nick: k_nick, }, c) },
      { nondet k_note = oneOf(Set("a", "b")) nondet k_sent_by = oneOf(Set(None)) do_greet(id, { note: k_note, sent_by: k_sent_by, }, c) },
    }
  }
  // temper:generated end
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
    email: Personal[str],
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
    | DoJoin({ nick: str })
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
  type AddIn = { part: str, quantity: int, file: Blob }
  type ChangeSomeIn = { part: str, quantity: int }
  type OldRow = { amount: int, owner: User, customer: customer_record::CustomerId, due: Time }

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
    KeepsTextForm("total"),
    FieldSays({ field: "notes", says: "Notes, each its owner's." }),
    StatusSays({ status: "Closed", says: "Nothing more happens to it." }),
    Superstate({ name: "Live", statuses: ["Open", "Paid"] }),
    AlternateId({ name: "by_code", fields: ["code"] }),
    MoveSays({ move: "pay", says: "The customer pays the order." }),
    KeyCommitTime({ move: "open_order", key: "at" }),
    KeyFromPrincipal({ move: "open_order", key: "who" }),
    KeyActingFor({ move: "open_order", key: "for_whom" }),
    KeyFromSpec({ move: "open_order", key: "rate", value: SpecInt(5) }),
    KeyStoredBytes({ move: "add_item", key: "file" }),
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
  pure def helper_of_the_owner(t: Row, c: Ctx): bool = agent_kind_is(c, "helper") and person_of(c.principal) == t.owner
  pure def total_kept(t: Row): int = larger(t.total, MINIMUM)
  pure val settled_paths: Paths = {
    applied: Some("settled"), failed: Some("settled"), unknown: Some("settled"), refused: Some("settled"),
  }
  pure val settled_module_paths: ModulePaths = {
    applied: ["settled"], failed: ["settled"], unknown: ["settled"], refused: ["settled"],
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
      email: PersonalValue(i.email),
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
    val before_paying: Status = v.self.status
    {
      next: { ...v, self: { ...v.self, status: Paid, last_status: before_paying, summary: format("paid {}", [as_text(i.amount)]) } },
      follow: [
        Intent(DoClose(Nothing)),
        IntentOnChild({ child: child_id(v.id, "first"), msg: DoChange_item({ quantity: 1 }) }),
        SendToRecord({ to: v.self.customer, msg: DoGreet({ note: "thanks" }), paths: settled_paths }),
        SendToApp({ alias: "billing", msg: DoInvoice({ amount: i.amount }), foreign_id: None, paths: settled_paths }),
        ArmTimer({ timer: "by_field", input: DoRemind(Nothing) }),
        CancelTimer("nightly"),
        CallOutside({ destination: "payments", request: AskCharge({ amount: i.amount }), paths: settled_paths }),
        RunModule({ mod: "score", input: AskScore({ total: v.self.total }), paths: settled_module_paths }),
        GiveGrant({ holder: v.self.owner, what: GrantGroup("staff"), scope: None, expiry: Some(c.now), budget: None, paths: settled_paths }),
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
  /// A reminder makes a customer under the order's own id, and makes it again only if missing, so the second hears the first
  /// is there and goes on by its path for applied. It greets the order's customer only while the order holds a total,
  /// by a message sent only while an optional Id holds an Id.
  pure def remind_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, total: total_kept(v.self) } },
    follow: [
      Make({ record: "Customer", id: own_id(c), msg: DoJoin({ nick: v.self.code }), paths: settled_paths }),
      MakeIfMissing({ record: "Customer", id: own_id(c), msg: DoJoin({ nick: "again" }), paths: no_paths }),
      SendToRecordIfAny({ to: if (v.self.total > 0) Some(v.self.customer) else None, msg: DoGreet({ note: "reminded" }), paths: no_paths }),
    ],
  }
  pure def add_item_guard(v: View, i: AddIn, c: Ctx): bool = and {
    require(i.quantity > 0, "An item has a quantity."),
    require(not(v.item_record_rows.keys().contains(child_id(v.id, i.part))), "It is a new item."),
  }
  pure def add_item_apply(v: View, i: AddIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, item_record_rows: v.item_record_rows.put(child_id(v.id, i.part), { status: item_record::Held, quantity: i.quantity, file: i.file }) },
    follow: [],
  }
  pure def change_some_item_guard(v: View, i: ChangeSomeIn, c: Ctx): bool =
    require(v.item_record_rows.keys().contains(child_id(v.id, i.part)), "The item is there.")
  pure def change_some_item_apply(v: View, i: ChangeSomeIn, c: Ctx): Move[View, Do, Msg, Ask] = {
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
    email: ErasedValue,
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
  // temper:generated begin
  type Do =
    | DoOpen_order(OpenIn)
    | DoPay(PayIn)
    | DoClose(NoInput)
    | DoSettled(NoInput)
    | DoRemind(NoInput)
    | DoAdd_item(AddIn)
    | DoChange_some_item(ChangeSomeIn)
  type View = {
    id: OrderId,
    self: Row,
    item_record_rows: item_record::ItemId -> item_record::Row,
  }
  var order_record_rows: OrderId -> Row
  var order_record_out: List[Follow[Do, Msg, Ask]]
  action order_record_init: bool = all {
    order_record_rows' = Map(),
    order_record_out' = [],
  }
  action order_record_keep: bool = all {
    order_record_rows' = order_record_rows,
    order_record_out' = [],
  }
  action do_open_order(id: OrderId, i: OpenIn, c: Ctx): bool = {
    all {
      not(order_record_rows.keys().contains(id)),
      open_order_guard(i, c),
      order_record_rows' = order_record_rows.put(id, open_order_apply(i, c).next),
      order_record_out' = open_order_apply(i, c).follow,
      item_record::item_record_rows' = item_record::item_record_rows,
      item_record::item_record_out' = [],
    }
  }
  action do_pay(id: OrderId, i: PayIn, c: Ctx): bool = {
    val v: View = {
      id: id,
      self: order_record_rows.get(id),
      item_record_rows: children_of(item_record::item_record_rows, id),
    }
    all {
      order_record_rows.keys().contains(id),
      Set(Open).contains(v.self.status),
      pay_guard(v, i, c),
      order_record_rows' = order_record_rows.put(id, pay_apply(v, i, c).next.self),
      order_record_out' = pay_apply(v, i, c).follow,
      item_record::item_record_rows' = written_over(item_record::item_record_rows, pay_apply(v, i, c).next.item_record_rows),
      item_record::item_record_out' = [],
    }
  }
  action do_close(id: OrderId, i: NoInput, c: Ctx): bool = {
    val v: View = {
      id: id,
      self: order_record_rows.get(id),
      item_record_rows: children_of(item_record::item_record_rows, id),
    }
    all {
      order_record_rows.keys().contains(id),
      Set(Paid).contains(v.self.status),
      close_guard(v, i, c),
      order_record_rows' = order_record_rows.put(id, close_apply(v, i, c).next.self),
      order_record_out' = close_apply(v, i, c).follow,
      item_record::item_record_rows' = written_over(item_record::item_record_rows, close_apply(v, i, c).next.item_record_rows),
      item_record::item_record_out' = [],
    }
  }
  action do_settled(id: OrderId, i: NoInput, c: Ctx): bool = {
    val v: View = {
      id: id,
      self: order_record_rows.get(id),
      item_record_rows: children_of(item_record::item_record_rows, id),
    }
    all {
      order_record_rows.keys().contains(id),
      Set(Paid).contains(v.self.status),
      settled_guard(v, i, c),
      order_record_rows' = order_record_rows.put(id, settled_apply(v, i, c).next.self),
      order_record_out' = settled_apply(v, i, c).follow,
      item_record::item_record_rows' = written_over(item_record::item_record_rows, settled_apply(v, i, c).next.item_record_rows),
      item_record::item_record_out' = [],
    }
  }
  action do_remind(id: OrderId, i: NoInput, c: Ctx): bool = {
    val v: View = {
      id: id,
      self: order_record_rows.get(id),
      item_record_rows: children_of(item_record::item_record_rows, id),
    }
    all {
      order_record_rows.keys().contains(id),
      Set(Open, Paid).contains(v.self.status),
      remind_guard(v, i, c),
      order_record_rows' = order_record_rows.put(id, remind_apply(v, i, c).next.self),
      order_record_out' = remind_apply(v, i, c).follow,
      item_record::item_record_rows' = written_over(item_record::item_record_rows, remind_apply(v, i, c).next.item_record_rows),
      item_record::item_record_out' = [],
    }
  }
  action do_add_item(id: OrderId, i: AddIn, c: Ctx): bool = {
    val v: View = {
      id: id,
      self: order_record_rows.get(id),
      item_record_rows: children_of(item_record::item_record_rows, id),
    }
    all {
      order_record_rows.keys().contains(id),
      Set(Open).contains(v.self.status),
      add_item_guard(v, i, c),
      order_record_rows' = order_record_rows.put(id, add_item_apply(v, i, c).next.self),
      order_record_out' = add_item_apply(v, i, c).follow,
      item_record::item_record_rows' = written_over(item_record::item_record_rows, add_item_apply(v, i, c).next.item_record_rows),
      item_record::item_record_out' = [],
    }
  }
  action do_change_some_item(id: OrderId, i: ChangeSomeIn, c: Ctx): bool = {
    val v: View = {
      id: id,
      self: order_record_rows.get(id),
      item_record_rows: children_of(item_record::item_record_rows, id),
    }
    all {
      order_record_rows.keys().contains(id),
      Set(Open).contains(v.self.status),
      change_some_item_guard(v, i, c),
      order_record_rows' = order_record_rows.put(id, change_some_item_apply(v, i, c).next.self),
      order_record_out' = change_some_item_apply(v, i, c).follow,
      item_record::item_record_rows' = written_over(item_record::item_record_rows, change_some_item_apply(v, i, c).next.item_record_rows),
      item_record::item_record_out' = [],
    }
  }
  action order_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_total = oneOf(Set(0, 1, 2)) nondet k_code = oneOf(Set("a", "b")) nondet k_email = oneOf(Set("a", "b")) nondet k_customer = oneOf(wrapper_ids) nondet k_tags = oneOf(Set(Set(), Set("a", "b"))) nondet k_at = oneOf(wrapper_times) nondet k_who = oneOf(wrapper_people) nondet k_for_whom = oneOf(wrapper_users) nondet k_rate = oneOf(Set(0, 1, 2)) do_open_order(id, { total: k_total, code: k_code, email: k_email, customer: k_customer, tags: k_tags, at: k_at, who: k_who, for_whom: k_for_whom, rate: k_rate, }, c) },
      { nondet k_amount = oneOf(Set(0, 1, 2)) do_pay(id, { amount: k_amount, }, c) },
      { do_close(id, Nothing, c) },
      { do_settled(id, Nothing, c) },
      { do_remind(id, Nothing, c) },
      { nondet k_part = oneOf(Set("a", "b")) nondet k_quantity = oneOf(Set(0, 1, 2)) nondet k_file = oneOf(wrapper_blobs) do_add_item(id, { part: k_part, quantity: k_quantity, file: k_file, }, c) },
      { nondet k_part = oneOf(Set("a", "b")) nondet k_quantity = oneOf(Set(0, 1, 2)) do_change_some_item(id, { part: k_part, quantity: k_quantity, }, c) },
    }
  }
  // temper:generated end
}

module visit_record {
  import temper.* from "./temper"

  type VisitId = Id
  type Status = Waiting | Seen | Left
  type Row = {
    status: Status,
    times: int,
    mark: str,
    year: int,
    month: int,
    day: int,
    hour: int,
    minute: int,
    second: int,
    weekday: int,
  }
  type Msg = NoMsgs
  type Ask = NoAsks
  type VisitIn = { note: str }

  pure val record: RecordDecl = { name: "Visit", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "visit", from: Opening([Waiting, Seen]) },
    { name: "leave", from: Statuses([Seen]) },
  ]
  pure val initial: Row = {
    status: Waiting,
    times: 0,
    mark: "",
    year: 0,
    month: 0,
    day: 0,
    hour: 0,
    minute: 0,
    second: 0,
    weekday: 0,
  }

  pure def visit_guard(t: Row, i: VisitIn, c: Ctx): bool = require(i.note != "", "A visit says something.")
  pure def visit_apply(t: Row, i: VisitIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      ...t,
      status: Seen,
      times: t.times + 1,
      mark: digest(i.note),
      year: utc_year(c.now),
      month: utc_month(c.now),
      day: utc_day(c.now),
      hour: utc_hour(c.now),
      minute: utc_minute(c.now),
      second: utc_second(c.now),
      weekday: utc_weekday(c.now),
    },
    follow: [],
  }
  pure def leave_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def leave_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Left }, follow: [] }
  // temper:generated begin
  type Do =
    | DoVisit(VisitIn)
    | DoLeave(NoInput)
  var visit_record_rows: VisitId -> Row
  var visit_record_out: List[Follow[Do, Msg, Ask]]
  action visit_record_init: bool = all {
    visit_record_rows' = Map(),
    visit_record_out' = [],
  }
  action visit_record_keep: bool = all {
    visit_record_rows' = visit_record_rows,
    visit_record_out' = [],
  }
  action do_visit(id: VisitId, i: VisitIn, c: Ctx): bool = {
    all {
      visit_record_rows.keys().contains(id),
      Set(Waiting, Seen).contains(visit_record_rows.get(id).status),
      visit_guard(visit_record_rows.get(id), i, c),
      visit_record_rows' = visit_record_rows.put(id, visit_apply(visit_record_rows.get(id), i, c).next),
      visit_record_out' = visit_apply(visit_record_rows.get(id), i, c).follow,
    }
  }
  action do_visit_first(id: VisitId, i: VisitIn, c: Ctx): bool = {
    all {
      not(visit_record_rows.keys().contains(id)),
      visit_guard(initial, i, c),
      visit_record_rows' = visit_record_rows.put(id, visit_apply(initial, i, c).next),
      visit_record_out' = visit_apply(initial, i, c).follow,
    }
  }
  action do_leave(id: VisitId, i: NoInput, c: Ctx): bool = {
    all {
      visit_record_rows.keys().contains(id),
      Set(Seen).contains(visit_record_rows.get(id).status),
      leave_guard(visit_record_rows.get(id), i, c),
      visit_record_rows' = visit_record_rows.put(id, leave_apply(visit_record_rows.get(id), i, c).next),
      visit_record_out' = leave_apply(visit_record_rows.get(id), i, c).follow,
    }
  }
  action visit_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_note = oneOf(Set("a", "b")) do_visit(id, { note: k_note, }, c) },
      { nondet k_note = oneOf(Set("a", "b")) do_visit_first(id, { note: k_note, }, c) },
      { do_leave(id, Nothing, c) },
    }
  }
  // temper:generated end
}

module line_record {
  import temper.* from "./temper"

  type LineId = Id
  type Status = | Placed
  type Row = { status: Status, count: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Line", status: "status" }
  pure val moves: List[MoveDecl[Status]] = []
  pure val marks: List[Mark] = [ChildOf("Cart")]
  // temper:generated begin
  type Do =
    | NoMoveDeclared
  var line_record_rows: LineId -> Row
  var line_record_out: List[Follow[Do, Msg, Ask]]
  action line_record_init: bool = all {
    line_record_rows' = Map(),
    line_record_out' = [],
  }
  action line_record_keep: bool = all {
    line_record_rows' = line_record_rows,
    line_record_out' = [],
  }
  action line_record_step(c: Ctx): bool = line_record_keep
  // temper:generated end
}

module cart_record {
  import temper.* from "./temper"
  import line_record as line_record

  type CartId = Id
  type Status = | Filling
  type Row = { status: Status, lines: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddIn = { part: str }

  pure val record: RecordDecl = { name: "Cart", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "add_line", from: Opening([Filling]) }]
  pure val initial: Row = { status: Filling, lines: 0 }

  pure def add_line_guard(v: View, i: AddIn, c: Ctx): bool = require(i.part != "", "A line has a part.")
  pure def add_line_apply(v: View, i: AddIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: {
      ...v,
      self: { ...v.self, lines: v.self.lines + 1 },
      line_record_rows: v.line_record_rows.put(child_id(v.id, i.part), { status: line_record::Placed, count: 1 }),
    },
    follow: [],
  }
  // temper:generated begin
  type Do =
    | DoAdd_line(AddIn)
  type View = {
    id: CartId,
    self: Row,
    line_record_rows: line_record::LineId -> line_record::Row,
  }
  var cart_record_rows: CartId -> Row
  var cart_record_out: List[Follow[Do, Msg, Ask]]
  action cart_record_init: bool = all {
    cart_record_rows' = Map(),
    cart_record_out' = [],
  }
  action cart_record_keep: bool = all {
    cart_record_rows' = cart_record_rows,
    cart_record_out' = [],
  }
  action do_add_line(id: CartId, i: AddIn, c: Ctx): bool = {
    val v: View = {
      id: id,
      self: cart_record_rows.get(id),
      line_record_rows: children_of(line_record::line_record_rows, id),
    }
    all {
      cart_record_rows.keys().contains(id),
      Set(Filling).contains(v.self.status),
      add_line_guard(v, i, c),
      cart_record_rows' = cart_record_rows.put(id, add_line_apply(v, i, c).next.self),
      cart_record_out' = add_line_apply(v, i, c).follow,
      line_record::line_record_rows' = written_over(line_record::line_record_rows, add_line_apply(v, i, c).next.line_record_rows),
      line_record::line_record_out' = [],
    }
  }
  action do_add_line_first(id: CartId, i: AddIn, c: Ctx): bool = {
    val v: View = {
      id: id,
      self: initial,
      line_record_rows: children_of(line_record::line_record_rows, id),
    }
    all {
      not(cart_record_rows.keys().contains(id)),
      add_line_guard(v, i, c),
      cart_record_rows' = cart_record_rows.put(id, add_line_apply(v, i, c).next.self),
      cart_record_out' = add_line_apply(v, i, c).follow,
      line_record::line_record_rows' = written_over(line_record::line_record_rows, add_line_apply(v, i, c).next.line_record_rows),
      line_record::line_record_out' = [],
    }
  }
  action cart_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_part = oneOf(Set("a", "b")) do_add_line(id, { part: k_part, }, c) },
      { nondet k_part = oneOf(Set("a", "b")) do_add_line_first(id, { part: k_part, }, c) },
    }
  }
  // temper:generated end
}

module shop {
  import temper.* from "./temper"
  import item_record as item_record
  import customer_record as customer_record
  import order_record as order_record
  import visit_record as visit_record
  import line_record as line_record
  import cart_record as cart_record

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
  pure val integrations: List[IntegrationDecl] = [
    Secret({ name: "hook_key" }),
    Secret({ name: "query_key" }),
    Route({ name: "paid_hook", path: "/hooks/paid", middleware: "paid_verify", params: [{ name: "digest", value: "sha256" }, { name: "header", value: "x-signature" }, { name: "prefix", value: "sha256=" }], keys: ["hook_key"], event_id: None, moves: [{ when: [], move: "remind", id: FromBody("/id"), inputs: [] }] }),
    Destination({
      name: "payments", deadline: seconds(5), honours_keys: true, may_carry_personal_data: false,
      keeps_keys_for: Some(whole_days(1)), status_query: Some("/v1/status"), at_most_once: false,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: SecureHttp, host: "pay.example.com", port: 443, path_prefix: "/v1/", streamed: None }),
    }),
    Destination({
      name: "stream_out", deadline: seconds(5), honours_keys: false, may_carry_personal_data: true,
      keeps_keys_for: None, status_query: None, at_most_once: true,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: PlainHttp, host: "local.example.com", port: 8080, path_prefix: "/", streamed: Some(DeltasInNewlineJson) }),
    }),
    Destination({
      name: "calendar", deadline: milliseconds(500), honours_keys: true, may_carry_personal_data: true,
      keeps_keys_for: None, status_query: None, at_most_once: false,
      middleware: None, params: [], keys: [], reach: ReachService({ service: "google", tool: "add_event" }),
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
    {
      name: "paid_verify", source_hash: "bb5e4855d944f40195a5eb2bdcc80a961049c9b8d9a2d06cb6990acf1445e31e", form: VerifyingModule, input: "", answer: "",
      constraints: [],
    },
  ]
  pure val short_lived_replies: List[ShortLivedReply] = [
    { of: "stream_out", destroyed_by: None, expires_after: Some(minutes(1)) },
    { of: "score", destroyed_by: Some("close"), expires_after: None },
  ]
  pure val converters: List[ConverterDecl] = [
    { record: "Order", from_version: "00ff", by: "order_from_old" },
  ]
  pure val groups: List[str] = ["staff"]
  pure val roles: List[str] = ["manager"]
  pure val agent_kinds: List[str] = ["helper", "service"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Order", moves: ["open_order"] }), when: Always },
    { decide: Permit, who: CallerAgent, what: MovesOf({ record: "Order", moves: ["pay"] }), when: WhenHolds("owner_only") },
    { decide: Permit, who: CallerAgent, what: MovesOf({ record: "Order", moves: ["close"] }), when: WhenHolds("helper_of_the_owner") },
    { decide: Forbid, who: CallerAgentOfKind("service"), what: MovesOf({ record: "Order", moves: ["close"] }), when: Always },
    { decide: Permit, who: CallerAgentOfKind("helper"), what: ReadsOf({ record: "Order", fields: OnlyFields(["total"]) }), when: Always },
    { decide: Permit, who: InGroup("staff"), what: ReadsOf({ record: "Order", fields: AllFields }), when: Always },
    { decide: Permit, who: HasRole("manager"), what: ReadsOf({ record: "Order", fields: OnlyFields(["total", "code"]) }), when: Always },
    { decide: Permit, who: ImportedApp("partner"), what: MovesOf({ record: "Customer", moves: ["greet"] }), when: Always },
    { decide: Forbid, who: CallerAnonymous, what: MovesOf({ record: "Order", moves: ["close"] }), when: Always },
    { decide: Permit, who: CallerApp, what: MovesOf({ record: "Customer", moves: ["greet"] }), when: Always },
    { decide: Permit, who: CallerPlatform, what: MovesOf({ record: "Customer", moves: ["join"] }), when: Always },
    { decide: Permit, who: AppOwners, what: ReadsOfApp(AppGrants), when: Always },
    { decide: Permit, who: InGroup("staff"), what: ReadsOfApp(AppEventStream), when: Always },
    { decide: Permit, who: HasRole("manager"), what: ReadsOfApp(AppPendingWork), when: Always },
    { decide: Permit, who: AppOwners, what: ReadsOfApp(AppVaultKeys), when: Always },
  ]
  pure val limits: List[LimitDecl] = [
    ModuleFuelLimit({ mod: "score", fuel: 1000 }),
    ModuleMemoryLimit({ mod: "score", bytes: 65536 }),
    ModuleCallsLimit({ mod: "charge", calls: 3 }),
    ChainBoundLimit(10),
    BlobSizeLimit({ record: "Item", field: "file", bytes: 1024 }),
  ]
  pure val templates: List[TemplateUse] = [{ prefix: "member", hash: "abcd" }]
  pure val parents: List[str] = ["00ff"]

  /// Cross-record: it reads two tables.
  val totals_and_customers: bool = rule(
    every_pair(order_record::order_record_rows, customer_record::customer_record_rows, (o, k) => o.total >= 0 or k.nick != ""),
    "An order has a total or its customer a nickname.",
  )
  val with_a_proof: bool = rule_proved(
    every_pair(order_record::order_record_rows, customer_record::customer_record_rows, (o, k) => o.total >= 0 or k.nick != ""),
    "An order has a total or its customer a nickname, by a helper fact.",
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
  /// The closed set of counts: how many, how many that meet a condition, and one field added up.
  val item_count: bool = rule(
    item_record::item_record_rows.keys().size() >= 0,
    "There are never fewer than no items.",
  )
  val large_item_count: bool = rule(
    item_record::item_record_rows.keys().filter(id => item_record::item_record_rows.get(id).quantity > 100).size() >= 0,
    "There are never fewer than no large items.",
  )
  val item_total: bool = rule(
    item_record::item_record_rows.keys().fold(0, (sum, id) => sum + item_record::item_record_rows.get(id).quantity) >= 0,
    "What items hold never adds up to less than nothing.",
  )
  /// In the policy's own terms, and read as they are.
  val anonymous_never_closes: bool = policy_rule(CallerAnonymous, MovesOf({ record: "Order", moves: ["close"] }), Forbid, "Nobody unknown closes an order.")
  // temper:generated begin
  var now: Time
  action init: bool = all {
    now' = wrapper_start,
    item_record::item_record_init,
    customer_record::customer_record_init,
    order_record::order_record_init,
    visit_record::visit_record_init,
    line_record::line_record_init,
    cart_record::cart_record_init,
  }
  action step: bool = {
    nondet principal = oneOf(wrapper_people_of(Set("helper", "service")))
    val c: Ctx = { now: now, principal: principal, cause: ByRequest }
    all {
      now' = after(now, seconds(1)),
      any {
        all {
          item_record::item_record_step(c),
          customer_record::customer_record_keep,
          order_record::order_record_keep,
          visit_record::visit_record_keep,
          line_record::line_record_keep,
          cart_record::cart_record_keep,
        },
        all {
          customer_record::customer_record_step(c),
          item_record::item_record_keep,
          order_record::order_record_keep,
          visit_record::visit_record_keep,
          line_record::line_record_keep,
          cart_record::cart_record_keep,
        },
        all {
          order_record::order_record_step(c),
          customer_record::customer_record_keep,
          visit_record::visit_record_keep,
          line_record::line_record_keep,
          cart_record::cart_record_keep,
        },
        all {
          visit_record::visit_record_step(c),
          item_record::item_record_keep,
          customer_record::customer_record_keep,
          order_record::order_record_keep,
          line_record::line_record_keep,
          cart_record::cart_record_keep,
        },
        all {
          line_record::line_record_step(c),
          item_record::item_record_keep,
          customer_record::customer_record_keep,
          order_record::order_record_keep,
          visit_record::visit_record_keep,
          cart_record::cart_record_keep,
        },
        all {
          cart_record::cart_record_step(c),
          item_record::item_record_keep,
          customer_record::customer_record_keep,
          order_record::order_record_keep,
          visit_record::visit_record_keep,
        },
      },
    }
  }
  // temper:generated end
}
