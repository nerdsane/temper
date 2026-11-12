// Two record types each declaring a move named `add` (decision 191 (o)), each enabled from a level of zero: admitted, each
// add shown enabled by the search of its own type, though the other type's add never moves there (DST findings 197). For
// checks/85-vacuity-and-seeds.
module shelf_record {
  import temper.* from "./temper"

  type ShelfId = Id
  type ShelfStatus = | Stocked
  type Row = { status: ShelfStatus, level: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddIn = { level: int }

  pure val record: RecordDecl = { name: "Shelf", status: "status" }
  pure val moves: List[MoveDecl[ShelfStatus]] = [{ name: "add", from: FirstMove }]

  pure def add_guard(i: AddIn, c: Ctx): bool = require(i.level >= 0, "A shelf is added at a level of zero or more.")
  pure def add_apply(i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Stocked, level: i.level }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module crate_record {
  import temper.* from "./temper"

  type CrateId = Id
  type CrateStatus = | Packed
  type Row = { status: CrateStatus, level: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddIn = { level: int }

  pure val record: RecordDecl = { name: "Crate", status: "status" }
  pure val moves: List[MoveDecl[CrateStatus]] = [{ name: "add", from: FirstMove }]

  pure def add_guard(i: AddIn, c: Ctx): bool = require(i.level >= 0, "A crate is added at a level of zero or more.")
  pure def add_apply(i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Packed, level: i.level }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module store {
  import temper.* from "./temper"
  import shelf_record as shelf_record
  import crate_record as crate_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Shelf", moves: ["add"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Crate", moves: ["add"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
