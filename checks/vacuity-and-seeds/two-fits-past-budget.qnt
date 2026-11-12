// read-inputs.qnt's lamp as a shelf, beside a crate that declares a move named `fit` too (decision 191 (o)): the shelf's
// fit has 16,384 assignments of its inputs, past what a search may try, so the shelf's search stops at its budget, and the
// basis says the vacuity of the shelf's fit was not shown, by its type, and not that the checker failed (DST findings 197).
// For checks/85-vacuity-and-seeds.
module crate_record {
  import temper.* from "./temper"

  type CrateId = Id
  type CrateStatus = | Packed
  type Row = { status: CrateStatus, level: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type FitIn = { level: int }

  pure val record: RecordDecl = { name: "Crate", status: "status" }
  pure val moves: List[MoveDecl[CrateStatus]] = [{ name: "fit", from: FirstMove }]

  pure def fit_guard(i: FitIn, c: Ctx): bool = require(i.level >= 0, "A crate is fitted at a level of zero or more.")
  pure def fit_apply(i: FitIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Packed, level: i.level }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module shelf_record {
  import temper.* from "./temper"

  type ShelfId = Id
  type Phase = Off | On
  type Row = { phase: Phase, level: int, s1: bool, s2: bool, s3: bool, s4: bool, s5: bool, s6: bool, s7: bool, s8: bool, s9: bool, s10: bool, s11: bool, s12: bool, s13: bool, s14: bool }
  type Msg = NoMsgs
  type Ask = NoAsks
  type FitIn = { level: int, s1: bool, s2: bool, s3: bool, s4: bool, s5: bool, s6: bool, s7: bool, s8: bool, s9: bool, s10: bool, s11: bool, s12: bool, s13: bool, s14: bool }
  type DimIn = { level: int }

  pure val record: RecordDecl = { name: "Shelf", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "fit", from: FirstMove },
    { name: "switch_on", from: Statuses([Off]) },
    { name: "dim", from: Statuses([On]) },
    { name: "switch_off", from: Statuses([On]) },
  ]

  pure def fit_guard(i: FitIn, c: Ctx): bool = require(i.level >= 0 or i.s1 or i.s2 or i.s3 or i.s4 or i.s5 or i.s6 or i.s7 or i.s8 or i.s9 or i.s10 or i.s11 or i.s12 or i.s13 or i.s14, "A shelf starts at a level of zero or more, or with a switch on.")
  pure def fit_apply(i: FitIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Off, level: i.level, s1: i.s1, s2: i.s2, s3: i.s3, s4: i.s4, s5: i.s5, s6: i.s6, s7: i.s7, s8: i.s8, s9: i.s9, s10: i.s10, s11: i.s11, s12: i.s12, s13: i.s13, s14: i.s14 }, follow: [] }
  pure def switch_on_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def switch_on_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: On }, follow: [] }
  pure def dim_guard(t: Row, i: DimIn, c: Ctx): bool = require(i.level >= 0 and i.level <= 10, "A shelf dims to a level from zero to ten.")
  pure def dim_apply(t: Row, i: DimIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, level: i.level }, follow: [] }
  pure def switch_off_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def switch_off_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Off }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module store {
  import temper.* from "./temper"
  import crate_record as crate_record
  import shelf_record as shelf_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Crate", moves: ["fit"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Shelf", moves: ["fit", "switch_on", "dim", "switch_off"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
