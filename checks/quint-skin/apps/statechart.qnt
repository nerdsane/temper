// A statechart, as the library's shorthand writes it and its written rules flatten it (S-IR-04). A superstate is a
// named set of statuses, kept for the sheet. A region is a second payload-free field. History is an explicit field.
// Entry or exit behaviour is a helper the apply defs call, so a self-transition runs it only if its apply calls it.
// A delayed transition is the one timer kind. Nothing arms on entry: a move arms a timer only by saying so.
module lamp_record {
  import temper.* from "./temper"

  type LampId = Id
  type Status = Off | Dim | Bright
  /// A region of its own, which moves whatever the status does.
  type Fan = FanStill | FanTurning
  type Row = {
    status: Status,
    fan: Fan,
    /// The history: the status to come back to.
    last_lit: Status,
    /// What the entry and exit helpers count, so that running one shows.
    entries: int,
    exits: int,
    nudges: int,
  }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Lamp", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "install", from: FirstMove },
    { name: "switch_on", from: Statuses([Off]) },
    { name: "brighten", from: Statuses([Dim]) },
    { name: "dim_down", from: Statuses([Bright]) },
    { name: "nudge", from: Statuses([Bright]) },
    { name: "relight", from: Statuses([Bright]) },
    { name: "switch_off", from: Statuses([Dim, Bright]) },
    { name: "come_back", from: Statuses([Off]) },
    { name: "spin_up", from: Statuses([Off, Dim, Bright]) },
  ]
  pure val marks: List[Mark] = [Superstate({ name: "Lit", statuses: ["Dim", "Bright"] })]
  pure val timers: List[TimerDecl] = [{ name: "dim_later", fires: "dim_down", when: WaitFor(seconds(30)) }]

  /// Entering a lit status.
  pure def entering(t: Row): int = t.entries + 1
  /// Leaving a lit status.
  pure def leaving(t: Row): int = t.exits + 1

  pure def install_guard(i: NoInput, c: Ctx): bool = true
  pure def install_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Off, fan: FanStill, last_lit: Dim, entries: 0, exits: 0, nudges: 0 },
    follow: [],
  }
  pure def switch_on_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def switch_on_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Dim, entries: entering(t) },
    follow: [],
  }
  pure def brighten_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def brighten_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Bright, entries: entering(t) },
    follow: [ArmTimer({ timer: "dim_later", input: DoDim_down(Nothing) })],
  }
  pure def dim_down_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def dim_down_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Dim, entries: entering(t) },
    follow: [],
  }
  /// A self-transition that calls no helper: it goes from Bright to Bright, and enters nothing.
  pure def nudge_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def nudge_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Bright, nudges: t.nudges + 1 },
    follow: [],
  }
  /// A self-transition that calls both, so each runs once, because its apply says so.
  pure def relight_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def relight_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Bright, exits: leaving(t), entries: entering(t) },
    follow: [],
  }
  pure def switch_off_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def switch_off_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Off, last_lit: t.status, exits: leaving(t) },
    follow: [],
  }
  pure def come_back_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def come_back_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: t.last_lit, entries: entering(t) },
    follow: [],
  }
  pure def spin_up_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def spin_up_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, fan: FanTurning },
    follow: [],
  }
}

module lamps {
  import temper.* from "./temper"
  import lamp_record as lamp_record
}
