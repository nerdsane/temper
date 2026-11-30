module jar_record {
  import temper.* from "./temper"

  type JarId = Id
  type Phase = Open | Shut
  type Row = { phase: Phase, coins: int, label: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type OpenIn = { label: str }
  type CoinsIn = { coins: int }

  pure val record: RecordDecl = { name: "Jar", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "open", from: FirstMove },
    { name: "put", from: Statuses([Open]) },
    { name: "take", from: Statuses([Open]) },
    { name: "ripen", from: Statuses([Open]) },
  ]
  pure val timers: List[TimerDecl] = [
    { name: "bonus", fires: "ripen", when: WaitFor(seconds(3)) },
  ]

  pure def open_guard(i: OpenIn, c: Ctx): bool = true
  pure def open_apply(i: OpenIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Open, coins: 0, label: i.label },
    follow: [ArmTimer({ timer: "bonus", input: DoRipen(Nothing) })],
  }
  pure def put_guard(t: Row, i: CoinsIn, c: Ctx): bool = require(i.coins >= 1, "A jar takes at least one coin.")
  pure def put_apply(t: Row, i: CoinsIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, coins: t.coins + i.coins }, follow: [] }
  pure def take_guard(t: Row, i: CoinsIn, c: Ctx): bool = and {
    require(i.coins >= 1, "Take at least one coin."),
    require(t.coins >= i.coins, "The jar doesn't hold that many."),
  }
  pure def take_apply(t: Row, i: CoinsIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, coins: t.coins - i.coins }, follow: [] }
  pure def ripen_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "Only the clock ripens a jar.")
  pure def ripen_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, coins: t.coins + 100 }, follow: [] }

  // temper:generated begin
  // temper:generated end
}

module jars {
  import temper.* from "./temper"
  import jar_record as jar_record

  pure val roles: List[str] = ["taker"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Jar", moves: ["open", "put", "ripen"] }), when: Always },
    { decide: Permit, who: HasRole("taker"), what: MovesOf({ record: "Jar", moves: ["take"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Jar", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
