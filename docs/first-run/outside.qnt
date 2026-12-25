// A first app whose moves reach outside: each move asks one call through the integration, and how it ends is the next move.

module note_record {
  import temper.* from "./temper"

  type NoteId = Id
  type Phase = Open | Told | TellFailed | TellUnknown | TellRefused
  type Row = { phase: Phase, says: str, why: str }
  type Msg = NoMsgs
  type Ask = { method: str, path: str, body: str }
  type WriteIn = { says: str }
  type RefusedIn = { cause: str, hop: int }

  pure val record: RecordDecl = { name: "Note", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "write", from: FirstMove },
    { name: "tell", from: Statuses([Open]) },
    { name: "tell_inside", from: Statuses([Open]) },
    { name: "tell_nowhere", from: Statuses([Open]) },
    { name: "told", from: Statuses([Open]) },
    { name: "tell_failed", from: Statuses([Open]) },
    { name: "tell_unknown", from: Statuses([Open]) },
    { name: "tell_refused", from: Statuses([Open]) },
  ]
  pure val tell_paths: Paths = {
    applied: Some("told"), failed: Some("tell_failed"), unknown: Some("tell_unknown"), refused: Some("tell_refused"),
  }

  pure def write_guard(i: WriteIn, c: Ctx): bool = true
  pure def write_apply(i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Open, says: i.says, why: "" }, follow: [] }
  pure def tell_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def tell_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [CallOutside({ destination: "public", request: { method: "GET", path: "", body: "" }, paths: tell_paths })],
  }
  pure def tell_inside_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def tell_inside_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [CallOutside({ destination: "inside", request: { method: "POST", path: "hook", body: "{}" }, paths: tell_paths })],
  }
  pure def tell_nowhere_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def tell_nowhere_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [CallOutside({ destination: "nowhere", request: { method: "POST", path: "hook", body: "{}" }, paths: tell_paths })],
  }
  pure def told_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_effect_answer(c), "Only an outside call's answer ends it.")
  pure def told_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Told }, follow: [] }
  pure def tell_failed_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_effect_answer(c), "Only an outside call's answer ends it.")
  pure def tell_failed_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: TellFailed }, follow: [] }
  pure def tell_unknown_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_effect_answer(c), "Only an outside call's answer ends it.")
  pure def tell_unknown_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: TellUnknown }, follow: [] }
  pure def tell_refused_guard(t: Row, i: RefusedIn, c: Ctx): bool = require(by_effect_answer(c), "Only an outside call's answer ends it.")
  pure def tell_refused_apply(t: Row, i: RefusedIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: TellRefused, why: i.cause }, follow: [] }
  // temper:generated begin
  type Do =
    | DoWrite(WriteIn)
    | DoTell(NoInput)
    | DoTell_inside(NoInput)
    | DoTell_nowhere(NoInput)
    | DoTold(NoInput)
    | DoTell_failed(NoInput)
    | DoTell_unknown(NoInput)
    | DoTell_refused(RefusedIn)
  var note_record_rows: NoteId -> Row
  var note_record_out: List[Follow[Do, Msg, Ask]]
  action note_record_init: bool = all {
    note_record_rows' = Map(),
    note_record_out' = [],
  }
  action note_record_keep: bool = all {
    note_record_rows' = note_record_rows,
    note_record_out' = [],
  }
  action do_write(id: NoteId, i: WriteIn, c: Ctx): bool = {
    all {
      not(note_record_rows.keys().contains(id)),
      write_guard(i, c),
      note_record_rows' = note_record_rows.put(id, write_apply(i, c).next),
      note_record_out' = write_apply(i, c).follow,
    }
  }
  action do_tell(id: NoteId, i: NoInput, c: Ctx): bool = {
    all {
      note_record_rows.keys().contains(id),
      Set(Open).contains(note_record_rows.get(id).phase),
      tell_guard(note_record_rows.get(id), i, c),
      note_record_rows' = note_record_rows.put(id, tell_apply(note_record_rows.get(id), i, c).next),
      note_record_out' = tell_apply(note_record_rows.get(id), i, c).follow,
    }
  }
  action do_tell_inside(id: NoteId, i: NoInput, c: Ctx): bool = {
    all {
      note_record_rows.keys().contains(id),
      Set(Open).contains(note_record_rows.get(id).phase),
      tell_inside_guard(note_record_rows.get(id), i, c),
      note_record_rows' = note_record_rows.put(id, tell_inside_apply(note_record_rows.get(id), i, c).next),
      note_record_out' = tell_inside_apply(note_record_rows.get(id), i, c).follow,
    }
  }
  action do_tell_nowhere(id: NoteId, i: NoInput, c: Ctx): bool = {
    all {
      note_record_rows.keys().contains(id),
      Set(Open).contains(note_record_rows.get(id).phase),
      tell_nowhere_guard(note_record_rows.get(id), i, c),
      note_record_rows' = note_record_rows.put(id, tell_nowhere_apply(note_record_rows.get(id), i, c).next),
      note_record_out' = tell_nowhere_apply(note_record_rows.get(id), i, c).follow,
    }
  }
  action do_told(id: NoteId, i: NoInput, c: Ctx): bool = {
    all {
      note_record_rows.keys().contains(id),
      Set(Open).contains(note_record_rows.get(id).phase),
      told_guard(note_record_rows.get(id), i, c),
      note_record_rows' = note_record_rows.put(id, told_apply(note_record_rows.get(id), i, c).next),
      note_record_out' = told_apply(note_record_rows.get(id), i, c).follow,
    }
  }
  action do_tell_failed(id: NoteId, i: NoInput, c: Ctx): bool = {
    all {
      note_record_rows.keys().contains(id),
      Set(Open).contains(note_record_rows.get(id).phase),
      tell_failed_guard(note_record_rows.get(id), i, c),
      note_record_rows' = note_record_rows.put(id, tell_failed_apply(note_record_rows.get(id), i, c).next),
      note_record_out' = tell_failed_apply(note_record_rows.get(id), i, c).follow,
    }
  }
  action do_tell_unknown(id: NoteId, i: NoInput, c: Ctx): bool = {
    all {
      note_record_rows.keys().contains(id),
      Set(Open).contains(note_record_rows.get(id).phase),
      tell_unknown_guard(note_record_rows.get(id), i, c),
      note_record_rows' = note_record_rows.put(id, tell_unknown_apply(note_record_rows.get(id), i, c).next),
      note_record_out' = tell_unknown_apply(note_record_rows.get(id), i, c).follow,
    }
  }
  action do_tell_refused(id: NoteId, i: RefusedIn, c: Ctx): bool = {
    all {
      note_record_rows.keys().contains(id),
      Set(Open).contains(note_record_rows.get(id).phase),
      tell_refused_guard(note_record_rows.get(id), i, c),
      note_record_rows' = note_record_rows.put(id, tell_refused_apply(note_record_rows.get(id), i, c).next),
      note_record_out' = tell_refused_apply(note_record_rows.get(id), i, c).follow,
    }
  }
  action note_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_says = oneOf(Set("a", "b")) do_write(id, { says: k_says, }, c) },
      { do_tell(id, Nothing, c) },
      { do_tell_inside(id, Nothing, c) },
      { do_tell_nowhere(id, Nothing, c) },
      { do_told(id, Nothing, c) },
      { do_tell_failed(id, Nothing, c) },
      { do_tell_unknown(id, Nothing, c) },
      { nondet k_cause = oneOf(Set("a", "b")) nondet k_hop = oneOf(Set(0, 1, 2)) do_tell_refused(id, { cause: k_cause, hop: k_hop, }, c) },
    }
  }
  // temper:generated end
}

module notes {
  import temper.* from "./temper"
  import note_record as note_record

  pure val integrations: List[IntegrationDecl] = [
    Destination({
      name: "public", deadline: seconds(20), honours_keys: true, may_carry_personal_data: false,
      keeps_keys_for: None, status_query: None, at_most_once: false,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: PlainHttp, host: "example.com", port: 80, path_prefix: "/", streamed: None }),
    }),
    Destination({
      name: "inside", deadline: seconds(20), honours_keys: true, may_carry_personal_data: false,
      keeps_keys_for: None, status_query: None, at_most_once: false,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: PlainHttp, host: "localhost", port: 80, path_prefix: "/", streamed: None }),
    }),
    Destination({
      name: "nowhere", deadline: seconds(3), honours_keys: true, may_carry_personal_data: false,
      keeps_keys_for: None, status_query: None, at_most_once: true,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: PlainHttp, host: "example.com", port: 81, path_prefix: "/", streamed: None }),
    }),
  ]
  pure val roles: List[str] = ["owner"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppPropose), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppDeploy), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppGiveGrant), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppTakeGrant), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Note", moves: ["write", "tell", "tell_inside", "tell_nowhere", "told", "tell_failed", "tell_unknown", "tell_refused"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Note", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  var now: Time
  action init: bool = all {
    now' = wrapper_start,
    note_record::note_record_init,
  }
  action step: bool = {
    nondet principal = oneOf(wrapper_people)
    val c: Ctx = { now: now, principal: principal, cause: ByRequest }
    all {
      now' = after(now, seconds(1)),
      any {
        all {
          note_record::note_record_step(c),
        },
      },
    }
  }
  // temper:generated end
}
