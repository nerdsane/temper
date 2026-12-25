// Conditions a move's question leaves out, for checks/explorer. A guard the solver terms can say only in part (a read
// of a fold's total so far inside its body, or a choice by a set of sets) is left out of its move's conditions;
// a rule asked over that move, with no run found and no proof, names the construct and the move as a platform gap.
// A proven rule beside it names nothing, and nor does an open rule on a record no such move writes.
module rack_record {
  import temper.* from "./temper"

  type RackId = Id
  type Status = Open | Shut
  type Row = { status: Status, n: int, tags: Set[int], list: List[int], risky: bool }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Rack", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "bump", from: Statuses([Open]) },
    { name: "risk", from: Statuses([Open]) },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Open, n: 0, tags: Set(0), list: [1], risky: false },
    follow: [],
  }
  pure def bump_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def bump_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, n: t.n + 1 }, follow: [] }
  // A read of a fold's total so far inside its body: on a key no item before put in it, it stops the step, which turns
  // on the order the fold goes through the items in.
  pure def risk_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(t.n > 99999 and t.tags.fold(Map(0 -> 1), (acc, x) => acc.put(x + 1, acc.get(x))).keys().size() > 0, "Far on, and each tag's place filled.")
  pure def risk_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, risky: true }, follow: [] }

  // False, and only past the search's depth: names the fold's total read inside its body.
  val never_risky: bool = rule(every(rack_record_rows, s => not(s.risky)), "A rack never takes the risk.")
  // True, by induction over every move: proven, so it names nothing.
  val n_stays_up: bool = rule(every(rack_record_rows, s => s.n >= 0), "A rack's count is never below none.")
  // temper:generated begin
  // temper:generated end
}

module bin_record {
  import temper.* from "./temper"

  type BinId = Id
  type Status = Open | Shut
  type Row = { status: Status, n: int, tags: Set[int], odd: bool }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Bin", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "bump", from: Statuses([Open]) },
    { name: "odd_out", from: Statuses([Open]) },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Open, n: 0, tags: Set(1), odd: false },
    follow: [],
  }
  pure def bump_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def bump_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, n: t.n + 1 }, follow: [] }
  // A choice by a set of sets, which has no form: the guard can't be said.
  pure def odd_out_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(if (t.tags.map(x => Set(x)).size() > 0) t.n > 99999 else t.n > 99998, "Far on.")
  pure def odd_out_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, odd: true }, follow: [] }

  // False, and only past the search's depth: names the set of sets.
  val never_odd: bool = rule(every(bin_record_rows, s => not(s.odd)), "A bin is never odd.")
  // temper:generated begin
  // temper:generated end
}

module tag_record {
  import temper.* from "./temper"

  type TagId = Id
  type Status = Open | Shut
  type Row = { status: Status, n: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Tag", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "bump", from: Statuses([Open]) },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open, n: 0 }, follow: [] }
  pure def bump_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def bump_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, n: t.n + 1 }, follow: [] }

  // False, and only past the search's depth, on a record no move that drops a condition writes: names nothing.
  val tag_stays_small: bool = rule(every(tag_record_rows, s => s.n < 100000), "A tag's count stays below a hundred thousand.")
  // temper:generated begin
  // temper:generated end
}

module dropped {
  import temper.* from "./temper"
  import rack_record as rack_record
  import bin_record as bin_record
  import tag_record as tag_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Rack", moves: ["open", "bump", "risk"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Bin", moves: ["open", "bump", "odd_out"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Tag", moves: ["open", "bump"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
