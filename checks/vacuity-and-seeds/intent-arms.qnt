// A chime, one move of which asks for a later move of its own, and that move, which only an intent makes, arms a timer
// whose fire strikes the chime: so a timer's arming is an intent's commit. Admission takes it past the vacuity checks,
// and the seed program holds each fire to what its arming commit moved, an intent's commit among them. For
// checks/85-vacuity-and-seeds. A pull leaves the chime pulled, which nothing but its wind moves on from, so its wind is
// never refused, and the spring's fire finds it wound. It says nothing of any chime.
module chime_record {
  import temper.* from "./temper"

  type ChimeId = Id
  type ChimeStatus = Still | Pulled | Wound | Struck
  type Row = { status: ChimeStatus, pulls: int, strikes: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Chime", status: "status" }
  pure val moves: List[MoveDecl[ChimeStatus]] = [
    { name: "hang", from: FirstMove },
    { name: "pull", from: Statuses([Still, Struck]) },
    { name: "wind", from: Statuses([Pulled]) },
    { name: "strike", from: Statuses([Wound]) },
  ]
  pure val timers: List[TimerDecl] = [
    { name: "spring", fires: "strike", when: WaitFor(seconds(1)) },
  ]

  pure def hang_guard(i: NoInput, c: Ctx): bool = true
  pure def hang_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Still, pulls: 0, strikes: 0 },
    follow: [],
  }
  /// What it asks for is a later move of the same chime, which the kernel delivers.
  pure def pull_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def pull_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Pulled, pulls: t.pulls + 1 },
    follow: [Intent(DoWind(Nothing))],
  }
  /// Only a pull's intent winds a chime, and winding it arms its spring.
  pure def wind_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_intent(c), "Only a pull winds a chime.")
  pure def wind_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Wound },
    follow: [ArmTimer({ timer: "spring", input: DoStrike(Nothing) })],
  }
  pure def strike_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "Only its spring strikes a chime.")
  pure def strike_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Struck, strikes: t.strikes + 1 },
    follow: [],
  }
  // temper:generated begin
  // temper:generated end
}

module chimes {
  import temper.* from "./temper"
  import chime_record as chime_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Chime", moves: ["hang", "pull", "wind", "strike"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
