// Spoke and Chain: a small bicycle repair shop, invented for this run. Customers bring bikes in, a job is quoted, accepted,
// takes its part out of stock, goes on a mechanic's bench, is invoiced, and the invoice is charged to a card outside.
module customer_record {
  import temper.* from "./temper"

  type CustomerId = Id
  type Status = Active | Closed
  type Row = { status: Status, email: str, name: str, jobs: int, owed: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type SignUpIn = { email: str, name: str }
  type OweIn = { amount: int }

  pure val record: RecordDecl = { name: "Customer", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "sign_up", from: FirstMove },
    { name: "new_job", from: Statuses([Active]) },
    { name: "owe", from: Statuses([Active]) },
    { name: "settle", from: Statuses([Active]) },
    { name: "close_account", from: Statuses([Active]) },
  ]
  pure val marks: List[Mark] = [
    AlternateId({ name: "email", fields: ["email"] }),
    MoveSays({ move: "sign_up", says: "A customer comes to the shop for the first time." }),
  ]

  pure def sign_up_guard(i: SignUpIn, c: Ctx): bool = require(i.email != "", "A customer has an email.")
  pure def sign_up_apply(i: SignUpIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Active, email: i.email, name: i.name, jobs: 0, owed: 0 }, follow: [],
  }
  pure def new_job_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def new_job_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, jobs: t.jobs + 1 }, follow: [] }
  pure def owe_guard(t: Row, i: OweIn, c: Ctx): bool = require(i.amount >= 0, "A debt is never below zero.")
  pure def owe_apply(t: Row, i: OweIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, owed: t.owed + i.amount }, follow: [] }
  pure def settle_guard(t: Row, i: OweIn, c: Ctx): bool = and {
    require(i.amount >= 0, "A payment is never below zero."),
    require(t.owed >= i.amount, "A customer can't settle more than they owe."),
  }
  pure def settle_apply(t: Row, i: OweIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, owed: t.owed - i.amount }, follow: [] }
  pure def close_account_guard(t: Row, i: NoInput, c: Ctx): bool = require(t.owed == 0, "An account that owes stays open.")
  pure def close_account_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Closed }, follow: [] }

  val never_owes_below_zero: bool = rule(every(customer_record_rows, one => one.owed >= 0), "A customer's debt is never below zero.")
  // temper:generated begin
  // temper:generated end
}

module part_record {
  import temper.* from "./temper"

  type PartId = Id
  type Status = Stocked | Discontinued
  type Row = { status: Status, sku: str, stock: int, price: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type ListIn = { sku: str, price: int }
  type CountIn = { count: int }

  pure val record: RecordDecl = { name: "Part", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "list_part", from: FirstMove },
    { name: "receive", from: Statuses([Stocked]) },
    { name: "take", from: Statuses([Stocked]) },
    { name: "put_back", from: Statuses([Stocked, Discontinued]) },
    { name: "discontinue", from: Statuses([Stocked]) },
  ]
  pure val marks: List[Mark] = [AlternateId({ name: "sku", fields: ["sku"] })]

  pure def list_part_guard(i: ListIn, c: Ctx): bool = require(i.price >= 0, "A part's price is never below zero.")
  pure def list_part_apply(i: ListIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Stocked, sku: i.sku, stock: 0, price: i.price }, follow: [] }
  pure def receive_guard(t: Row, i: CountIn, c: Ctx): bool = require(i.count >= 1, "A delivery holds at least one.")
  pure def receive_apply(t: Row, i: CountIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, stock: t.stock + i.count }, follow: [] }
  pure def take_guard(t: Row, i: CountIn, c: Ctx): bool = and {
    require(i.count >= 1, "A job takes at least one."),
    require(t.stock >= i.count, "There aren't that many on the shelf."),
  }
  pure def take_apply(t: Row, i: CountIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, stock: t.stock - i.count }, follow: [] }
  pure def put_back_guard(t: Row, i: CountIn, c: Ctx): bool = require(i.count >= 1, "A part put back is at least one.")
  pure def put_back_apply(t: Row, i: CountIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, stock: t.stock + i.count }, follow: [] }
  pure def discontinue_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def discontinue_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Discontinued }, follow: [] }

  val stock_never_below_zero: bool = rule(every(part_record_rows, one => one.stock >= 0), "A part's stock is never below zero.")
  // temper:generated begin
  // temper:generated end
}

module mechanic_record {
  import temper.* from "./temper"

  type MechanicId = Id
  type Status = OnShift | OffShift
  type Row = { status: Status, name: str, bench_load: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type HireIn = { name: str }

  pure val record: RecordDecl = { name: "Mechanic", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "hire", from: FirstMove },
    { name: "clock_off", from: Statuses([OnShift]) },
    { name: "clock_on", from: Statuses([OffShift]) },
    { name: "take_job", from: Statuses([OnShift]) },
    { name: "free_bench", from: Statuses([OnShift, OffShift]) },
  ]

  pure def hire_guard(i: HireIn, c: Ctx): bool = true
  pure def hire_apply(i: HireIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: OnShift, name: i.name, bench_load: 0 }, follow: [] }
  pure def clock_off_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def clock_off_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: OffShift }, follow: [] }
  pure def clock_on_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def clock_on_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: OnShift }, follow: [] }
  pure def take_job_guard(t: Row, i: NoInput, c: Ctx): bool = require(t.bench_load < 3, "A bench holds three jobs at most.")
  pure def take_job_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, bench_load: t.bench_load + 1 }, follow: [] }
  pure def free_bench_guard(t: Row, i: NoInput, c: Ctx): bool = require(t.bench_load >= 1, "The bench is empty.")
  pure def free_bench_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, bench_load: t.bench_load - 1 }, follow: [] }

  val bench_is_never_overfull: bool = rule(every(mechanic_record_rows, one => one.bench_load >= 0 and one.bench_load <= 3), "A bench holds nought to three jobs.")
  // temper:generated begin
  // temper:generated end
}

module job_record {
  import temper.* from "./temper"
  import customer_record as customer_record
  import part_record as part_record
  import mechanic_record as mechanic_record

  type JobId = Id
  type Status = Quoted | Reserving | Ready | Benching | OnBench | Done | Declined | Expired | Short
  type Row = {
    status: Status, customer: customer_record::CustomerId, part: part_record::PartId, mechanic: mechanic_record::MechanicId,
    count: int, labour: int, written_by: User, bench_mismatch: bool,
  }
  type Msg = DoNew_job(NoInput) | DoTake({ count: int }) | DoPut_back({ count: int }) | DoTake_job(NoInput) | DoFree_bench(NoInput)
  type Ask = NoAsks
  type QuoteIn = { customer: customer_record::CustomerId, part: part_record::PartId, mechanic: mechanic_record::MechanicId, count: int, labour: int }

  pure val record: RecordDecl = { name: "Job", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "quote", from: FirstMove },
    { name: "accept", from: Statuses([Quoted]) },
    { name: "decline", from: Statuses([Quoted]) },
    { name: "expire", from: Statuses([Quoted]) },
    { name: "parts_held", from: Statuses([Reserving]) },
    { name: "parts_short", from: Statuses([Reserving]) },
    { name: "to_bench", from: Statuses([Ready]) },
    { name: "on_bench", from: Statuses([Benching]) },
    { name: "bench_full", from: Statuses([Benching]) },
    { name: "finish", from: Statuses([OnBench]) },
    { name: "bench_was_empty", from: Statuses([Done]) },
  ]
  pure val timers: List[TimerDecl] = [
    { name: "quote_lapses", fires: "expire", when: WaitFor(whole_days(7)) },
  ]

  pure def quote_guard(i: QuoteIn, c: Ctx): bool = and {
    require(i.count >= 1, "A job needs at least one part."),
    require(i.labour >= 0, "Labour is never below zero."),
  }
  pure def quote_apply(i: QuoteIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Quoted, customer: i.customer, part: i.part, mechanic: i.mechanic, count: i.count, labour: i.labour, written_by: acting_for(c), bench_mismatch: false },
    follow: [ArmTimer({ timer: "quote_lapses", input: DoExpire(Nothing) })],
  }
  pure def accept_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def accept_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Reserving },
    follow: [
      CancelTimer("quote_lapses"),
      SendToRecord({ to: t.part, msg: DoTake({ count: t.count }), paths: { ...no_paths, applied: Some("parts_held"), refused: Some("parts_short") } }),
    ],
  }
  pure def decline_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def decline_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Declined }, follow: [CancelTimer("quote_lapses")] }
  pure def expire_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "Only the clock expires a quote.")
  pure def expire_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Expired }, follow: [] }
  pure def parts_held_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def parts_held_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Ready }, follow: [] }
  pure def parts_short_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def parts_short_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Short }, follow: [] }
  pure def to_bench_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def to_bench_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Benching },
    follow: [SendToRecord({ to: t.mechanic, msg: DoTake_job(Nothing), paths: { ...no_paths, applied: Some("on_bench"), refused: Some("bench_full") } })],
  }
  pure def on_bench_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def on_bench_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: OnBench }, follow: [] }
  pure def bench_full_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def bench_full_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Ready }, follow: [] }
  pure def finish_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def finish_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Done },
    follow: [SendToRecord({ to: t.mechanic, msg: DoFree_bench(Nothing), paths: { ...no_paths, refused: Some("bench_was_empty") } })],
  }
  pure def bench_was_empty_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def bench_was_empty_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, bench_mismatch: true }, follow: [] }

  val labour_never_below_zero: bool = rule(every(job_record_rows, one => one.labour >= 0 and one.count >= 1), "A job's labour is never below zero, and it holds a part.")
  // temper:generated begin
  // temper:generated end
}

module invoice_record {
  import temper.* from "./temper"
  import customer_record as customer_record
  import job_record as job_record

  type InvoiceId = Id
  type Status = Raised | Charging | Paid | Declined | Unsure | Overdue | WrittenOff | Disputed
  type Row = { status: Status, job: job_record::JobId, customer: customer_record::CustomerId, amount: int, charge_ref: str, unsettled: bool, terms: Millis }
  type Msg = DoOwe({ amount: int }) | DoSettle({ amount: int })
  type Ask = ChargeCard({ amount: int, reference: str })
  type RaiseIn = { job: job_record::JobId, customer: customer_record::CustomerId, amount: int, reference: str, terms: Millis }

  pure val record: RecordDecl = { name: "Invoice", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "raise_it", from: FirstMove },
    { name: "charge", from: Statuses([Raised, Declined, Overdue]) },
    { name: "charged", from: Statuses([Charging]) },
    { name: "card_declined", from: Statuses([Charging]) },
    { name: "charge_unsure", from: Statuses([Charging]) },
    { name: "fall_due", from: Statuses([Raised, Declined]) },
    { name: "write_off", from: Statuses([Overdue]) },
    { name: "not_on_account", from: Statuses([Raised]) },
    { name: "not_settled", from: Statuses([Paid]) },
  ]
  pure val timers: List[TimerDecl] = [
    { name: "terms_end", fires: "fall_due", when: WaitFromRecord },
  ]

  pure def terms_end_wait(t: Row): Millis = t.terms
  pure def raise_it_guard(i: RaiseIn, c: Ctx): bool = require(i.amount >= 0, "An invoice is never below zero.")
  pure def raise_it_apply(i: RaiseIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Raised, job: i.job, customer: i.customer, amount: i.amount, charge_ref: i.reference, unsettled: false, terms: i.terms },
    follow: [
      ArmTimer({ timer: "terms_end", input: DoFall_due(Nothing) }),
      SendToRecord({ to: i.customer, msg: DoOwe({ amount: i.amount }), paths: { ...no_paths, refused: Some("not_on_account") } }),
    ],
  }
  pure def charge_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def charge_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Charging },
    follow: [
      CallOutside({
        destination: "card_gateway",
        request: ChargeCard({ amount: t.amount, reference: t.charge_ref }),
        paths: { applied: Some("charged"), failed: Some("card_declined"), unknown: Some("charge_unsure"), refused: Some("card_declined") },
      }),
    ],
  }
  pure def charged_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def charged_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Paid },
    follow: [
      CancelTimer("terms_end"),
      SendToRecord({ to: t.customer, msg: DoSettle({ amount: t.amount }), paths: { ...no_paths, refused: Some("not_settled") } }),
    ],
  }
  pure def card_declined_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def card_declined_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Declined }, follow: [] }
  pure def charge_unsure_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def charge_unsure_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Unsure }, follow: [] }
  pure def fall_due_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "Only the clock makes an invoice overdue.")
  pure def fall_due_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Overdue }, follow: [] }
  pure def not_on_account_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def not_on_account_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Disputed }, follow: [CancelTimer("terms_end")] }
  pure def not_settled_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def not_settled_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, unsettled: true }, follow: [] }
  pure def write_off_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def write_off_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: WrittenOff }, follow: [] }

  val amount_never_below_zero: bool = rule(every(invoice_record_rows, one => one.amount >= 0), "An invoice's amount is never below zero.")
  // temper:generated begin
  // temper:generated end
}

module spoke_and_chain {
  import temper.* from "./temper"
  import customer_record as customer_record
  import part_record as part_record
  import mechanic_record as mechanic_record
  import job_record as job_record
  import invoice_record as invoice_record

  pure val integrations: List[IntegrationDecl] = [
    Destination({
      name: "card_gateway", deadline: seconds(5), honours_keys: true, may_carry_personal_data: false, keeps_keys_for: Some(whole_days(1)),
      status_query: None, at_most_once: false,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: PlainHttp, host: "127.0.0.1", port: 18099, path_prefix: "/charge", streamed: None }),
    }),
  ]

  // A rule across two record types: however a job and an invoice stand, neither has a negative money figure.
  val money_across_jobs_and_invoices: bool = rule(
    every_pair(job_record::job_record_rows, invoice_record::invoice_record_rows, (job, inv) => job.labour + inv.amount >= 0),
    "A job's labour and any invoice's amount are never below zero together.",
  )

  pure val roles: List[str] = ["manager"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Customer", moves: ["sign_up", "new_job", "owe", "settle", "close_account"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Part", moves: ["list_part", "receive", "take", "put_back", "discontinue"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Mechanic", moves: ["hire", "clock_off", "clock_on", "take_job", "free_bench"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Job", moves: ["quote", "accept", "decline", "expire", "to_bench", "finish"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Invoice", moves: ["raise_it", "charge", "fall_due"] }), when: Always },
    { decide: Permit, who: HasRole("manager"), what: MovesOf({ record: "Invoice", moves: ["write_off"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Customer", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Part", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Mechanic", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Job", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Invoice", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
