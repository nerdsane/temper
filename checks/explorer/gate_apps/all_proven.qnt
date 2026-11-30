// An app whose one rule the install gate's second step proves, written for checks/82-proof-budget: what a bundle comes to
// when every rule has an admitting verdict and the steps after it have not landed.
module switch_record {
  import temper.* from "./temper"

  type SwitchId = Id
  type Status = Up | Down
  type Row = { status: Status, flips: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Switch", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "install", from: FirstMove },
    { name: "press", from: Statuses([Up]) },
  ]

  pure def install_guard(i: NoInput, c: Ctx): bool = true
  pure def install_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Up, flips: 0 }, follow: [] }
  pure def press_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def press_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Down, flips: t.flips + 1 }, follow: [] }

  val flips_are_counted: bool = rule(every(switch_record_rows, one => one.flips >= 0), "A switch's flips are never below zero.")
  // temper:generated begin
  // temper:generated end
}

module switches {
  import temper.* from "./temper"
  import switch_record as switch_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Switch", moves: ["install", "press"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
