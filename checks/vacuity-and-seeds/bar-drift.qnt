// A gauge whose quarter-hourly timer asks a module for its bar on the level it holds, and whose answer takes the bar as its
// level: each fire hands the module what the last one wrote, so with the outside held the same on every fire the level
// still doubles, and on the tenth fire its own rule refuses the answer (a deployed app's bar, t-temper-v2-steady-input-dst).
// The explorer stands each module answer in by a value of its pools, which reads nothing the module does, so only a run
// of the real module finds it. The module is doubles (docs/first-run/modules/doubles.rs). Refused at admission, by the
// rule, the timer and the fire. bar-steady.qnt is the gauge fixed. For checks/85-vacuity-and-seeds. It says nothing of
// any gauge.
module gauge_record {
  import temper.* from "./temper"

  type GaugeId = Id
  type GaugeStatus = Running | Asked | Stopped
  type Row = { status: GaugeStatus, base: int, level: int }
  type Msg = NoMsgs
  type Ask = int
  type TookIn = { answer: int }

  pure val record: RecordDecl = { name: "Gauge", status: "status" }
  pure val moves: List[MoveDecl[GaugeStatus]] = [
    { name: "open", from: FirstMove },
    { name: "tick", from: Statuses([Running]) },
    { name: "refresh", from: Statuses([Running]) },
    { name: "took", from: Statuses([Asked]) },
    { name: "call_failed", from: Statuses([Asked]) },
    { name: "call_refused", from: Statuses([Asked]) },
    { name: "stop", from: Statuses([Running]) },
  ]
  pure val timers: List[TimerDecl] = [
    { name: "every_quarter_hour", fires: "tick", when: WaitFor(seconds(900)) },
  ]
  pure val bar_paths: ModulePaths = {
    applied: ["took"], failed: ["call_failed"], unknown: [], refused: ["call_refused"],
  }

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Running, base: 1, level: 1 },
    follow: [ArmTimer({ timer: "every_quarter_hour", input: DoTick(Nothing) })],
  }
  pure def tick_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "Only its timer asks for the bar.")
  /// The drift: the module is asked on the level the last answer wrote.
  pure def tick_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Asked },
    follow: [
      RunModule({ mod: "doubles", input: t.level, paths: bar_paths }),
      ArmTimer({ timer: "every_quarter_hour", input: DoTick(Nothing) }),
    ],
  }
  pure def refresh_guard(t: Row, i: NoInput, c: Ctx): bool = true
  /// A person may ask for the bar now too, as the timer does.
  pure def refresh_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Asked },
    follow: [RunModule({ mod: "doubles", input: t.level, paths: bar_paths })],
  }
  pure def took_guard(t: Row, i: TookIn, c: Ctx): bool =
    require(by_module_answer(c), "Only the module's answer sets the bar.") and
    require(i.answer >= 1, "A bar is at least one.") and
    require(i.answer <= t.level * 2, "A bar is at most twice the last.")
  pure def took_apply(t: Row, i: TookIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Running, level: i.answer },
    follow: [],
  }
  pure def call_failed_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def call_failed_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Running }, follow: [] }
  pure def call_refused_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def call_refused_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Running }, follow: [] }
  pure def stop_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def stop_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Stopped }, follow: [] }

  val level_stays_under_a_thousand: bool =
    rule(every(gauge_record_rows, gauge => gauge.level <= 1000), "A gauge reads at most a thousand.")
  // temper:generated begin
  // temper:generated end
}

module gauges {
  import temper.* from "./temper"
  import gauge_record as gauge_record

  type DoubleIn = int
  type DoubleOut = int

  pure val modules: List[ModuleDecl] = [
    { name: "doubles", source_hash: "71138b697d3b367b54f550643ccedac359554c0e6e2d182eaa62ebd4080b4c2b", form: PureModule, input: "DoubleIn", answer: "DoubleOut", constraints: [] },
  ]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Gauge", moves: ["open", "tick", "refresh", "took", "call_failed", "call_refused", "stop"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
