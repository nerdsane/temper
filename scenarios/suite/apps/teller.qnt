// A teller, written for scenarios/suite (S-WORK-07, S-DOOR-12): real Quint through the one loader and real admission,
// whose moves each ask one plain outside effect, a CallOutside, of one of four destinations that declare what S-DOOR-12
// lets a destination declare: `queried` honours keys and has a status query, `once` is at most once and has a status
// query too, which at most once beats, `bare` does not honour keys, so its effects may repeat, and `brief` honours keys
// that its target keeps for ten seconds, which bounds its resends. Each tell is a record of its own, and its again asks a
// second effect of the same record, which waits behind the first. How an effect ends is the move it feeds. The storm
// installs it through the front, and scripts what each tell's own target answers in its one outside world.
module tell_record {
  import temper.* from "./temper"

  type TellId = Id
  type Phase = Asked | Told | Failed | Unknown | Refused
  type Row = { phase: Phase, path: str, asked: int }
  type Msg = NoMsgs
  type Ask = { method: str, path: str, body: str }
  type TellIn = { path: str }
  type RefusedIn = { cause: str, hop: int }

  pure val record: RecordDecl = { name: "Tell", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "tell_queried", from: FirstMove },
    { name: "tell_once", from: FirstMove },
    { name: "tell_bare", from: FirstMove },
    { name: "tell_brief", from: FirstMove },
    { name: "tell_again", from: Statuses([Asked, Told, Failed, Unknown, Refused]) },
    { name: "told", from: Statuses([Asked, Told, Failed, Unknown, Refused]) },
    { name: "tell_failed", from: Statuses([Asked, Told, Failed, Unknown, Refused]) },
    { name: "tell_unknown", from: Statuses([Asked, Told, Failed, Unknown, Refused]) },
    { name: "tell_refused", from: Statuses([Asked, Told, Failed, Unknown, Refused]) },
  ]
  pure val tell_paths: Paths = {
    applied: Some("told"), failed: Some("tell_failed"), unknown: Some("tell_unknown"), refused: Some("tell_refused"),
  }

  pure def tell_queried_guard(i: TellIn, c: Ctx): bool = true
  pure def tell_queried_apply(i: TellIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked, path: i.path, asked: 1 },
    follow: [CallOutside({ destination: "queried", request: { method: "POST", path: i.path, body: "tell" }, paths: tell_paths })],
  }
  pure def tell_once_guard(i: TellIn, c: Ctx): bool = true
  pure def tell_once_apply(i: TellIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked, path: i.path, asked: 1 },
    follow: [CallOutside({ destination: "once", request: { method: "POST", path: i.path, body: "tell" }, paths: tell_paths })],
  }
  pure def tell_bare_guard(i: TellIn, c: Ctx): bool = true
  pure def tell_bare_apply(i: TellIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked, path: i.path, asked: 1 },
    follow: [CallOutside({ destination: "bare", request: { method: "POST", path: i.path, body: "tell" }, paths: tell_paths })],
  }
  pure def tell_brief_guard(i: TellIn, c: Ctx): bool = true
  pure def tell_brief_apply(i: TellIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked, path: i.path, asked: 1 },
    follow: [CallOutside({ destination: "brief", request: { method: "POST", path: i.path, body: "tell" }, paths: tell_paths })],
  }
  pure def tell_again_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def tell_again_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, phase: Asked, asked: t.asked + 1 },
    follow: [CallOutside({ destination: "queried", request: { method: "POST", path: t.path, body: "again" }, paths: tell_paths })],
  }
  pure def told_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_effect_answer(c), "Only an outside call's answer ends it.")
  pure def told_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Told }, follow: [] }
  pure def tell_failed_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_effect_answer(c), "Only an outside call's answer ends it.")
  pure def tell_failed_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Failed }, follow: [] }
  pure def tell_unknown_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_effect_answer(c), "Only an outside call's answer ends it.")
  pure def tell_unknown_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Unknown }, follow: [] }
  pure def tell_refused_guard(t: Row, i: RefusedIn, c: Ctx): bool = require(by_effect_answer(c), "Only an outside call's answer ends it.")
  pure def tell_refused_apply(t: Row, i: RefusedIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Refused }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module teller {
  import temper.* from "./temper"
  import tell_record as tell_record

  pure val doors: List[DoorDecl] = [
    DestinationDoor({
      name: "queried", deadline: seconds(5), honours_keys: true, may_carry_personal_data: false,
      keeps_keys_for: None, status_query: Some("/status"), at_most_once: false,
      reach: ReachEndpoint({ scheme: SecureHttp, host: "queried.teller.example", port: 443, path_prefix: "/v1/", streamed: None }),
    }),
    DestinationDoor({
      name: "once", deadline: seconds(5), honours_keys: true, may_carry_personal_data: false,
      keeps_keys_for: None, status_query: Some("/status"), at_most_once: true,
      reach: ReachEndpoint({ scheme: SecureHttp, host: "once.teller.example", port: 443, path_prefix: "/v1/", streamed: None }),
    }),
    DestinationDoor({
      name: "bare", deadline: seconds(5), honours_keys: false, may_carry_personal_data: false,
      keeps_keys_for: None, status_query: None, at_most_once: false,
      reach: ReachEndpoint({ scheme: SecureHttp, host: "bare.teller.example", port: 443, path_prefix: "/v1/", streamed: None }),
    }),
    DestinationDoor({
      name: "brief", deadline: seconds(5), honours_keys: true, may_carry_personal_data: false,
      keeps_keys_for: Some(seconds(10)), status_query: None, at_most_once: false,
      reach: ReachEndpoint({ scheme: SecureHttp, host: "brief.teller.example", port: 443, path_prefix: "/v1/", streamed: None }),
    }),
  ]
  pure val statements: List[Statement] = [
    {
      decide: Permit, who: CallerPerson,
      what: MovesOf({ record: "Tell", moves: ["tell_queried", "tell_once", "tell_bare", "tell_brief", "tell_again", "told", "tell_failed", "tell_unknown", "tell_refused"] }),
      when: Always,
    },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Tell", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
