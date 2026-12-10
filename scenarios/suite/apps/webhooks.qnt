// Inbound verifying middleware app for scenarios/hooks (S-DOOR-05, S-DOOR-10, S-EVOLVE-08):
// Stripe multi-v1 HMAC-SHA256 + 5 MiB fresh-instance guard, Tensorlake Svix/Standard Webhooks
// `whsec_` base64 + multi-key rotation, and sealed-boundary probes (debug_message leak attempt,
// WASM trap, fuel exhaustion, and 0-key public verifying route).
module event_record {
  import temper.* from "./temper"

  type HookEventId = Id
  type HookEventStatus = Received | Archived
  type Row = { status: HookEventStatus, source: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type RecordIn = { source: str }

  pure val record: RecordDecl = { name: "HookEvent", status: "status" }
  pure val moves: List[MoveDecl[HookEventStatus]] = [
    { name: "record", from: FirstMove },
  ]

  pure def record_guard(i: RecordIn, c: Ctx): bool = true
  pure def record_apply(i: RecordIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Received, source: i.source },
    follow: [],
  }
}

module webhooks {
  import temper.* from "./temper"
  import event_record as event_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "HookEvent", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerHook, what: MovesOf({ record: "HookEvent", moves: ["record"] }), when: Always },
  ]

  pure val integrations: List[IntegrationDecl] = [
    Secret({ name: "stripe_key" }),
    Secret({ name: "svix_primary" }),
    Secret({ name: "svix_secondary" }),
    Secret({ name: "svix_missing_a" }),
    Secret({ name: "svix_missing_b" }),
    Secret({ name: "probe_secret" }),
    Route({
      name: "stripe",
      path: "/stripe",
      middleware: "stripe_verify",
      params: [],
      keys: ["stripe_key"],
      event_id: Some(FromBody("/id")),
      moves: [{
        when: [],
        move: "record",
        id: FromBody("/record_id"),
        inputs: [{ field: "source", part: FromBody("/source") }],
      }],
    }),
    Route({
      name: "svix",
      path: "/svix",
      middleware: "svix_verify",
      params: [],
      keys: ["svix_primary", "svix_secondary"],
      event_id: Some(FromHeader("svix-id")),
      moves: [{
        when: [],
        move: "record",
        id: FromBody("/record_id"),
        inputs: [{ field: "source", part: FromBody("/source") }],
      }],
    }),
    Route({
      name: "svix_unkeyed",
      path: "/svix-unkeyed",
      middleware: "svix_verify",
      params: [],
      keys: ["svix_missing_a", "svix_missing_b"],
      event_id: Some(FromHeader("svix-id")),
      moves: [{
        when: [],
        move: "record",
        id: FromBody("/record_id"),
        inputs: [{ field: "source", part: FromBody("/source") }],
      }],
    }),
    Route({
      name: "leaky",
      path: "/leaky",
      middleware: "probe_verify",
      params: [{ name: "mode", value: "leak" }],
      keys: ["probe_secret"],
      event_id: Some(FromBody("/id")),
      moves: [{
        when: [],
        move: "record",
        id: FromBody("/record_id"),
        inputs: [{ field: "source", part: FromBody("/source") }],
      }],
    }),
    Route({
      name: "trapping",
      path: "/trapping",
      middleware: "probe_verify",
      params: [{ name: "mode", value: "trap" }],
      keys: ["probe_secret"],
      event_id: Some(FromBody("/id")),
      moves: [{
        when: [],
        move: "record",
        id: FromBody("/record_id"),
        inputs: [{ field: "source", part: FromBody("/source") }],
      }],
    }),
    Route({
      name: "looping",
      path: "/looping",
      middleware: "probe_verify",
      params: [{ name: "mode", value: "fuel" }],
      keys: ["probe_secret"],
      event_id: Some(FromBody("/id")),
      moves: [{
        when: [],
        move: "record",
        id: FromBody("/record_id"),
        inputs: [{ field: "source", part: FromBody("/source") }],
      }],
    }),
    Route({
      name: "public_hook",
      path: "/public",
      middleware: "probe_verify",
      params: [
        { name: "mode", value: "public" },
        { name: "expected", value: "open-sesame" },
      ],
      keys: [],
      event_id: Some(FromBody("/id")),
      moves: [{
        when: [],
        move: "record",
        id: FromBody("/record_id"),
        inputs: [{ field: "source", part: FromBody("/source") }],
      }],
    }),
  ]

  pure val modules: List[ModuleDecl] = [
    {
      name: "stripe_verify",
      source_hash: "ffddbc807eab3daccbc2ff1265fd38a9db1a5dec4c9e52ab9f043cb919255f25",
      form: VerifyingModule,
      input: "",
      answer: "",
      constraints: [],
    },
    {
      name: "svix_verify",
      source_hash: "e436728e617a16f0ad82e752e2585975f285d16215fdffbd0ae68df0d26fdd89",
      form: VerifyingModule,
      input: "",
      answer: "",
      constraints: [],
    },
    {
      name: "probe_verify",
      source_hash: "6e447c573df6e739a7298aef908d963ea12c1ae201d1ba8451ff66deef47bcf7",
      form: VerifyingModule,
      input: "",
      answer: "",
      constraints: [],
    },
  ]

  pure val limits: List[LimitDecl] = [
    ModuleMemoryLimit({ mod: "stripe_verify", bytes: 8388608 }),
    ModuleFuelLimit({ mod: "probe_verify", fuel: 200000 }),
  ]
}
