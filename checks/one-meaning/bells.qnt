// An app for checks/49-one-meaning, whose rules are false only past a follow-on, so that the paths admission's search
// reports hold each kind of move there is: a timer's fire, an intent, a message its receiver takes, a message its receiver
// refuses, and an outside call's answer. It says nothing true of any real bell.
module bell_record {
  import temper.* from "./temper"

  type BellId = Id
  type Status = Hung | Ringing
  type Row = { status: Status, rings: int, struck: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type StrikeIn = { by: int, note: Opt[str] }

  pure val record: RecordDecl = { name: "Bell", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "hang", from: FirstMove },
    { name: "tick", from: Statuses([Hung]) },
    { name: "ring", from: Statuses([Hung]) },
    { name: "strike", from: Statuses([Hung]) },
  ]
  pure val timers: List[TimerDecl] = [
    { name: "clock", fires: "tick", when: WaitFor(seconds(1)) },
  ]

  pure def hang_guard(i: NoInput, c: Ctx): bool = true
  pure def hang_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Hung, rings: 0, struck: 0 },
    follow: [ArmTimer({ timer: "clock", input: DoTick(Nothing) })],
  }
  pure def tick_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "Only the clock ticks.")
  pure def tick_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [Intent(DoRing(Nothing))],
  }
  pure def ring_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_intent(c), "Only its own tick rings a bell.")
  pure def ring_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Ringing, rings: t.rings + 1 },
    follow: [],
  }
  pure def strike_guard(t: Row, i: StrikeIn, c: Ctx): bool = require(by_message(c), "Only a ringer strikes a bell.")
  pure def strike_apply(t: Row, i: StrikeIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, struck: t.struck + i.by },
    follow: [],
  }

  /// False past a fire and an intent.
  val no_bell_rings: bool = rule(every(bell_record_rows, bell => bell.rings == 0), "No bell rings.")
  /// False past a message its receiver takes.
  val no_bell_is_struck: bool = rule(every(bell_record_rows, bell => bell.struck == 0), "No bell is struck.")
  // temper:generated begin
  // temper:generated end
}

module ringer_record {
  import temper.* from "./temper"
  import bell_record as bell_record

  type RingerId = Id
  type Status = Idle | Pulling
  type Row = { status: Status, told_no: int, heard: int }
  type Msg = DoStrike({ by: int })
  type Ask = AskTheHour({ place: str })
  type PullIn = { bell: bell_record::BellId }

  pure val record: RecordDecl = { name: "Ringer", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "join", from: FirstMove },
    { name: "pull", from: Statuses([Idle]) },
    { name: "refused", from: Statuses([Pulling]) },
    { name: "phone", from: Statuses([Idle]) },
    { name: "answered", from: Statuses([Idle]) },
  ]

  pure def join_guard(i: NoInput, c: Ctx): bool = true
  pure def join_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Idle, told_no: 0, heard: 0 },
    follow: [],
  }
  pure def pull_guard(t: Row, i: PullIn, c: Ctx): bool = true
  pure def pull_apply(t: Row, i: PullIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Pulling },
    follow: [
      SendToRecord({
        to: i.bell,
        msg: DoStrike({ by: 1 }),
        paths: { applied: None, failed: None, unknown: None, refused: Some("refused") },
      }),
    ],
  }
  pure def refused_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_message(c), "Only a bell refuses a ringer.")
  pure def refused_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, told_no: t.told_no + 1 },
    follow: [],
  }
  pure def phone_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def phone_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [
      CallOutside({
        destination: "the_hour",
        request: AskTheHour({ place: "here" }),
        paths: { applied: Some("answered"), failed: None, unknown: None, refused: None },
      }),
    ],
  }
  pure def answered_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_effect_answer(c), "Only the call answers.")
  pure def answered_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, heard: t.heard + 1 },
    follow: [],
  }

  /// False past a message to a bell not hung, which refuses it, and whose refusal comes back as a move.
  val no_ringer_is_told_no: bool = rule(every(ringer_record_rows, ringer => ringer.told_no == 0), "No ringer is told no.")
  /// False past an outside call's answer.
  val no_ringer_hears: bool = rule(every(ringer_record_rows, ringer => ringer.heard == 0), "No ringer hears.")
  // temper:generated begin
  // temper:generated end
}

module bells {
  import temper.* from "./temper"
  import bell_record as bell_record
  import ringer_record as ringer_record

  pure val integrations: List[IntegrationDecl] = [
    Destination({
      name: "the_hour", deadline: seconds(5), honours_keys: true, may_carry_personal_data: false,
      keeps_keys_for: None, status_query: None, at_most_once: false,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: SecureHttp, host: "hour.example.com", port: 443, path_prefix: "/", streamed: None }),
    }),
  ]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Bell", moves: ["hang"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Ringer", moves: ["join", "pull", "phone"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
