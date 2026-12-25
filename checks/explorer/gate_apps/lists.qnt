// Lists, for checks/explorer: what the solver terms must prove of a list's length, appends, tails and joins, what they
// must not, a rule false only past the search's depth that facts true of every list can't prove, and a list's first
// item read in a rule, which stays a named gap.
module shelf_record {
  import temper.* from "./temper"

  type ShelfId = Id
  type Status = Open | Shut
  type Row = {
    status: Status,
    marks: List[str],
    count: int,
    first: str,
  }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddIn = { label: str }

  pure val record: RecordDecl = { name: "Shelf", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "add", from: Statuses([Open]) },
    { name: "double", from: Statuses([Open]) },
    { name: "peel", from: Statuses([Open]) },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Open, marks: [], count: 0, first: "" },
    follow: [],
  }
  pure def add_guard(t: Row, i: AddIn, c: Ctx): bool = true
  pure def add_apply(t: Row, i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, marks: t.marks.append(i.label), count: t.count + 1 },
    follow: [],
  }
  pure def double_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def double_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, marks: t.marks.concat(t.marks), count: t.count * 2 },
    follow: [],
  }
  // The first item and all but it of a list with any: a move on an empty list would stop, and its guard says it has one.
  pure def peel_guard(t: Row, i: NoInput, c: Ctx): bool = require(t.count > 0, "Something to peel.")
  pure def peel_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, first: t.marks.head(), marks: t.marks.tail(), count: t.count - 1 },
    follow: [],
  }
  // True: a length is never below none.
  val marks_are_counted: bool = rule(every(shelf_record_rows, s => s.marks.length() >= 0), "A length is never below none.")
  // True, by induction over every move: the count is the list's length.
  val count_is_the_length: bool = rule(every(shelf_record_rows, s => s.marks.length() == s.count), "The count is the length.")
  // False, and only past the search's depth: facts true of every list can't prove it.
  val marks_stay_short: bool = rule(every(shelf_record_rows, s => s.marks.length() < 100000), "Never a hundred thousand marks.")
  // False within the search's depth: two adds break it.
  val marks_stay_single: bool = rule(every(shelf_record_rows, s => s.marks.length() < 2), "Never two marks.")
  // A first item read in a rule stays a named gap: on an empty list it stops, and a rule has no condition to say so.
  val head_is_named: bool = rule(every(shelf_record_rows, s => s.count == 0 or s.marks.head() == s.marks.head()), "A first mark is itself.")
  // temper:generated begin
  // temper:generated end
}

module shelves {
  import temper.* from "./temper"
  import shelf_record as shelf_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Shelf", moves: ["open", "add", "double", "peel"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
