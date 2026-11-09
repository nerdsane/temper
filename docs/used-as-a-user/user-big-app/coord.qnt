// Two records, and three rules across them: one that holds by each record alone, one that needs them to agree, and one false.
module till_record {
  import temper.* from "./temper"

  type TillId = Id
  type Status = Open | Shut
  type Row = { status: Status, cash: int, sku: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type SkuIn = { sku: str }
  type CashIn = { cash: int }

  pure val record: RecordDecl = { name: "Till", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open_till", from: FirstMove },
    { name: "add_cash", from: Statuses([Open]) },
    { name: "shut", from: Statuses([Open]) },
  ]
  pure def open_till_guard(i: SkuIn, c: Ctx): bool = true
  pure def open_till_apply(i: SkuIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open, cash: 0, sku: i.sku }, follow: [] }
  pure def add_cash_guard(t: Row, i: CashIn, c: Ctx): bool = require(i.cash >= 1, "Cash comes in positive.")
  pure def add_cash_apply(t: Row, i: CashIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, cash: t.cash + i.cash }, follow: [] }
  pure def shut_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def shut_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Shut }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module drawer_record {
  import temper.* from "./temper"

  type DrawerId = Id
  type Status = Full | Empty
  type Row = { status: Status, notes: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Drawer", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "fill", from: FirstMove },
    { name: "empty_it", from: Statuses([Full]) },
  ]
  pure def fill_guard(i: NoInput, c: Ctx): bool = true
  pure def fill_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Full, notes: 5 }, follow: [] }
  pure def empty_it_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def empty_it_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Empty, notes: 0 }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module till_app {
  import temper.* from "./temper"
  import till_record as till_record
  import drawer_record as drawer_record

  val holds_by_each_alone: bool = rule(
    every_pair(till_record::till_record_rows, drawer_record::drawer_record_rows, (till, drawer) => till.cash + drawer.notes >= 0),
    "A till's cash and a drawer's notes are never below zero together.",
  )
  val needs_them_to_agree: bool = rule(
    every_pair(till_record::till_record_rows, drawer_record::drawer_record_rows, (till, drawer) => till.status != till_record::Shut or drawer.status != drawer_record::Full),
    "No till is shut while a drawer is full.",
  )
  val no_two_tills_share_a_sku: bool = rule(
    every_two(till_record::till_record_rows, (one, other) => one.sku != other.sku),
    "No two tills share a sku.",
  )
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Till", moves: ["open_till", "add_cash", "shut"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Drawer", moves: ["fill", "empty_it"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
