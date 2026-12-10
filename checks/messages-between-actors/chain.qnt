// Records whose moves ask later moves of their own record by intents (S-WORK-05: "every effect on a record of its own
// actor that the spec declares as a later move ... is an intent in the move's commit"), each asked by a move that an
// intent ran or that a message's unknown end ran: a chain's start asks the step, and the step asks the finish; a note's
// message ends unknown and its path, lost, asks the settle; a ring asks the dial, and the dial asks an outside call. Only
// the authored part is here: the check writes the marked part as an authoring tool would, and then the one loader reads it.
module chain_record {
  import temper.* from "./temper"

  type ChainId = Id
  type Status = Idle | Started | Stepped | Done
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Chain", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "start", from: Statuses([Idle]) },
    { name: "step", from: Statuses([Started]) },
    { name: "finish", from: Statuses([Stepped]) },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Idle }, follow: [] }
  pure def start_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_request(c), "A caller starts a chain.")
  pure def start_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Started },
    follow: [Intent(DoStep(Nothing))],
  }
  pure def step_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_intent(c), "The start's intent steps a chain.")
  pure def step_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Stepped },
    follow: [Intent(DoFinish(Nothing))],
  }
  pure def finish_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_intent(c), "The step's intent finishes a chain.")
  pure def finish_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Done }, follow: [] }
}

// A desk takes a note's message; this check's seam answers none, so each message to a desk ends unknown.
module desk_record {
  import temper.* from "./temper"

  type DeskId = Id
  type Status = | Ready
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Desk", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "set_up", from: FirstMove },
    { name: "ping", from: Statuses([Ready]) },
  ]

  pure def set_up_guard(i: NoInput, c: Ctx): bool = true
  pure def set_up_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Ready }, follow: [] }
  pure def ping_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def ping_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
}

// A note sends its desk a message whose unknown end takes the path `lost`, and lost asks the settle by an intent.
module note_record {
  import temper.* from "./temper"
  import desk_record as desk_record

  type NoteId = Id
  type Status = Sent | Lost | Settled
  type Row = { status: Status }
  type Msg = DoPing(NoInput)
  type Ask = NoAsks
  type WriteIn = { desk: desk_record::DeskId }

  pure val record: RecordDecl = { name: "Note", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "write", from: FirstMove },
    { name: "lost", from: Statuses([Sent]) },
    { name: "settle", from: Statuses([Lost]) },
  ]
  pure val lost_paths: Paths = { applied: None, failed: None, unknown: Some("lost"), refused: None }

  pure def write_guard(i: WriteIn, c: Ctx): bool = true
  pure def write_apply(i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Sent },
    follow: [SendToRecord({ to: i.desk, msg: DoPing(Nothing), paths: lost_paths })],
  }
  pure def lost_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def lost_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Lost },
    follow: [Intent(DoSettle(Nothing))],
  }
  pure def settle_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_intent(c), "The lost path's intent settles a note.")
  pure def settle_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Settled }, follow: [] }
}

// A ring asks the dial by an intent, and the dial asks an outside call: a wake-up must stand for that call while it
// waits, so that a holder that stops before the call's first journal leaves a takeover something to wake it (S-WORK-01).
module ring_record {
  import temper.* from "./temper"

  type RingId = Id
  type Status = Idle | Ringing | Dialled
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = AskOut({ n: int })

  pure val record: RecordDecl = { name: "Ring", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "hang", from: FirstMove },
    { name: "ring", from: Statuses([Idle]) },
    { name: "dial", from: Statuses([Ringing]) },
  ]

  pure def hang_guard(i: NoInput, c: Ctx): bool = true
  pure def hang_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Idle }, follow: [] }
  pure def ring_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def ring_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Ringing },
    follow: [Intent(DoDial(Nothing))],
  }
  pure def dial_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_intent(c), "The ring's intent dials.")
  pure def dial_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Dialled },
    follow: [CallOutside({ destination: "out", request: AskOut({ n: 1 }), paths: no_paths })],
  }
}

module chain {
  import temper.* from "./temper"
  import chain_record as chain_record
  import desk_record as desk_record
  import note_record as note_record
  import ring_record as ring_record

  pure val integrations: List[IntegrationDecl] = [
    Destination({
      name: "out", deadline: seconds(5), honours_keys: true, may_carry_personal_data: false,
      keeps_keys_for: Some(whole_days(1)), status_query: None, at_most_once: false,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: SecureHttp, host: "out.example.com", port: 443, path_prefix: "/", streamed: None }),
    }),
  ]
}
