// A record whose one log holds each kind of state a node keeps beside the record itself, which checks/44-serve-rolls-back
// carries across a rollback: a move under a key, a timer not yet due, and a call outside with no end yet. Its timer waits
// past two starts of a node. Its call is signed by bearer (scenarios/suite/apps/bearer.rs) with the app's own key, whose
// read from the vault store the check holds. The integration refuses a name that answers on loopback, so the call never leaves
// this machine. That check puts each destination as the release before writes its "inside" one in place of this one's,
// with this one's name, host and signing, since a release reads a destination only as its own library declares it.

module kept_record {
  import temper.* from "./temper"

  type KeptId = Id
  type Phase = Open | Shut
  type Row = { phase: Phase, says: str, rang: bool, call: str, cause: str }
  type Msg = NoMsgs
  type Ask = { method: str, path: str, body: str }
  type WriteIn = { says: str }
  type RefusedIn = { cause: str, hop: int }

  pure val record: RecordDecl = { name: "Kept", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "write", from: FirstMove },
    { name: "amend", from: Statuses([Open]) },
    { name: "call", from: Statuses([Open]) },
    { name: "ring", from: Statuses([Open]) },
    { name: "call_ended", from: Statuses([Open]) },
    { name: "call_refused", from: Statuses([Open]) },
    { name: "shut", from: Statuses([Open]) },
  ]
  pure val timers: List[TimerDecl] = [
    { name: "ringing", fires: "ring", when: WaitFor(seconds(60)) },
  ]
  pure val ends: Paths = {
    applied: Some("call_ended"), failed: Some("call_ended"), unknown: Some("call_ended"), refused: Some("call_refused"),
  }

  pure def write_guard(i: WriteIn, c: Ctx): bool = true
  pure def write_apply(i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Open, says: i.says, rang: false, call: "none", cause: "none" },
    follow: [ArmTimer({ timer: "ringing", input: DoRing(Nothing) })],
  }
  pure def amend_guard(t: Row, i: WriteIn, c: Ctx): bool = true
  pure def amend_apply(t: Row, i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, says: i.says }, follow: [] }
  pure def call_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def call_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, call: "asked" },
    follow: [CallOutside({ destination: "inside", request: { method: "POST", path: "hook", body: "{}" }, paths: ends })],
  }
  pure def ring_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "It rings by its timer.")
  pure def ring_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, rang: true }, follow: [] }
  pure def call_ended_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_effect_answer(c), "Only an outside call's answer ends it.")
  pure def call_ended_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, call: "ended" }, follow: [] }
  pure def call_refused_guard(t: Row, i: RefusedIn, c: Ctx): bool = require(by_effect_answer(c), "Only an outside call's answer ends it.")
  pure def call_refused_apply(t: Row, i: RefusedIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, call: "refused", cause: i.cause }, follow: [] }
  pure def shut_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def shut_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Shut }, follow: [] }
  // temper:generated begin
  type Do =
    | DoWrite(WriteIn)
    | DoAmend(WriteIn)
    | DoCall(NoInput)
    | DoRing(NoInput)
    | DoCall_ended(NoInput)
    | DoCall_refused(RefusedIn)
    | DoShut(NoInput)
  var kept_record_rows: KeptId -> Row
  var kept_record_out: List[Follow[Do, Msg, Ask]]
  action kept_record_init: bool = all {
    kept_record_rows' = Map(),
    kept_record_out' = [],
  }
  action kept_record_keep: bool = all {
    kept_record_rows' = kept_record_rows,
    kept_record_out' = [],
  }
  action do_write(id: KeptId, i: WriteIn, c: Ctx): bool = {
    all {
      not(kept_record_rows.keys().contains(id)),
      write_guard(i, c),
      kept_record_rows' = kept_record_rows.put(id, write_apply(i, c).next),
      kept_record_out' = write_apply(i, c).follow,
    }
  }
  action do_amend(id: KeptId, i: WriteIn, c: Ctx): bool = {
    all {
      kept_record_rows.keys().contains(id),
      Set(Open).contains(kept_record_rows.get(id).phase),
      amend_guard(kept_record_rows.get(id), i, c),
      kept_record_rows' = kept_record_rows.put(id, amend_apply(kept_record_rows.get(id), i, c).next),
      kept_record_out' = amend_apply(kept_record_rows.get(id), i, c).follow,
    }
  }
  action do_call(id: KeptId, i: NoInput, c: Ctx): bool = {
    all {
      kept_record_rows.keys().contains(id),
      Set(Open).contains(kept_record_rows.get(id).phase),
      call_guard(kept_record_rows.get(id), i, c),
      kept_record_rows' = kept_record_rows.put(id, call_apply(kept_record_rows.get(id), i, c).next),
      kept_record_out' = call_apply(kept_record_rows.get(id), i, c).follow,
    }
  }
  action do_ring(id: KeptId, i: NoInput, c: Ctx): bool = {
    all {
      kept_record_rows.keys().contains(id),
      Set(Open).contains(kept_record_rows.get(id).phase),
      ring_guard(kept_record_rows.get(id), i, c),
      kept_record_rows' = kept_record_rows.put(id, ring_apply(kept_record_rows.get(id), i, c).next),
      kept_record_out' = ring_apply(kept_record_rows.get(id), i, c).follow,
    }
  }
  action do_call_ended(id: KeptId, i: NoInput, c: Ctx): bool = {
    all {
      kept_record_rows.keys().contains(id),
      Set(Open).contains(kept_record_rows.get(id).phase),
      call_ended_guard(kept_record_rows.get(id), i, c),
      kept_record_rows' = kept_record_rows.put(id, call_ended_apply(kept_record_rows.get(id), i, c).next),
      kept_record_out' = call_ended_apply(kept_record_rows.get(id), i, c).follow,
    }
  }
  action do_call_refused(id: KeptId, i: RefusedIn, c: Ctx): bool = {
    all {
      kept_record_rows.keys().contains(id),
      Set(Open).contains(kept_record_rows.get(id).phase),
      call_refused_guard(kept_record_rows.get(id), i, c),
      kept_record_rows' = kept_record_rows.put(id, call_refused_apply(kept_record_rows.get(id), i, c).next),
      kept_record_out' = call_refused_apply(kept_record_rows.get(id), i, c).follow,
    }
  }
  action do_shut(id: KeptId, i: NoInput, c: Ctx): bool = {
    all {
      kept_record_rows.keys().contains(id),
      Set(Open).contains(kept_record_rows.get(id).phase),
      shut_guard(kept_record_rows.get(id), i, c),
      kept_record_rows' = kept_record_rows.put(id, shut_apply(kept_record_rows.get(id), i, c).next),
      kept_record_out' = shut_apply(kept_record_rows.get(id), i, c).follow,
    }
  }
  action kept_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_says = oneOf(Set("a", "b")) do_write(id, { says: k_says, }, c) },
      { nondet k_says = oneOf(Set("a", "b")) do_amend(id, { says: k_says, }, c) },
      { do_call(id, Nothing, c) },
      { do_ring(id, Nothing, c) },
      { do_call_ended(id, Nothing, c) },
      { nondet k_cause = oneOf(Set("a", "b")) nondet k_hop = oneOf(Set(0, 1, 2)) do_call_refused(id, { cause: k_cause, hop: k_hop, }, c) },
      { do_shut(id, Nothing, c) },
    }
  }
  // temper:generated end
}

// A record whose move asks doubles, a module admission's stand-in reviewer passes unlisted
// (docs/first-run/modules/doubles.rs). Admission takes an app with modules only if its seeds run a module call, and a
// signing module, which the integration alone runs, is none, so bearer by itself would keep this app out.
module doubled_record {
  import temper.* from "./temper"

  type DoubledId = Id
  type Phase = Asked | Answered | Failed | Refused
  type Row = { phase: Phase, answer: int }
  type Msg = NoMsgs
  type Ask = int
  type AskIn = { amount: int }
  type TookIn = { answer: int }

  pure val record: RecordDecl = { name: "Doubled", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "ask", from: FirstMove },
    { name: "took", from: Statuses([Asked]) },
    { name: "call_failed", from: Statuses([Asked]) },
    { name: "call_refused", from: Statuses([Asked]) },
  ]
  pure val doubles_paths: ModulePaths = {
    applied: ["took"], failed: ["call_failed"], unknown: [], refused: ["call_refused"],
  }

  pure def ask_guard(i: AskIn, c: Ctx): bool = true
  pure def ask_apply(i: AskIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked, answer: 0 },
    follow: [RunModule({ mod: "doubles", input: i.amount, paths: doubles_paths })],
  }
  pure def took_guard(t: Row, i: TookIn, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def took_apply(t: Row, i: TookIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Answered, answer: i.answer }, follow: [] }
  pure def call_failed_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def call_failed_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Failed }, follow: [] }
  pure def call_refused_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_module_answer(c), "Only the module's answer ends it.")
  pure def call_refused_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Refused }, follow: [] }
  // temper:generated begin
  type Do =
    | DoAsk(AskIn)
    | DoTook(TookIn)
    | DoCall_failed(NoInput)
    | DoCall_refused(NoInput)
  var doubled_record_rows: DoubledId -> Row
  var doubled_record_out: List[Follow[Do, Msg, Ask]]
  action doubled_record_init: bool = all {
    doubled_record_rows' = Map(),
    doubled_record_out' = [],
  }
  action doubled_record_keep: bool = all {
    doubled_record_rows' = doubled_record_rows,
    doubled_record_out' = [],
  }
  action do_ask(id: DoubledId, i: AskIn, c: Ctx): bool = {
    all {
      not(doubled_record_rows.keys().contains(id)),
      ask_guard(i, c),
      doubled_record_rows' = doubled_record_rows.put(id, ask_apply(i, c).next),
      doubled_record_out' = ask_apply(i, c).follow,
    }
  }
  action do_took(id: DoubledId, i: TookIn, c: Ctx): bool = {
    all {
      doubled_record_rows.keys().contains(id),
      Set(Asked).contains(doubled_record_rows.get(id).phase),
      took_guard(doubled_record_rows.get(id), i, c),
      doubled_record_rows' = doubled_record_rows.put(id, took_apply(doubled_record_rows.get(id), i, c).next),
      doubled_record_out' = took_apply(doubled_record_rows.get(id), i, c).follow,
    }
  }
  action do_call_failed(id: DoubledId, i: NoInput, c: Ctx): bool = {
    all {
      doubled_record_rows.keys().contains(id),
      Set(Asked).contains(doubled_record_rows.get(id).phase),
      call_failed_guard(doubled_record_rows.get(id), i, c),
      doubled_record_rows' = doubled_record_rows.put(id, call_failed_apply(doubled_record_rows.get(id), i, c).next),
      doubled_record_out' = call_failed_apply(doubled_record_rows.get(id), i, c).follow,
    }
  }
  action do_call_refused(id: DoubledId, i: NoInput, c: Ctx): bool = {
    all {
      doubled_record_rows.keys().contains(id),
      Set(Asked).contains(doubled_record_rows.get(id).phase),
      call_refused_guard(doubled_record_rows.get(id), i, c),
      doubled_record_rows' = doubled_record_rows.put(id, call_refused_apply(doubled_record_rows.get(id), i, c).next),
      doubled_record_out' = call_refused_apply(doubled_record_rows.get(id), i, c).follow,
    }
  }
  action doubled_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_amount = oneOf(Set(0, 1, 2)) do_ask(id, { amount: k_amount, }, c) },
      { nondet k_answer = oneOf(Set(0, 1, 2)) do_took(id, { answer: k_answer, }, c) },
      { do_call_failed(id, Nothing, c) },
      { do_call_refused(id, Nothing, c) },
    }
  }
  // temper:generated end
}

// A record whose first move makes a call with no key. checks/44-serve-rolls-back never makes one. Admission takes an app
// that calls outside only if its seeds see a call fail, and its seeds hold no key, so no signed call of theirs goes.
module plain_record {
  import temper.* from "./temper"

  type PlainId = Id
  type Phase = Sent | Ended
  type Row = { phase: Phase }
  type Msg = NoMsgs
  type Ask = { method: str, path: str, body: str }
  type RefusedIn = { cause: str, hop: int }

  pure val record: RecordDecl = { name: "Plain", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "send", from: FirstMove },
    { name: "ended", from: Statuses([Sent]) },
    { name: "turned_away", from: Statuses([Sent]) },
  ]
  pure val ends: Paths = { applied: Some("ended"), failed: Some("ended"), unknown: Some("ended"), refused: Some("turned_away") }
  pure def send_guard(i: NoInput, c: Ctx): bool = true
  pure def send_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Sent },
    follow: [CallOutside({ destination: "plain", request: { method: "POST", path: "hook", body: "{}" }, paths: ends })],
  }
  pure def ended_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_effect_answer(c), "Only an outside call's answer ends it.")
  pure def ended_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Ended }, follow: [] }
  pure def turned_away_guard(t: Row, i: RefusedIn, c: Ctx): bool = require(by_effect_answer(c), "Only an outside call's answer ends it.")
  pure def turned_away_apply(t: Row, i: RefusedIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Ended }, follow: [] }
  // temper:generated begin
  type Do =
    | DoSend(NoInput)
    | DoEnded(NoInput)
    | DoTurned_away(RefusedIn)
  var plain_record_rows: PlainId -> Row
  var plain_record_out: List[Follow[Do, Msg, Ask]]
  action plain_record_init: bool = all {
    plain_record_rows' = Map(),
    plain_record_out' = [],
  }
  action plain_record_keep: bool = all {
    plain_record_rows' = plain_record_rows,
    plain_record_out' = [],
  }
  action do_send(id: PlainId, i: NoInput, c: Ctx): bool = {
    all {
      not(plain_record_rows.keys().contains(id)),
      send_guard(i, c),
      plain_record_rows' = plain_record_rows.put(id, send_apply(i, c).next),
      plain_record_out' = send_apply(i, c).follow,
    }
  }
  action do_ended(id: PlainId, i: NoInput, c: Ctx): bool = {
    all {
      plain_record_rows.keys().contains(id),
      Set(Sent).contains(plain_record_rows.get(id).phase),
      ended_guard(plain_record_rows.get(id), i, c),
      plain_record_rows' = plain_record_rows.put(id, ended_apply(plain_record_rows.get(id), i, c).next),
      plain_record_out' = ended_apply(plain_record_rows.get(id), i, c).follow,
    }
  }
  action do_turned_away(id: PlainId, i: RefusedIn, c: Ctx): bool = {
    all {
      plain_record_rows.keys().contains(id),
      Set(Sent).contains(plain_record_rows.get(id).phase),
      turned_away_guard(plain_record_rows.get(id), i, c),
      plain_record_rows' = plain_record_rows.put(id, turned_away_apply(plain_record_rows.get(id), i, c).next),
      plain_record_out' = turned_away_apply(plain_record_rows.get(id), i, c).follow,
    }
  }
  action plain_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { do_send(id, Nothing, c) },
      { do_ended(id, Nothing, c) },
      { nondet k_cause = oneOf(Set("a", "b")) nondet k_hop = oneOf(Set(0, 1, 2)) do_turned_away(id, { cause: k_cause, hop: k_hop, }, c) },
    }
  }
  // temper:generated end
}

// A record a Sent record's first move sends a message to, which it takes by that message alone.
module heard_record {
  import temper.* from "./temper"

  type HeardId = Id
  type Ear = Listening | Deaf
  type Row = { ear: Ear, heard: int, from: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type HearIn = { from: str }

  pure val record: RecordDecl = { name: "Heard", status: "ear" }
  pure val moves: List[MoveDecl[Ear]] = [
    { name: "listen", from: FirstMove },
    { name: "hear", from: Statuses([Listening]) },
  ]

  pure def listen_guard(i: NoInput, c: Ctx): bool = true
  pure def listen_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ear: Listening, heard: 0, from: "" }, follow: [] }
  pure def hear_guard(t: Row, i: HearIn, c: Ctx): bool = require(by_message(c), "It hears by a message.")
  pure def hear_apply(t: Row, i: HearIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, heard: t.heard + 1, from: i.from }, follow: [] }
  // temper:generated begin
  type Do =
    | DoListen(NoInput)
    | DoHear(HearIn)
  var heard_record_rows: HeardId -> Row
  var heard_record_out: List[Follow[Do, Msg, Ask]]
  action heard_record_init: bool = all {
    heard_record_rows' = Map(),
    heard_record_out' = [],
  }
  action heard_record_keep: bool = all {
    heard_record_rows' = heard_record_rows,
    heard_record_out' = [],
  }
  action do_listen(id: HeardId, i: NoInput, c: Ctx): bool = {
    all {
      not(heard_record_rows.keys().contains(id)),
      listen_guard(i, c),
      heard_record_rows' = heard_record_rows.put(id, listen_apply(i, c).next),
      heard_record_out' = listen_apply(i, c).follow,
    }
  }
  action do_hear(id: HeardId, i: HearIn, c: Ctx): bool = {
    all {
      heard_record_rows.keys().contains(id),
      Set(Listening).contains(heard_record_rows.get(id).ear),
      hear_guard(heard_record_rows.get(id), i, c),
      heard_record_rows' = heard_record_rows.put(id, hear_apply(heard_record_rows.get(id), i, c).next),
      heard_record_out' = hear_apply(heard_record_rows.get(id), i, c).follow,
    }
  }
  action heard_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { do_listen(id, Nothing, c) },
      { nondet k_from = oneOf(Set("a", "b")) do_hear(id, { from: k_from, }, c) },
    }
  }
  // temper:generated end
}

// The release rolled back FROM writes this record, and the release rolled back TO must carry on with all it keeps
// (checks/44-serve-rolls-back). Its first move is where each kind of state a node keeps for a record is made at once, in
// one commit, which is the record's first and so writes its first checkpoint: under a key, with a person named by
// subject in an input not typed `User` (kept as asked, for a retry's match); a timer not yet due; a message to another
// record, kept as pending work until its end comes back; and a call outside with no end yet, signed with the app's key,
// whose read the check holds. A new kind of state a node keeps joins as one more follow-on of `dispatch`.
module sent_record {
  import temper.* from "./temper"
  import heard_record as heard_record

  type SentId = Id
  type Leg = Out | Back
  type Row = { leg: Leg, says: str, rang: bool, message: str, call: str, cause: str }
  // A message is the move it asks of the Heard record, named as that record's generated `Do` names it (as errands.qnt's).
  type Msg = DoListen(NoInput) | DoHear({ from: str })
  type Ask = { method: str, path: str, body: str }
  type DispatchIn = { says: str, to: heard_record::HeardId, who: { subject: str } }
  type DeclinedIn = { cause: str, hop: int }

  pure val record: RecordDecl = { name: "Sent", status: "leg" }
  pure val moves: List[MoveDecl[Leg]] = [
    { name: "dispatch", from: FirstMove },
    { name: "chime", from: Statuses([Out]) },
    { name: "arrived", from: Statuses([Out]) },
    { name: "bounced", from: Statuses([Out]) },
    { name: "answered", from: Statuses([Out]) },
    { name: "declined", from: Statuses([Out]) },
  ]
  pure val timers: List[TimerDecl] = [
    { name: "chiming", fires: "chime", when: WaitFor(seconds(60)) },
  ]
  pure val message_ends: Paths = { applied: Some("arrived"), failed: Some("bounced"), unknown: Some("bounced"), refused: Some("bounced") }
  pure val call_ends: Paths = { applied: Some("answered"), failed: Some("answered"), unknown: Some("answered"), refused: Some("declined") }

  pure def dispatch_guard(i: DispatchIn, c: Ctx): bool = true
  pure def dispatch_apply(i: DispatchIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { leg: Out, says: i.says, rang: false, message: "sent", call: "asked", cause: "none" },
    follow: [
      ArmTimer({ timer: "chiming", input: DoChime(Nothing) }),
      SendToRecord({ to: i.to, msg: DoHear({ from: i.says }), paths: message_ends }),
      CallOutside({ destination: "inside", request: { method: "POST", path: "hook", body: "{}" }, paths: call_ends }),
    ],
  }
  pure def chime_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "It chimes by its timer.")
  pure def chime_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, rang: true }, follow: [] }
  pure def arrived_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A message's end says it arrived.")
  pure def arrived_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, message: "arrived" }, follow: [] }
  pure def bounced_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A message's end says it bounced.")
  pure def bounced_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, message: "bounced" }, follow: [] }
  pure def answered_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_effect_answer(c), "Only an outside call's answer ends it.")
  pure def answered_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, call: "ended" }, follow: [] }
  pure def declined_guard(t: Row, i: DeclinedIn, c: Ctx): bool = require(by_effect_answer(c), "Only an outside call's answer ends it.")
  pure def declined_apply(t: Row, i: DeclinedIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, call: "refused", cause: i.cause }, follow: [] }
  // temper:generated begin
  type Do =
    | DoDispatch(DispatchIn)
    | DoChime(NoInput)
    | DoArrived(NoInput)
    | DoBounced(NoInput)
    | DoAnswered(NoInput)
    | DoDeclined(DeclinedIn)
  var sent_record_rows: SentId -> Row
  var sent_record_out: List[Follow[Do, Msg, Ask]]
  action sent_record_init: bool = all {
    sent_record_rows' = Map(),
    sent_record_out' = [],
  }
  action sent_record_keep: bool = all {
    sent_record_rows' = sent_record_rows,
    sent_record_out' = [],
  }
  action do_dispatch(id: SentId, i: DispatchIn, c: Ctx): bool = {
    all {
      not(sent_record_rows.keys().contains(id)),
      dispatch_guard(i, c),
      sent_record_rows' = sent_record_rows.put(id, dispatch_apply(i, c).next),
      sent_record_out' = dispatch_apply(i, c).follow,
    }
  }
  action do_chime(id: SentId, i: NoInput, c: Ctx): bool = {
    all {
      sent_record_rows.keys().contains(id),
      Set(Out).contains(sent_record_rows.get(id).leg),
      chime_guard(sent_record_rows.get(id), i, c),
      sent_record_rows' = sent_record_rows.put(id, chime_apply(sent_record_rows.get(id), i, c).next),
      sent_record_out' = chime_apply(sent_record_rows.get(id), i, c).follow,
    }
  }
  action do_arrived(id: SentId, i: NoInput, c: Ctx): bool = {
    all {
      sent_record_rows.keys().contains(id),
      Set(Out).contains(sent_record_rows.get(id).leg),
      arrived_guard(sent_record_rows.get(id), i, c),
      sent_record_rows' = sent_record_rows.put(id, arrived_apply(sent_record_rows.get(id), i, c).next),
      sent_record_out' = arrived_apply(sent_record_rows.get(id), i, c).follow,
    }
  }
  action do_bounced(id: SentId, i: NoInput, c: Ctx): bool = {
    all {
      sent_record_rows.keys().contains(id),
      Set(Out).contains(sent_record_rows.get(id).leg),
      bounced_guard(sent_record_rows.get(id), i, c),
      sent_record_rows' = sent_record_rows.put(id, bounced_apply(sent_record_rows.get(id), i, c).next),
      sent_record_out' = bounced_apply(sent_record_rows.get(id), i, c).follow,
    }
  }
  action do_answered(id: SentId, i: NoInput, c: Ctx): bool = {
    all {
      sent_record_rows.keys().contains(id),
      Set(Out).contains(sent_record_rows.get(id).leg),
      answered_guard(sent_record_rows.get(id), i, c),
      sent_record_rows' = sent_record_rows.put(id, answered_apply(sent_record_rows.get(id), i, c).next),
      sent_record_out' = answered_apply(sent_record_rows.get(id), i, c).follow,
    }
  }
  action do_declined(id: SentId, i: DeclinedIn, c: Ctx): bool = {
    all {
      sent_record_rows.keys().contains(id),
      Set(Out).contains(sent_record_rows.get(id).leg),
      declined_guard(sent_record_rows.get(id), i, c),
      sent_record_rows' = sent_record_rows.put(id, declined_apply(sent_record_rows.get(id), i, c).next),
      sent_record_out' = declined_apply(sent_record_rows.get(id), i, c).follow,
    }
  }
  action sent_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_says = oneOf(Set("a", "b")) nondet k_to = oneOf(wrapper_ids) nondet k_who = oneOf(Set()) do_dispatch(id, { says: k_says, to: k_to, who: k_who, }, c) },
      { do_chime(id, Nothing, c) },
      { do_arrived(id, Nothing, c) },
      { do_bounced(id, Nothing, c) },
      { do_answered(id, Nothing, c) },
      { nondet k_cause = oneOf(Set("a", "b")) nondet k_hop = oneOf(Set(0, 1, 2)) do_declined(id, { cause: k_cause, hop: k_hop, }, c) },
    }
  }
  // temper:generated end
}

// The release rolled back FROM files this record by an upload that carries its move's input beside its bytes
// (`x-temper-input`), under a key; the release rolled back TO must answer that upload's retry with its first receipt, or
// refuse it with a typed reason, never take it as another write (409) or make it without its input.
module filed_record {
  import temper.* from "./temper"

  type FiledId = Id
  type Shelf = Shelved | Pulled
  type Row = { shelf: Shelf, taken: str, file: Blob }
  type Msg = NoMsgs
  type Ask = NoAsks
  type FileIn = { taken: str, file: Blob }

  pure val record: RecordDecl = { name: "Filed", status: "shelf" }
  pure val moves: List[MoveDecl[Shelf]] = [{ name: "file", from: FirstMove }]
  pure val marks: List[Mark] = [
    ServerDerived("file"),
    KeyStoredBytes({ move: "file", key: "file" }),
  ]

  pure def file_guard(i: FileIn, c: Ctx): bool = require(i.taken != "", "A filing says when it was taken.")
  pure def file_apply(i: FileIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { shelf: Shelved, taken: i.taken, file: i.file }, follow: [] }
  // temper:generated begin
  type Do =
    | DoFile(FileIn)
  var filed_record_rows: FiledId -> Row
  var filed_record_out: List[Follow[Do, Msg, Ask]]
  action filed_record_init: bool = all {
    filed_record_rows' = Map(),
    filed_record_out' = [],
  }
  action filed_record_keep: bool = all {
    filed_record_rows' = filed_record_rows,
    filed_record_out' = [],
  }
  action do_file(id: FiledId, i: FileIn, c: Ctx): bool = {
    all {
      not(filed_record_rows.keys().contains(id)),
      file_guard(i, c),
      filed_record_rows' = filed_record_rows.put(id, file_apply(i, c).next),
      filed_record_out' = file_apply(i, c).follow,
    }
  }
  action filed_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_taken = oneOf(Set("a", "b")) nondet k_file = oneOf(wrapper_blobs) do_file(id, { taken: k_taken, file: k_file, }, c) },
    }
  }
  // temper:generated end
}

module kept {
  import temper.* from "./temper"
  import kept_record as kept_record
  import doubled_record as doubled_record
  import plain_record as plain_record
  import heard_record as heard_record
  import sent_record as sent_record
  import filed_record as filed_record

  type DoubleIn = int
  type DoubleOut = int

  pure val integrations: List[IntegrationDecl] = [
    Destination({
      name: "inside", deadline: seconds(20), honours_keys: true, may_carry_personal_data: false,
      keeps_keys_for: None, status_query: None, at_most_once: false,
      middleware: Some("bearer"), params: [{ name: "header", value: "authorization" }, { name: "prefix", value: "Bearer " }], keys: ["api_key"], reach: ReachEndpoint({ scheme: PlainHttp, host: "localhost", port: 80, path_prefix: "/", streamed: None }),
    }),
    Destination({
      name: "plain", deadline: seconds(20), honours_keys: true, may_carry_personal_data: false,
      keeps_keys_for: None, status_query: None, at_most_once: false,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: PlainHttp, host: "plain.invalid", port: 80, path_prefix: "/", streamed: None }),
    }),
    Secret({ name: "api_key" }),
  ]
  pure val modules: List[ModuleDecl] = [
    {
      name: "bearer", source_hash: "af97e98ca1522c0c7cc6e05b7a70e6105c3ba330e0ecfa5ff4b4437275760699", form: SigningModule, input: "", answer: "",
      constraints: [],
    },
    { name: "doubles", source_hash: "71138b697d3b367b54f550643ccedac359554c0e6e2d182eaa62ebd4080b4c2b", form: PureModule, input: "DoubleIn", answer: "DoubleOut", constraints: [] },
  ]
  pure val roles: List[str] = ["owner"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppPropose), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppDeploy), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppGiveGrant), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppTakeGrant), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Kept", moves: ["write", "amend", "call", "ring", "call_ended", "call_refused", "shut"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Kept", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Doubled", moves: ["ask", "took", "call_failed", "call_refused"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Doubled", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Plain", moves: ["send", "ended", "turned_away"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Plain", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Heard", moves: ["listen", "hear"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Heard", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Sent", moves: ["dispatch", "chime", "arrived", "bounced", "answered", "declined"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Sent", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Filed", moves: ["file"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Filed", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppWriteVaultKey), when: Always },
  ]
  // bearer writes each send's random bytes into room for 5 MiB.
  pure val limits: List[LimitDecl] = [
    ModuleMemoryLimit({ mod: "bearer", bytes: 8388608 }),
    BlobSizeLimit({ record: "Filed", field: "file", bytes: 1024 }),
  ]
  // temper:generated begin
  var now: Time
  action init: bool = all {
    now' = wrapper_start,
    kept_record::kept_record_init,
    doubled_record::doubled_record_init,
    plain_record::plain_record_init,
    heard_record::heard_record_init,
    sent_record::sent_record_init,
    filed_record::filed_record_init,
  }
  action step: bool = {
    nondet principal = oneOf(wrapper_people)
    val c: Ctx = { now: now, principal: principal, cause: ByRequest }
    all {
      now' = after(now, seconds(1)),
      any {
        all {
          kept_record::kept_record_step(c),
          doubled_record::doubled_record_keep,
          plain_record::plain_record_keep,
          heard_record::heard_record_keep,
          sent_record::sent_record_keep,
          filed_record::filed_record_keep,
        },
        all {
          doubled_record::doubled_record_step(c),
          kept_record::kept_record_keep,
          plain_record::plain_record_keep,
          heard_record::heard_record_keep,
          sent_record::sent_record_keep,
          filed_record::filed_record_keep,
        },
        all {
          plain_record::plain_record_step(c),
          kept_record::kept_record_keep,
          doubled_record::doubled_record_keep,
          heard_record::heard_record_keep,
          sent_record::sent_record_keep,
          filed_record::filed_record_keep,
        },
        all {
          heard_record::heard_record_step(c),
          kept_record::kept_record_keep,
          doubled_record::doubled_record_keep,
          plain_record::plain_record_keep,
          sent_record::sent_record_keep,
          filed_record::filed_record_keep,
        },
        all {
          sent_record::sent_record_step(c),
          kept_record::kept_record_keep,
          doubled_record::doubled_record_keep,
          plain_record::plain_record_keep,
          heard_record::heard_record_keep,
          filed_record::filed_record_keep,
        },
        all {
          filed_record::filed_record_step(c),
          kept_record::kept_record_keep,
          doubled_record::doubled_record_keep,
          plain_record::plain_record_keep,
          heard_record::heard_record_keep,
          sent_record::sent_record_keep,
        },
      },
    }
  }
  // temper:generated end
}
