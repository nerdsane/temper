// Set sizes, for checks/explorer: what the solver terms must prove of a set's size through adds, removals and joins,
// what they must not, a rule false only past the search's depth that facts true of every finite set can't prove, and a
// filtered set's size read in a rule, which stays a named gap.
module tray_record {
  import temper.* from "./temper"

  type TrayId = Id
  type Status = Open | Shut
  type Row = {
    status: Status,
    tags: Set[str],
    kept: Set[str],
    picked: Set[str],
    count: int,
  }
  type Msg = NoMsgs
  type Ask = NoAsks
  type TagIn = { label: str }

  pure val record: RecordDecl = { name: "Tray", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "tag", from: Statuses([Open]) },
    { name: "untag", from: Statuses([Open]) },
    { name: "merge", from: Statuses([Open]) },
    { name: "trim", from: Statuses([Open]) },
    { name: "sift", from: Statuses([Open]) },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Open, tags: Set("first"), kept: Set(), picked: Set(), count: 1 },
    follow: [],
  }
  // An add counts only a tag the tray doesn't hold yet.
  pure def tag_guard(t: Row, i: TagIn, c: Ctx): bool = true
  pure def tag_apply(t: Row, i: TagIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, tags: t.tags.union(Set(i.label)), count: if (t.tags.contains(i.label)) t.count else t.count + 1 },
    follow: [],
  }
  // A removal keeps the tray's first tag, so it never empties the set.
  pure def untag_guard(t: Row, i: TagIn, c: Ctx): bool = require(i.label != "first", "The first tag stays.")
  pure def untag_apply(t: Row, i: TagIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, tags: t.tags.exclude(Set(i.label)), count: if (t.tags.contains(i.label)) t.count - 1 else t.count },
    follow: [],
  }
  pure def merge_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def merge_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, kept: t.kept.union(t.tags) },
    follow: [],
  }
  pure def trim_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def trim_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, kept: t.kept.intersect(t.tags) },
    follow: [],
  }
  // What is kept and not tagged, met with a written set of one: at most that one.
  pure def sift_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def sift_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, picked: t.kept.exclude(t.tags).intersect(Set("first")) },
    follow: [],
  }
  // True: a size is never below none.
  val tags_are_counted: bool = rule(every(tray_record_rows, s => s.tags.size() >= 0), "A size is never below none.")
  // True, by induction over every move: the count is the number of tags.
  val count_is_the_size: bool = rule(every(tray_record_rows, s => s.tags.size() == s.count), "The count is the size.")
  // True, by induction over every move: the first tag is never removed, so the tray always has a tag.
  val tags_never_empty: bool = rule(every(tray_record_rows, s => s.tags.contains("first") and s.tags.size() > 0), "A tray always has a tag.")
  // True: a set with no size holds nothing, through joins and meets.
  val none_holds_nothing: bool = rule(every(tray_record_rows, s => s.kept.size() > 0 or not(s.kept.contains("first"))), "An empty set holds nothing.")
  // False, and only past the search's depth: facts true of every finite set can't prove it.
  val tags_stay_few: bool = rule(every(tray_record_rows, s => s.tags.size() < 100000), "Never a hundred thousand tags.")
  // False within the search's depth: one tag breaks it.
  val tags_stay_single: bool = rule(every(tray_record_rows, s => s.tags.size() < 2), "Never two tags.")
  // True: a set met with a written set of one has at most one.
  val picked_stays_single: bool = rule(every(tray_record_rows, s => s.picked.size() <= 1), "At most one picked.")
  // True: a set written with one item twice holds it once.
  val twice_counts_once: bool = rule(every(tray_record_rows, s => Set("first", "first").size() == 1), "Twice is once.")
  // False, and only past the search's depth, where the count is that number: counting a written item twice would prove it.
  val written_twice_is_two: bool = rule(every(tray_record_rows, s => Set(s.count, 100000).size() == 2), "Two numbers are two.")
  // A filtered set's size stays a named gap: its members are a condition, with no size of their own.
  val filtered_is_named: bool = rule(every(tray_record_rows, s => s.tags.filter(tag => tag == "first").size() >= 0), "A filtered size is never below none.")
  // temper:generated begin
  // temper:generated end
}

module trays {
  import temper.* from "./temper"
  import tray_record as tray_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Tray", moves: ["open", "tag", "untag", "merge", "trim", "sift"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
