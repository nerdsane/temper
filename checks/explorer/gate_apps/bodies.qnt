// Conditions said inside a body over a set's items, for checks/explorer. A map read in a body stops the step on an
// item the map holds no key for. A filter and a mapBy run their body on every item, so their move goes through only if
// no item stops it; an exists stops at the first item that holds, so its move goes through only if no item stops it,
// or one that holds doesn't. Rules true only because of those conditions are proven; rules false only past the
// search's depth, which a condition said of every item an exists never ran on would prove, are not.
module shelf_record {
  import temper.* from "./temper"

  type ShelfId = Id
  type Status = Open | Shut
  type Row = {
    status: Status,
    n: int,
    keys: Set[int],
    m: int -> int,
    out: int -> int,
    kept: Set[int],
    copied: bool,
    checked: bool,
  }
  type Msg = NoMsgs
  type Ask = NoAsks
  type KeyIn = { key: int }

  pure val record: RecordDecl = { name: "Shelf", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "bump", from: Statuses([Open]) },
    { name: "add_key", from: Statuses([Open]) },
    { name: "keep", from: Statuses([Open]) },
    { name: "copy", from: Statuses([Open]) },
    { name: "check", from: Statuses([Open]) },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      status: Open,
      n: 0,
      keys: Set(1),
      m: Map(1 -> 5, 2 -> 6),
      out: Map(),
      kept: Set(),
      copied: false,
      checked: false,
    },
    follow: [],
  }
  pure def bump_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def bump_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, n: t.n + 1 }, follow: [] }
  pure def add_key_guard(t: Row, i: KeyIn, c: Ctx): bool = true
  pure def add_key_apply(t: Row, i: KeyIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, keys: t.keys.union(Set(i.key)), copied: false, checked: false },
    follow: [],
  }
  // A filter whose body reads the map at each key: it stops on a key the map doesn't hold.
  pure def keep_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def keep_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, kept: t.keys.filter(k => t.m.get(k) > 5) },
    follow: [],
  }
  // A mapBy whose body reads the map at each key, far on: it stops on a key the map doesn't hold.
  pure def copy_guard(t: Row, i: NoInput, c: Ctx): bool = require(t.n > 99999, "Far on.")
  pure def copy_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, out: t.keys.mapBy(k => t.m.get(k)), copied: true },
    follow: [],
  }
  // An exists whose body reads the map at each key, far on: it stops at the first key whose value is above none, and
  // on a key the map doesn't hold before it.
  pure def check_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(t.n > 99999 and t.keys.exists(k => t.m.get(k) > 0), "Far on, and some key's value is above none.")
  pure def check_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, checked: true }, follow: [] }

  // True, by induction over every move: a key kept was one the map held when the filter read it, and the map stays.
  val kept_are_in_m: bool = rule(every(shelf_record_rows, s => s.kept.forall(k => s.m.keys().contains(k))), "Every kept key is in the map.")
  // True, by induction over every move: a copy goes through only where the map holds every key.
  val copied_keys_are_in_m: bool = rule(every(shelf_record_rows, s => s.copied implies s.keys.forall(k => s.m.keys().contains(k))), "A copied shelf's keys are all in the map.")
  // False, and only past the search's depth, where the keys are 1 and 2: a copy said to hold of no shelf would prove it.
  val copies_hold_one_key: bool = rule(every(shelf_record_rows, s => s.copied implies s.keys.size() <= 1), "A copied shelf has one key at most.")
  // False, and only past the search's depth, where the map holds 1 and 2: a copy said to need the map to hold every
  // number, not just every key, would prove it.
  val copied_m_holds_seven: bool = rule(every(shelf_record_rows, s => s.copied implies s.m.keys().contains(7)), "A copied shelf's map holds 7.")
  // True, by induction over every move: a check goes through only where the map holds some key.
  val checked_has_a_key_in_m: bool = rule(every(shelf_record_rows, s => s.checked implies s.keys.exists(k => s.m.keys().contains(k))), "A checked shelf has a key in the map.")
  // False, and only past the search's depth, where the keys are 1 and 3: the exists stops at 1 and never reads 3, so a
  // condition said of every key would prove it.
  val checked_keys_are_in_m: bool = rule(every(shelf_record_rows, s => s.checked implies s.keys.forall(k => s.m.keys().contains(k))), "A checked shelf's keys are all in the map.")
  // temper:generated begin
  // temper:generated end
}

module bodies {
  import temper.* from "./temper"
  import shelf_record as shelf_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Shelf", moves: ["open", "bump", "add_key", "keep", "copy", "check"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
