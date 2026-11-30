// One entity group whose children read it (decision 204 (c); S-IR-04, section 0, S-WORK-05): a space and its two child
// types, seats and tasks, each child made by its space's intent. A task's start reads its parent and its sibling seats;
// a seat's take reads its parent and asks the parent's noted as a later move of the group's one actor. Each child's
// module imports its parent's, so the space's leaves its children out and names their moves only by its Msg, and keeps
// the parts it made so that no make it asks is refused. Only the authored part is here: the check writes the marked part
// as an authoring tool would, and then the one loader reads it.
module space_record {
  import temper.* from "./temper"

  type SpaceId = Id
  type Status = Open | Paused
  type Row = { status: Status, noted: int, seats: Set[str], tasks: Set[str] }
  type Msg = DoPlace(NoInput) | DoPost(NoInput)
  type Ask = NoAsks
  type PartIn = { part: str }

  pure val record: RecordDecl = { name: "Space", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "add_seat", from: Statuses([Open]) },
    { name: "add_task", from: Statuses([Open]) },
    { name: "pause", from: Statuses([Open]) },
    { name: "resume", from: Statuses([Paused]) },
    { name: "noted", from: Statuses([Open, Paused]) },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Open, noted: 0, seats: Set(), tasks: Set() },
    follow: [],
  }
  pure def add_seat_guard(v: View, i: PartIn, c: Ctx): bool = and {
    require(i.part != "", "A seat has a part."),
    require(not(v.self.seats.contains(i.part)), "The space has no seat of that part yet."),
  }
  pure def add_seat_apply(v: View, i: PartIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, seats: v.self.seats.union(Set(i.part)) } },
    follow: [IntentOnChild({ child: child_id(v.id, i.part), msg: DoPlace(Nothing) })],
  }
  pure def add_task_guard(v: View, i: PartIn, c: Ctx): bool = and {
    require(i.part != "", "A task has a part."),
    require(not(v.self.tasks.contains(i.part)), "The space has no task of that part yet."),
  }
  pure def add_task_apply(v: View, i: PartIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, tasks: v.self.tasks.union(Set(i.part)) } },
    follow: [IntentOnChild({ child: child_id(v.id, i.part), msg: DoPost(Nothing) })],
  }
  pure def pause_guard(v: View, i: NoInput, c: Ctx): bool = true
  pure def pause_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, status: Paused } },
    follow: [],
  }
  pure def resume_guard(v: View, i: NoInput, c: Ctx): bool = true
  pure def resume_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, status: Open } },
    follow: [],
  }
  // Every move of the group is held to it, its children's among them, whose guards read the space by the parent's id.
  val noted_not_below_zero: bool = rule(every(space_record_rows, s => s.noted >= 0), "A space's count is never below zero.")
  pure def noted_guard(v: View, i: NoInput, c: Ctx): bool = require(by_intent(c), "A seat of the space notes it.")
  pure def noted_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, noted: v.self.noted + 1 } },
    follow: [],
  }
}

module seat_record {
  import temper.* from "./temper"
  import space_record as space_record

  type SeatId = Id
  type Status = Free | Taken
  type Row = { status: Status }
  type Msg = DoNoted(NoInput)
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Seat", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "place", from: FirstMove },
    { name: "take", from: Statuses([Free]) },
  ]
  pure val marks: List[Mark] = [ChildOf("Space")]

  pure def place_guard(i: NoInput, c: Ctx): bool = require(by_intent(c), "Its space places a seat.")
  pure def place_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Free }, follow: [] }
  // A seat's take reads its parent, and tells it by a later move of the group.
  pure def take_guard(v: View, i: NoInput, c: Ctx): bool =
    require(v.space_record_rows.get(parent_of(v.id)).status == space_record::Open, "Its space is open.")
  pure def take_apply(v: View, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...v.self, status: Taken },
    follow: [IntentOnChild({ child: parent_of(v.id), msg: DoNoted(Nothing) })],
  }
}

module task_record {
  import temper.* from "./temper"
  import space_record as space_record
  import seat_record as seat_record

  type TaskId = Id
  type Status = Waiting | Running
  type Row = { status: Status }
  type Msg = DoTake(NoInput)
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Task", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "post", from: FirstMove },
    { name: "start", from: Statuses([Waiting]) },
  ]
  pure val marks: List[Mark] = [ChildOf("Space")]

  pure def post_guard(i: NoInput, c: Ctx): bool = require(by_intent(c), "Its space posts a task.")
  pure def post_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Waiting }, follow: [] }
  // A task starts only while its space is open and one of its space's seats is free: its parent and its siblings, read
  // in its group's one actor.
  pure def start_guard(v: View, i: NoInput, c: Ctx): bool = and {
    require(v.space_record_rows.get(parent_of(v.id)).status == space_record::Open, "Its space is open."),
    require(
      v.seat_record_rows.keys().exists(seat => v.seat_record_rows.get(seat).status == seat_record::Free),
      "A seat of its space is free."
    ),
  }
  pure def start_apply(v: View, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...v.self, status: Running }, follow: [] }
}

module space {
  import temper.* from "./temper"
  import space_record as space_record
  import seat_record as seat_record
  import task_record as task_record

  pure val statements: List[Statement] = [
    {
      decide: Permit, who: CallerPerson, when: Always,
      what: MovesOf({ record: "Space", moves: ["open", "add_seat", "add_task", "pause", "resume", "noted"] }),
    },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Seat", moves: ["place", "take"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Task", moves: ["post", "start"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Space", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Seat", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Task", fields: AllFields }), when: Always },
  ]
}
