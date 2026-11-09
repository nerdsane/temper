//! Byte for byte the file scenarios/kernel/quint-apps/texts/tallies.qnt.

pub const TEXT: &str = r####"// Tallies, written for scenarios/kernel/quint-apps: a count one move at a time, with rules no search inside its budget reaches the
// edge of and no proof can show, since each is false: a run that goes far enough breaks it. So all that stands between a move and
// breaking one is the check the rule generates, on every move, a feeder's message included. It says nothing true of any real tally.
module tally_record {
  import temper.* from "./temper"

  type TallyId = Id
  type TallyStatus = Open | Closed
  type Row = { status: TallyStatus, count: int, lit: bool, dim: bool }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Tally", status: "status" }
  pure val moves: List[MoveDecl[TallyStatus]] = [
    { name: "open", from: FirstMove },
    { name: "add", from: Statuses([Open]) },
    { name: "add_later", from: Statuses([Open]) },
    { name: "arm", from: Statuses([Open]) },
    { name: "ring", from: Statuses([Open]) },
    { name: "flip", from: Statuses([Open]) },
    { name: "fade", from: Statuses([Open]) },
    { name: "take_back", from: Statuses([Open]) },
  ]
  pure val timers: List[TimerDecl] = [
    { name: "bell", fires: "ring", when: WaitFor(seconds(40)) },
  ]
  pure val marks: List[Mark] = [Published("add")]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Open, count: 0, lit: false, dim: false },
    follow: [],
  }
  pure def add_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def add_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, count: t.count + 1 }, follow: [] }
  /// What it asks for is a later move of the same record, which the kernel delivers.
  pure def add_later_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def add_later_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, lit: not(t.lit) },
    follow: [Intent(DoAdd(Nothing))],
  }
  pure def arm_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def arm_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, dim: not(t.dim) },
    follow: [ArmTimer({ timer: "bell", input: DoRing(Nothing) })],
  }
  pure def ring_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "Only the bell's own time rings it.")
  pure def ring_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, count: t.count + 1 }, follow: [] }
  pure def flip_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def flip_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, lit: not(t.lit) }, follow: [] }
  pure def fade_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def fade_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, dim: not(t.dim) }, follow: [] }
  /// A count only falls from high up, so only a run that went a long way can break the rule across moves.
  pure def take_back_guard(t: Row, i: NoInput, c: Ctx): bool = require(t.count >= 60, "Only a high count is taken back from.")
  pure def take_back_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, count: t.count - 1 }, follow: [] }

  val count_stays_low: bool = rule(every(tally_record_rows, one => one.count < 64), "A tally stays under sixty-four.")
  pure def count_never_falls(before: Row, after_move: Row): bool = step_rule(after_move.count >= before.count, "A tally's count never falls.")
  // temper:generated begin
  // temper:generated end
}

module feeder_record {
  import temper.* from "./temper"
  import tally_record as tally_record

  type FeederId = Id
  type FeederStatus = Ready | Gone
  type Row = { status: FeederStatus, tally: tally_record::TallyId, heard: int }
  type Msg = DoAdd(NoInput)
  type Ask = NoAsks
  type StartIn = { tally: tally_record::TallyId }

  pure val record: RecordDecl = { name: "Feeder", status: "status" }
  pure val moves: List[MoveDecl[FeederStatus]] = [
    { name: "start", from: FirstMove },
    { name: "feed", from: Statuses([Ready]) },
    { name: "heard_back", from: Statuses([Ready]) },
  ]
  pure val heard_back_paths: Paths = {
    applied: Some("heard_back"), failed: Some("heard_back"), unknown: Some("heard_back"), refused: Some("heard_back"),
  }

  pure def start_guard(i: StartIn, c: Ctx): bool = true
  pure def start_apply(i: StartIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Ready, tally: i.tally, heard: 0 }, follow: [] }
  /// What it asks for is a move of another actor, which the kernel delivers, and it hears how that ended.
  pure def feed_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def feed_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [SendToRecord({ to: t.tally, msg: DoAdd(Nothing), paths: heard_back_paths })],
  }
  pure def heard_back_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def heard_back_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, heard: t.heard + 1 }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module tallies {
  import temper.* from "./temper"
  import tally_record as tally_record
  import feeder_record as feeder_record

  pure val statements: List[Statement] = [
    {
      decide: Permit,
      who: CallerPerson,
      what: MovesOf({ record: "Tally", moves: ["open", "add", "add_later", "arm", "ring", "flip", "fade", "take_back"] }),
      when: Always,
    },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Feeder", moves: ["start", "feed", "heard_back"] }), when: Always },
    { decide: Permit, who: CallerApp, what: MovesOf({ record: "Tally", moves: ["add"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
"####;
