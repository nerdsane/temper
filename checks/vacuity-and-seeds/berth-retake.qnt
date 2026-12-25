// A berth that a boat may take and leave and that is told the time, each move with fourteen switches beside, and whose
// step rule says a berth is taken again only 120 seconds after its last take. Nothing holds it: telling a time, taking,
// telling a later time, leaving, which needs a tick since the take, and taking again within 120 seconds breaks it. Each
// move is past one action's budget as a request, so the first search stops before any state, and a search narrowed to
// the budget tries one value of each input, so it never tells two times, one after the other. Only a plan backward from
// the move that breaks the step rule names them, and a plan from the berth's first row cannot see that the leave must
// undo the first take, so the search plans again from the row it reached. Admission refuses it, naming the rule, on a
// run that takes, leaves and takes again, which replays through the whole app's step (t-v2-planned-step-rules). main
// 9f9dbc054 admits it, the rule runtime-enforced, since it planned only rules of one record. For
// checks/85-vacuity-and-seeds.
module berth_record {
  import temper.* from "./temper"

  type BerthId = Id
  type BerthStatus = Open | Closed
  type Row = { status: BerthStatus, boat: int, taken_at: int, clock: int, ticks: int, taken_tick: int, tuned: bool }
  type Msg = NoMsgs
  type Ask = NoAsks
  type TakeIn = { boat: int, s1: bool, s2: bool, s3: bool, s4: bool, s5: bool, s6: bool, s7: bool, s8: bool, s9: bool, s10: bool, s11: bool, s12: bool, s13: bool, s14: bool }
  type LeaveIn = { s1: bool, s2: bool, s3: bool, s4: bool, s5: bool, s6: bool, s7: bool, s8: bool, s9: bool, s10: bool, s11: bool, s12: bool, s13: bool, s14: bool }
  type TellIn = { clock: int, s1: bool, s2: bool, s3: bool, s4: bool, s5: bool, s6: bool, s7: bool, s8: bool, s9: bool, s10: bool, s11: bool, s12: bool, s13: bool, s14: bool }

  pure val record: RecordDecl = { name: "Berth", status: "status" }
  pure val moves: List[MoveDecl[BerthStatus]] = [
    { name: "open_berth", from: FirstMove },
    { name: "take", from: Statuses([Open]) },
    { name: "leave", from: Statuses([Open]) },
    { name: "tell", from: Statuses([Open]) },
    { name: "close_berth", from: Statuses([Open]) },
  ]

  pure def open_berth_guard(i: NoInput, c: Ctx): bool = true
  pure def open_berth_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open, boat: 0, taken_at: 0, clock: 0, ticks: 0, taken_tick: 0, tuned: false }, follow: [] }
  pure def take_guard(t: Row, i: TakeIn, c: Ctx): bool = and {
    require(t.boat == 0, "The berth is free."),
    require(i.boat > 0, "A boat is named."),
  }
  pure def take_apply(t: Row, i: TakeIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, boat: i.boat, taken_at: t.clock, taken_tick: t.ticks, tuned: i.s1 or i.s2 or i.s3 or i.s4 or i.s5 or i.s6 or i.s7 or i.s8 or i.s9 or i.s10 or i.s11 or i.s12 or i.s13 or i.s14 }, follow: [] }
  pure def leave_guard(t: Row, i: LeaveIn, c: Ctx): bool = and {
    require(t.boat != 0, "A boat holds the berth."),
    require(t.ticks > t.taken_tick, "The time was told since the take."),
  }
  pure def leave_apply(t: Row, i: LeaveIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, boat: 0, tuned: i.s1 or i.s2 or i.s3 or i.s4 or i.s5 or i.s6 or i.s7 or i.s8 or i.s9 or i.s10 or i.s11 or i.s12 or i.s13 or i.s14 }, follow: [] }
  pure def tell_guard(t: Row, i: TellIn, c: Ctx): bool = require(i.clock > t.clock, "Time goes on.")
  pure def tell_apply(t: Row, i: TellIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, clock: i.clock, ticks: t.ticks + 1, tuned: i.s1 or i.s2 or i.s3 or i.s4 or i.s5 or i.s6 or i.s7 or i.s8 or i.s9 or i.s10 or i.s11 or i.s12 or i.s13 or i.s14 }, follow: [] }
  pure def close_berth_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_berth_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Closed }, follow: [] }

  pure def retaken_after_120_seconds(before: Row, after_move: Row): bool = step_rule(
    (before.boat == 0 and after_move.boat != 0 and before.taken_at > 0) implies before.clock - before.taken_at >= 120,
    "A berth is taken again only 120 seconds after its last take."
  )
  // temper:generated begin
  // temper:generated end
}

module berth_retake {
  import temper.* from "./temper"
  import berth_record as berth_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Berth", moves: ["open_berth", "take", "leave", "tell", "close_berth"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
