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

module spoke_and_chain {
  import temper.* from "./temper"
  import customer_record as customer_record
  import part_record as part_record
  import mechanic_record as mechanic_record



  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Customer", moves: ["sign_up", "new_job", "owe", "settle", "close_account"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Part", moves: ["list_part", "receive", "take", "put_back", "discontinue"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Mechanic", moves: ["hire", "clock_off", "clock_on", "take_job", "free_bench"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Customer", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Part", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Mechanic", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
