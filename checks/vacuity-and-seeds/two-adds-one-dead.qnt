// Two record types each declaring a move named `add` (decision 191 (o)): a shelf's, which any level from zero enables, and a
// crate's, whose guard asks for a level above ten and below five at once, so no state enables it. Admission refuses it at the
// vacuity checks, naming the crate's add and not the shelf's (DST findings 197). For checks/85-vacuity-and-seeds.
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

  pure def add_guard(i: AddIn, c: Ctx): bool = require(i.level > 10 and i.level < 5, "A crate is added above ten and below five at once.")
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
