// Standing, written for scenarios/upgrade_standing (S-POLICY-09): three records, each of which gives the role founder
// by the library's follow-on, each from a different kind of row a cluster leaves behind: a Giver's add gives it at once
// (its row's pending follow-on), a Caller's ask asks one plain outside effect and gives it by whichever way that effect
// ends (its row's waiting call), and a Clock's wind leaves it waiting on a status timer, whose fire gives it (its row's
// armed timer). Each give goes on by the path its outcome takes, so the record says where its grant stands: Holding if
// it was given, Turned if it was not. Any person moves them all (so a judge that sees no grant given before an upgrade
// still knows each move is theirs); only an owner may give the app's grants. It says nothing true of any real app.
module giver_record {
  import temper.* from "./temper"

  type GiverId = Id
  type Phase = Giving | Holding | Turned
  type Row = { phase: Phase, holder: User }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddIn = { holder: User }

  pure val record: RecordDecl = { name: "Giver", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "add", from: FirstMove },
    { name: "given", from: Statuses([Giving]) },
    { name: "turned", from: Statuses([Giving]) },
  ]
  pure val giving: Paths = { applied: Some("given"), failed: Some("turned"), unknown: Some("turned"), refused: Some("turned") }

  pure def add_guard(i: AddIn, c: Ctx): bool = true
  pure def add_apply(i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Giving, holder: i.holder },
    follow: [GiveGrant({ holder: i.holder, what: GrantRole("founder"), scope: None, expiry: None, budget: None, paths: giving })],
  }
  pure def given_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A give ends by how it ended.")
  pure def given_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Holding }, follow: [] }
  pure def turned_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A give ends by how it ended.")
  pure def turned_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Turned }, follow: [] }
}

module caller_record {
  import temper.* from "./temper"

  type CallerId = Id
  type Phase = Asked | Giving | Holding | Turned
  type Row = { phase: Phase, holder: User }
  type Msg = NoMsgs
  type Ask = { method: str, path: str, body: str }
  type AskIn = { holder: User }
  type RefusedIn = { cause: str, hop: int }

  pure val record: RecordDecl = { name: "Caller", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "ask", from: FirstMove },
    { name: "told", from: Statuses([Asked]) },
    { name: "tell_failed", from: Statuses([Asked]) },
    { name: "tell_unknown", from: Statuses([Asked]) },
    { name: "tell_refused", from: Statuses([Asked]) },
    { name: "given", from: Statuses([Giving]) },
    { name: "turned", from: Statuses([Giving]) },
  ]
  pure val tell_paths: Paths = {
    applied: Some("told"), failed: Some("tell_failed"), unknown: Some("tell_unknown"), refused: Some("tell_refused"),
  }
  pure val giving: Paths = { applied: Some("given"), failed: Some("turned"), unknown: Some("turned"), refused: Some("turned") }

  pure def ask_guard(i: AskIn, c: Ctx): bool = true
  pure def ask_apply(i: AskIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked, holder: i.holder },
    follow: [CallOutside({ destination: "bare", request: { method: "POST", path: "standing", body: "ask" }, paths: tell_paths })],
  }
  pure def told_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_effect_answer(c), "Only the call's end gives.")
  pure def told_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, phase: Giving },
    follow: [GiveGrant({ holder: t.holder, what: GrantRole("founder"), scope: None, expiry: None, budget: None, paths: giving })],
  }
  pure def tell_failed_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_effect_answer(c), "Only the call's end gives.")
  pure def tell_failed_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, phase: Giving },
    follow: [GiveGrant({ holder: t.holder, what: GrantRole("founder"), scope: None, expiry: None, budget: None, paths: giving })],
  }
  pure def tell_unknown_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_effect_answer(c), "Only the call's end gives.")
  pure def tell_unknown_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, phase: Giving },
    follow: [GiveGrant({ holder: t.holder, what: GrantRole("founder"), scope: None, expiry: None, budget: None, paths: giving })],
  }
  pure def tell_refused_guard(t: Row, i: RefusedIn, c: Ctx): bool = require(by_effect_answer(c), "Only the call's end gives.")
  pure def tell_refused_apply(t: Row, i: RefusedIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, phase: Giving },
    follow: [GiveGrant({ holder: t.holder, what: GrantRole("founder"), scope: None, expiry: None, budget: None, paths: giving })],
  }
  pure def given_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A give ends by how it ended.")
  pure def given_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Holding }, follow: [] }
  pure def turned_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A give ends by how it ended.")
  pure def turned_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Turned }, follow: [] }
}

module clock_record {
  import temper.* from "./temper"

  type ClockId = Id
  type Phase = Ticking | Giving | Holding | Turned
  type Row = { phase: Phase, holder: User }
  type Msg = NoMsgs
  type Ask = NoAsks
  type WindIn = { holder: User }

  pure val record: RecordDecl = { name: "Clock", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "wind", from: FirstMove },
    { name: "fire", from: Statuses([Ticking]) },
    { name: "given", from: Statuses([Giving]) },
    { name: "turned", from: Statuses([Giving]) },
  ]
  pure val status_timers: List[StatusTimer[Phase]] = [
    { name: "due", while_in: Ticking, after: minutes(10), fires: "fire" },
  ]
  pure val giving: Paths = { applied: Some("given"), failed: Some("turned"), unknown: Some("turned"), refused: Some("turned") }

  pure def wind_guard(i: WindIn, c: Ctx): bool = true
  pure def wind_apply(i: WindIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Ticking, holder: i.holder }, follow: [] }
  pure def fire_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "A clock fires only by its timer.")
  pure def fire_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, phase: Giving },
    follow: [GiveGrant({ holder: t.holder, what: GrantRole("founder"), scope: None, expiry: None, budget: None, paths: giving })],
  }
  pure def given_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A give ends by how it ended.")
  pure def given_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Holding }, follow: [] }
  pure def turned_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A give ends by how it ended.")
  pure def turned_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Turned }, follow: [] }
}

module standing {
  import temper.* from "./temper"
  import giver_record as giver_record
  import caller_record as caller_record
  import clock_record as clock_record

  pure val roles: List[str] = ["owner", "founder"]
  pure val integrations: List[IntegrationDecl] = [
    Destination({
      name: "bare", deadline: seconds(5), honours_keys: false, may_carry_personal_data: false,
      keeps_keys_for: None, status_query: None, at_most_once: false,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: SecureHttp, host: "bare.teller.example", port: 443, path_prefix: "/v1/", streamed: None }),
    }),
  ]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Giver", moves: ["add", "given", "turned"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Giver", fields: AllFields }), when: Always },
    {
      decide: Permit, who: CallerPerson,
      what: MovesOf({ record: "Caller", moves: ["ask", "told", "tell_failed", "tell_unknown", "tell_refused", "given", "turned"] }),
      when: Always,
    },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Caller", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Clock", moves: ["wind", "fire", "given", "turned"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Clock", fields: AllFields }), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppGiveGrant), when: Always },
  ]
}
