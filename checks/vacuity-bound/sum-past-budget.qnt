// One set with two actions pass 1 can't show. pick takes a sum its guard compares with its last variant, beside three
// whole numbers its guard reads, which the app compares with 0, 5, 10 and the members of LEVELS: 4 variants x 19^3
// numbers = 27,436 assignments, past the 15,000 a search may, so pass 1 skips it. stuck's guard asks for a level above
// ten and below five at once, so no state enables it; with pick skipped its set is unfinished, so it is not shown, never
// dead. A narrowed round, trying of each input what its own guard compares it with, shows pick enabled; stuck stays
// not shown and the app is admitted. For checks/85-vacuity-bound.
module tray_record {
  import temper.* from "./temper"

  type TrayId = Id
  type Phase = Open | Done
  type Kind = First | Second | Third | Last
  type Row = { phase: Phase, level: int, total: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type OpenIn = { level: int }
  type PickIn = { kind: Kind, a: int, b: int, c: int }
  type StuckIn = { level: int }

  pure val LEVELS: Set[int] = Set(1, 3, 5, 7, 9, 11, 13, 15)
  pure val record: RecordDecl = { name: "Tray", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "open", from: FirstMove },
    { name: "pick", from: Statuses([Open]) },
    { name: "stuck", from: Statuses([Open]) },
  ]

  pure def open_guard(i: OpenIn, c: Ctx): bool = require(LEVELS.contains(i.level), "A tray opens at one of its levels.")
  pure def open_apply(i: OpenIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Open, level: i.level, total: 0 }, follow: [] }
  pure def pick_guard(t: Row, i: PickIn, c: Ctx): bool = require(i.kind == Last and i.a + i.b + i.c >= 0, "A tray picks its last kind, at a total of zero or more.")
  pure def pick_apply(t: Row, i: PickIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Done, total: i.a + i.b + i.c }, follow: [] }
  pure def stuck_guard(t: Row, i: StuckIn, c: Ctx): bool = require(i.level > 10 and i.level < 5, "A tray sticks above ten and below five at once.")
  pure def stuck_apply(t: Row, i: StuckIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, level: i.level }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module tray {
  import temper.* from "./temper"
  import tray_record as tray_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Tray", moves: ["open", "pick", "stuck"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
