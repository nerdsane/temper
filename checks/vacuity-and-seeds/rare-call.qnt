// A note told outside only on one code in twelve, so no seed of 1 to 16 fails its outside call. For
// checks/85-vacuity-and-seeds: its set misses OutsideStepFailed, so admission runs seeds 9 to 16 past it (decision 202),
// and refuses it after them.
module note_record {
  import temper.* from "./temper"

  type NoteId = Id
  type Phase = Open | Told | TellFailed | TellUnknown | TellRefused
  type Row = { phase: Phase, says: str, why: str }
  type Msg = NoMsgs
  type Ask = { method: str, path: str, body: str }
  type WriteIn = { says: str }
  type TellIn = { a: int }
  type RefusedIn = { cause: str, hop: int }

  pure val record: RecordDecl = { name: "Note", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "write", from: FirstMove },
    { name: "tell", from: Statuses([Open]) },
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
  pure def tell_guard(t: Row, i: TellIn, c: Ctx): bool = require(i.a == 0, "A note is told only on the one code.")
  pure def tell_apply(t: Row, i: TellIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [CallOutside({ destination: "far", request: { method: "GET", path: "", body: "" }, paths: tell_paths })],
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
  // temper:generated end
}

module notes {
  import temper.* from "./temper"
  import note_record as note_record

  pure val integrations: List[IntegrationDecl] = [
    Destination({
      name: "far", deadline: seconds(20), honours_keys: true, may_carry_personal_data: false,
      keeps_keys_for: None, status_query: None, at_most_once: false,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: PlainHttp, host: "far.invalid", port: 80, path_prefix: "/", streamed: None }),
    }),
  ]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Note", moves: ["write", "tell", "told", "tell_failed", "tell_unknown", "tell_refused"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
