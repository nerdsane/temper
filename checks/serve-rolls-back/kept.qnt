// A record whose one log holds each kind of state a node keeps beside the record itself, which checks/44-serve-rolls-back
// carries across a rollback: a move under a key, a timer not yet due, and a call outside with no end yet. Its timer waits
// past two starts of a node. The door refuses a name that answers on loopback, so its call never leaves this machine.
// That check puts the "inside" destination as the release before writes one in place of this one's, since a release reads
// a destination only as its own library declares it.

module kept_record {
  import temper.* from "./temper"

  type KeptId = Id
  type Phase = Open | Shut
  type Row = { phase: Phase, says: str, rang: bool, call: str }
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
    next: { phase: Open, says: i.says, rang: false, call: "none" },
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
  pure def call_refused_apply(t: Row, i: RefusedIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, call: "refused" }, follow: [] }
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
      { nondet k_cause = oneOf(Set("a", "b")) nondet k_hop = oneOf(Set(0, 1)) do_call_refused(id, { cause: k_cause, hop: k_hop, }, c) },
      { do_shut(id, Nothing, c) },
    }
  }
  // temper:generated end
}

module kept {
  import temper.* from "./temper"
  import kept_record as kept_record

  pure val doors: List[DoorDecl] = [
    DestinationDoor({
      name: "inside", deadline: seconds(20), honours_keys: true, may_carry_personal_data: false,
      keeps_keys_for: None, status_query: None, at_most_once: false,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: PlainHttp, host: "localhost", port: 80, path_prefix: "/", streamed: None }),
    }),
  ]
  pure val roles: List[str] = ["owner"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppPropose), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppDeploy), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppGiveGrant), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppTakeGrant), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Kept", moves: ["write", "amend", "call", "ring", "call_ended", "call_refused", "shut"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Kept", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  var now: Time
  action init: bool = all {
    now' = wrapper_start,
    kept_record::kept_record_init,
  }
  action step: bool = {
    nondet principal = oneOf(wrapper_people)
    val c: Ctx = { now: now, principal: principal, cause: ByRequest }
    all {
      now' = after(now, seconds(1)),
      any {
        all {
          kept_record::kept_record_step(c),
        },
      },
    }
  }
  // temper:generated end
}
