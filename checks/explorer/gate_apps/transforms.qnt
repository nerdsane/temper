// Transforms, for checks/explorer: what the solver terms must prove of a set each of whose items is turned into
// another, what they must not, a rule false only past the search's depth that what a set's items turn into can't
// prove, and items turned into sets, which stay a named gap.
module tray_record {
  import temper.* from "./temper"

  type TrayId = Id
  type Status = Open | Shut
  type Row = {
    status: Status,
    tags: Set[int],
    shifted: Set[int],
  }
  type Msg = NoMsgs
  type Ask = NoAsks
  type TagIn = { tag: int }

  pure val record: RecordDecl = { name: "Tray", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "tag", from: Statuses([Open]) },
    { name: "shift", from: Statuses([Open]) },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Open, tags: Set(1), shifted: Set(1, 1).map(t => t + 1) },
    follow: [],
  }
  // A tag is above none; each one shifted is one more.
  pure def tag_guard(t: Row, i: TagIn, c: Ctx): bool = require(i.tag > 0, "A tag is above none.")
  pure def tag_apply(t: Row, i: TagIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, tags: t.tags.union(Set(i.tag)), shifted: t.shifted.union(Set(i.tag + 1)) },
    follow: [],
  }
  pure def shift_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def shift_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, shifted: t.tags.map(tag => tag + 1) },
    follow: [],
  }
  // True, by induction over every move: tags are above none, so each shifted one is above one.
  val shifted_are_above_one: bool = rule(every(tray_record_rows, s => s.tags.forall(t => t > 0) and s.shifted.forall(t => t > 1)), "Shifted tags are above one.")
  // True, by induction over every move: the first tag stays, so its shift is always there.
  val first_shift_stays: bool = rule(every(tray_record_rows, s => s.tags.contains(1) and s.shifted.contains(2)), "The first tag's shift stays.")
  // False within the search's depth: a tag of two shifts to three.
  val shifted_stay_small: bool = rule(every(tray_record_rows, s => s.shifted.forall(t => t < 3)), "Shifted tags stay below three.")
  // False, and only past the search's depth: what a set's items turn into can't prove it.
  val shifted_stay_few: bool = rule(every(tray_record_rows, s => s.shifted.forall(t => t < 100000)), "Shifted tags stay below a hundred thousand.")
  // False, and only past the search's depth, where a tag is 99999: a map that held less than it does would prove it.
  val turned_stay_few: bool = rule(every(tray_record_rows, s => s.tags.map(t => t + 1).forall(t => t < 100000)), "Turned tags stay below a hundred thousand.")
  // Items turned into sets stay a named gap: a set of sets has no form here.
  val turned_sets_are_named: bool = rule(every(tray_record_rows, s => s.tags.map(t => Set(t)).size() >= 0), "A set of sets is never below none.")
  // temper:generated begin
  // temper:generated end
}

module trays {
  import temper.* from "./temper"
  import tray_record as tray_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Tray", moves: ["open", "tag", "shift"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
