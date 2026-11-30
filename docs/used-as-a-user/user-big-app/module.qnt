// Spoke and Chain: a small bicycle repair shop, invented for this run. Customers bring bikes in, a job is quoted, accepted,
// takes its part out of stock, goes on a mechanic's bench, is invoiced, and the invoice is charged to a card outside.
module part_record {
  import temper.* from "./temper"

  type PartId = Id
  type Status = Stocked | Discontinued
  type Row = { status: Status, sku: str, stock: int, price: int }
  type Msg = NoMsgs
  type Ask = PriceIt({ cost: int })
  type ListIn = { sku: str, price: int }
  type CountIn = { count: int }

  pure val record: RecordDecl = { name: "Part", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "list_part", from: FirstMove },
    { name: "receive", from: Statuses([Stocked]) },
    { name: "take", from: Statuses([Stocked]) },
    { name: "put_back", from: Statuses([Stocked, Discontinued]) },
    { name: "discontinue", from: Statuses([Stocked]) },
    { name: "priced", from: Statuses([Stocked]) },
  ]
  pure val marks: List[Mark] = [AlternateId({ name: "sku", fields: ["sku"] })]

  pure def list_part_guard(i: ListIn, c: Ctx): bool = require(i.price >= 0, "A part's price is never below zero.")
  pure def list_part_apply(i: ListIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Stocked, sku: i.sku, stock: 0, price: i.price }, follow: [RunModule({ mod: "markup", input: PriceIt({ cost: i.price }), paths: { ...no_module_paths, applied: ["priced"] } })] }
  pure def receive_guard(t: Row, i: CountIn, c: Ctx): bool = require(i.count >= 1, "A delivery holds at least one.")
  pure def receive_apply(t: Row, i: CountIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, stock: t.stock + i.count }, follow: [] }
  pure def take_guard(t: Row, i: CountIn, c: Ctx): bool = and {
    require(i.count >= 1, "A job takes at least one."),
    require(t.stock >= i.count, "There aren't that many on the shelf."),
  }
  pure def take_apply(t: Row, i: CountIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, stock: t.stock - i.count }, follow: [] }
  pure def put_back_guard(t: Row, i: CountIn, c: Ctx): bool = require(i.count >= 1, "A part put back is at least one.")
  pure def put_back_apply(t: Row, i: CountIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, stock: t.stock + i.count }, follow: [] }
  pure def priced_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def priced_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def discontinue_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def discontinue_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Discontinued }, follow: [] }

  // temper:generated begin
  // temper:generated end
}

module spoke_and_chain {
  import temper.* from "./temper"
  import part_record as part_record



  type MarkupIn = { cost: int }
  type MarkupOut = { price: int }
  pure val modules: List[ModuleDecl] = [
    { name: "markup", source_hash: "0000000000000000000000000000000000000000000000000000000000000000", form: PureModule, input: "MarkupIn", answer: "MarkupOut", constraints: [] },
  ]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Part", moves: ["list_part", "receive", "take", "put_back", "discontinue"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Part", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
