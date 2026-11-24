// A hive that grows its one cell, and again only after the time of its last move, so a second grow, the kernel's now past that
// move, passes the guard and is refused for the cell already there. The step, asked at the last move's own time, finds
// the guard refusing: what a refusal after a clocked guard says hangs on the clock as the guard's own does. For
// checks/85-vacuity-and-seeds.
module cell_record {
  import temper.* from "./temper"

  type CellId = Id
  type Status = Open | Capped
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Cell", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "cap", from: Statuses([Open]) },
  ]
  pure val marks: List[Mark] = [ChildOf("Hive")]

  pure def cap_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def cap_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Capped }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module hive_record {
  import temper.* from "./temper"
  import cell_record as cell_record

  type HiveId = Id
  type Status = Open | Shut
  type Row = { status: Status, last: Time, grown: bool }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Hive", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "found", from: FirstMove },
    { name: "grow", from: Statuses([Open]) },
    { name: "shut", from: Statuses([Open]) },
  ]

  pure def found_guard(i: NoInput, c: Ctx): bool = true
  pure def found_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open, last: c.now, grown: false }, follow: [] }
  pure def grow_guard(v: View, i: NoInput, c: Ctx): bool = require(not(v.self.grown) or c.now > v.self.last, "A hive grows again only after its last move.")
  pure def grow_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: {
      ...v,
      self: { ...v.self, last: c.now, grown: true },
      cell_record_rows: v.cell_record_rows.put(child_id(v.id, "a"), { status: cell_record::Open }),
    },
    follow: [],
  }
  pure def shut_guard(v: View, i: NoInput, c: Ctx): bool = true
  pure def shut_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = { next: { ...v, self: { ...v.self, status: Shut } }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module hives {
  import temper.* from "./temper"
  import cell_record as cell_record
  import hive_record as hive_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Hive", moves: ["found", "grow", "shut"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Cell", moves: ["cap"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
