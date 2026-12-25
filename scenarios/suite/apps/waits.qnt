// Waits that lapse, written for checks/49-status-timers: real Quint through the generator and the one loader, on the real
// machine through the seam. It says nothing true of any real wait. A wait opens waiting, and once it has waited thirty
// seconds its timer lapses it. A poke leaves it waiting and its timer as it was. A settle takes it out of waiting, so its
// timer goes, and a reopen puts it back, so its timer starts again; a close moves a settled wait on, between two statuses
// the timer is not on, so it touches the timer not at all. No move arms or cancels the timer: the step does, from the
// status each move finds and the one it leaves (S-WORK-01, decision 191 (p) item 4).
module wait_record {
  import temper.* from "./temper"

  type WaitId = Id
  type WaitStatus = Waiting | Settled | Closed | Lapsed
  type Row = { status: WaitStatus, pokes: int, lapses: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Wait", status: "status" }
  pure val moves: List[MoveDecl[WaitStatus]] = [
    { name: "open", from: FirstMove },
    { name: "poke", from: Statuses([Waiting]) },
    { name: "settle", from: Statuses([Waiting]) },
    { name: "reopen", from: Statuses([Settled]) },
    { name: "close", from: Statuses([Settled]) },
    { name: "lapse", from: Statuses([Waiting]) },
  ]
  pure val status_timers: List[StatusTimer[WaitStatus]] = [
    { name: "lapsing", while_in: Waiting, after: seconds(30), fires: "lapse" },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Waiting, pokes: 0, lapses: 0 },
    follow: [],
  }
  pure def poke_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def poke_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, pokes: t.pokes + 1 }, follow: [] }
  pure def settle_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def settle_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Settled }, follow: [] }
  pure def reopen_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def reopen_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Waiting }, follow: [] }
  pure def close_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Closed }, follow: [] }
  pure def lapse_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "A wait lapses only by its timer.")
  pure def lapse_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Lapsed, lapses: t.lapses + 1 },
    follow: [],
  }
}

module waits {
  import temper.* from "./temper"
  import wait_record as wait_record

  pure val statements: List[Statement] = [
    {
      decide: Permit,
      who: CallerPerson,
      what: MovesOf({ record: "Wait", moves: ["open", "poke", "settle", "reopen", "close", "lapse"] }),
      when: Always,
    },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Wait", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerHook, what: MovesOf({ record: "Wait", moves: ["open", "poke", "settle"] }), when: Always },
  ]
  // Four inbound routes for scenarios/hooks, three of them one of each verifier: a delivery signed over its body that
  // opens a wait once per event, one signed over its time and body that settles one, and one that carries a shared token
  // and pokes one; and a fourth that carries a token under a key the platform never writes, so nothing it carries verifies.
  pure val integrations: List[IntegrationDecl] = [
    Secret({ name: "signing_key" }),
    Secret({ name: "stamping_key" }),
    Secret({ name: "token_key" }),
    Secret({ name: "unwritten_key" }),
    Route({
      name: "opened",
      path: "/opened",
      middleware: "hmac_verify",
      params: [
        { name: "digest", value: "sha256" },
        { name: "header", value: "x-hub-signature-256" },
        { name: "prefix", value: "sha256=" },
      ],
      keys: ["signing_key"],
      event_id: Some(FromHeader("x-github-delivery")),
      moves: [{ when: [{ part: FromHeader("x-github-event"), is: "opened" }], move: "open", id: FromBody("/wait/id"), inputs: [] }],
    }),
    Route({
      name: "stamped",
      path: "/stamped",
      middleware: "hmac_verify",
      params: [
        { name: "digest", value: "sha1" },
        { name: "header", value: "x-stamp-signature" },
        { name: "signed_time_header", value: "x-signed-at" },
      ],
      keys: ["stamping_key"],
      event_id: None,
      moves: [{ when: [], move: "settle", id: FromBody("/id"), inputs: [] }],
    }),
    Route({
      name: "poked",
      path: "/poked",
      middleware: "token_verify",
      params: [{ name: "header", value: "x-hook-token" }],
      keys: ["token_key"],
      event_id: Some(FromBody("/event")),
      moves: [{ when: [], move: "poke", id: FromBody("/id"), inputs: [] }],
    }),
    Route({
      name: "unkeyed",
      path: "/unkeyed",
      middleware: "token_verify",
      params: [{ name: "header", value: "x-unwritten-token" }],
      keys: ["unwritten_key"],
      event_id: Some(FromBody("/event")),
      moves: [{ when: [], move: "poke", id: FromBody("/id"), inputs: [] }],
    }),
  ]
  pure val modules: List[ModuleDecl] = [
    {
      name: "hmac_verify",
      source_hash: "4b7b4cc790f9cca61c42a5693bb5fc9f6ee098b2bc307a8fe0f72647d721a0d6",
      form: VerifyingModule,
      input: "",
      answer: "",
      constraints: [],
    },
    {
      name: "token_verify",
      source_hash: "7b28bf5a60e2c3fc749e6ec78bc444682bedadaaf8592b075952015faccd9f05",
      form: VerifyingModule,
      input: "",
      answer: "",
      constraints: [],
    },
  ]
}
