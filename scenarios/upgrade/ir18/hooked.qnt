// SCRATCH (IR 18 freeze, never lands): a counter whose bump a signed route also asks, so the frozen IR 18 rows hold a
// Route door as ed230fd699's own admission lowers and journals it.
module hooked_record {
  import temper.* from "./temper"

  type CounterId = Id
  type Phase = Counting | Stopped
  type Row = { phase: Phase, count: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type StartIn = { from_count: int }
  type BumpIn = { amount: int }

  pure val record: RecordDecl = { name: "Counter", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "start", from: FirstMove },
    { name: "bump", from: Statuses([Counting]) },
    { name: "stop", from: Statuses([Counting]) },
  ]

  pure def start_guard(i: StartIn, c: Ctx): bool = require(i.from_count >= 0, "A count starts at zero or more.")
  pure def start_apply(i: StartIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Counting, count: i.from_count }, follow: [] }
  pure def bump_guard(t: Row, i: BumpIn, c: Ctx): bool = require(i.amount > 0, "A bump adds something.")
  pure def bump_apply(t: Row, i: BumpIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, count: t.count + i.amount }, follow: [] }
  pure def stop_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def stop_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Stopped }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module hooked {
  import temper.* from "./temper"
  import hooked_record as hooked_record

  pure val doors: List[DoorDecl] = [
    KeyDoor({ name: "hook_key", place: InHeader("x-signature") }),
    RouteDoor({
      name: "bumped",
      path: "/hooks/bumped",
      verifier: SignedBody({ digest: HmacSha256, prefix: "sha256=", signed_time: None }),
      key: "hook_key",
      event_id: None,
      moves: [{ when: [], move: "bump", id: FromBody("/id"), inputs: [{ field: "amount", part: FromBody("/amount") }] }],
    }),
  ]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Counter", moves: ["start", "bump", "stop"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Counter", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerHook, what: MovesOf({ record: "Counter", moves: ["bump"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
