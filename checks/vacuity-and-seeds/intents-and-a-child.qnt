// A hive and its one cell, each moved by an intent: the hive's pull asks for its build, which writes the hive and puts
// its cell, and its fill asks for its cell's cap, an intent on a child. So one commit an intent made writes two records,
// and another moves a child, not the record that asked for it. Admission takes it past the vacuity checks, and the seed
// program holds each such commit to the record its asking commit named. A pull and a fill each come once, and only an
// intent builds or caps, so no intent is refused. For checks/85-vacuity-and-seeds. It says nothing of any hive.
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

  pure def cap_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_intent(c), "Only a fill caps a cell.")
  pure def cap_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Capped }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module hive_record {
  import temper.* from "./temper"
  import cell_record as cell_record

  type HiveId = Id
  type Status = Empty | Pulled | Built | Filled
  type Row = { status: Status, cells: int }
  type Msg = DoCap(NoInput)
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Hive", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "found", from: FirstMove },
    { name: "pull", from: Statuses([Empty]) },
    { name: "build", from: Statuses([Pulled]) },
    { name: "fill", from: Statuses([Built]) },
  ]

  pure def found_guard(i: NoInput, c: Ctx): bool = true
  pure def found_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Empty, cells: 0 }, follow: [] }
  /// What it asks for is a later move of the same hive, which the kernel delivers.
  pure def pull_guard(v: View, i: NoInput, c: Ctx): bool = true
  pure def pull_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, status: Pulled } },
    follow: [Intent(DoBuild(Nothing))],
  }
  /// Only a pull's intent builds a hive, and building it puts its cell.
  pure def build_guard(v: View, i: NoInput, c: Ctx): bool = require(by_intent(c), "Only a pull builds a hive.")
  pure def build_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: {
      ...v,
      self: { ...v.self, status: Built, cells: v.self.cells + 1 },
      cell_record_rows: v.cell_record_rows.put(child_id(v.id, "a"), { status: cell_record::Open }),
    },
    follow: [],
  }
  /// What it asks for is a later move of its cell, which the kernel delivers.
  pure def fill_guard(v: View, i: NoInput, c: Ctx): bool = true
  pure def fill_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, status: Filled } },
    follow: [IntentOnChild({ child: child_id(v.id, "a"), msg: DoCap(Nothing) })],
  }
  // temper:generated begin
  // temper:generated end
}

module hives {
  import temper.* from "./temper"
  import cell_record as cell_record
  import hive_record as hive_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Hive", moves: ["found", "pull", "build", "fill"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Cell", moves: ["cap"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
