// A belfry, written for scenarios/suite (S-WORK-01): real Quint through the one loader and real admission. A tower is
// founded and hangs four bells, its children, so the tower and its bells are one actor. Each bell, once armed, arms the
// same timer, `toll`, on itself, and the timer's fire rings that bell. A timer is "fire action A on record R at time T",
// so four bells of one tower armed one after another must all ring, each once, in the order they were armed: an arming
// on one bell never replaces another bell's. It says nothing true of any bell.
module bell_record {
  import temper.* from "./temper"

  type BellId = Id
  type Status = Hung | Armed | Rung
  type Row = { status: Status, rings: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Bell", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "arm", from: Statuses([Hung]) },
    { name: "ring", from: Statuses([Armed]) },
  ]
  pure val marks: List[Mark] = [ChildOf("Tower")]
  pure val timers: List[TimerDecl] = [
    { name: "toll", fires: "ring", when: WaitFor(seconds(30)) },
  ]

  pure def arm_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def arm_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Armed },
    follow: [ArmTimer({ timer: "toll", input: DoRing(Nothing) })],
  }
  pure def ring_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "Only its toll rings a bell.")
  pure def ring_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Rung, rings: t.rings + 1 },
    follow: [],
  }
  // temper:generated begin
  // temper:generated end
}

module tower_record {
  import temper.* from "./temper"
  import bell_record as bell_record

  type TowerId = Id
  type Status = Bare | Hung
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Tower", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "found", from: FirstMove },
    { name: "hang", from: Statuses([Bare]) },
  ]

  pure def found_guard(i: NoInput, c: Ctx): bool = true
  pure def found_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Bare }, follow: [] }
  pure def hang_guard(v: View, i: NoInput, c: Ctx): bool = true
  pure def hang_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: {
      ...v,
      self: { ...v.self, status: Hung },
      bell_record_rows: v.bell_record_rows
        .put(child_id(v.id, "a"), { status: bell_record::Hung, rings: 0 })
        .put(child_id(v.id, "b"), { status: bell_record::Hung, rings: 0 })
        .put(child_id(v.id, "c"), { status: bell_record::Hung, rings: 0 })
        .put(child_id(v.id, "d"), { status: bell_record::Hung, rings: 0 }),
    },
    follow: [],
  }
  // temper:generated begin
  // temper:generated end
}

module belfry {
  import temper.* from "./temper"
  import bell_record as bell_record
  import tower_record as tower_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Tower", moves: ["found", "hang"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Bell", moves: ["arm", "ring"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Tower", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Bell", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
