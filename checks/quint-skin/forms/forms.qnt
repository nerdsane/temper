// One small app whose guards and applies use what the whole-form fixture does not: a block of `and` and `or`, a
// definition in front of a value, a map's `put` and `setBy`, a record's `field`, and an `if` over two next
// records. `checks/49-quint-forms` runs each through the real step, and Quint reads this file too.
module thing_record {
  import temper.* from "./temper"

  type ThingId = Id
  type Status = On | Off
  type Row = { status: Status, count: int, tally: str -> int, note: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type OpenIn = { note: str }
  type SetIn = { key: str, n: int }

  pure val record: RecordDecl = { name: "Thing", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "set_one", from: Statuses([On]) },
    { name: "add_one", from: Statuses([On]) },
    { name: "either", from: Statuses([On]) },
  ]

  pure def open_guard(i: OpenIn, c: Ctx): bool = true
  pure def open_apply(i: OpenIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: On, count: 0, tally: Map(), note: i.note },
    follow: [],
  }

  pure def set_one_guard(t: Row, i: SetIn, c: Ctx): bool =
    require(and { i.n >= 0, or { i.n < 100, i.key == "big" } }, "A number is above zero, and small unless it says big.")
  pure def set_one_apply(t: Row, i: SetIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      ...t,
      tally: t.tally.put(i.key, i.n),
      count: { val twice = i.n + i.n  twice + t.count },
    },
    follow: [],
  }

  pure def add_one_guard(t: Row, i: SetIn, c: Ctx): bool = require(t.tally.keys().contains(i.key), "It is there to add to.")
  pure def add_one_apply(t: Row, i: SetIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      ...t,
      tally: t.tally.setBy(i.key, old => old + i.n),
      count: t.field("count") + 1,
    },
    follow: [],
  }

  pure def either_guard(t: Row, i: SetIn, c: Ctx): bool = true
  pure def either_apply(t: Row, i: SetIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: if (i.n > 5) { ...t, count: i.n } else { ...t, note: i.key },
    follow: [],
  }
  // temper:generated begin
  type Do =
    | DoOpen(OpenIn)
    | DoSet_one(SetIn)
    | DoAdd_one(SetIn)
    | DoEither(SetIn)
  var thing_record_rows: ThingId -> Row
  var thing_record_out: List[Follow[Do, Msg, Ask]]
  action thing_record_init: bool = all {
    thing_record_rows' = Map(),
    thing_record_out' = [],
  }
  action thing_record_keep: bool = all {
    thing_record_rows' = thing_record_rows,
    thing_record_out' = [],
  }
  action do_open(id: ThingId, i: OpenIn, c: Ctx): bool = {
    all {
      not(thing_record_rows.keys().contains(id)),
      open_guard(i, c),
      thing_record_rows' = thing_record_rows.put(id, open_apply(i, c).next),
      thing_record_out' = open_apply(i, c).follow,
    }
  }
  action do_set_one(id: ThingId, i: SetIn, c: Ctx): bool = {
    all {
      thing_record_rows.keys().contains(id),
      Set(On).contains(thing_record_rows.get(id).status),
      set_one_guard(thing_record_rows.get(id), i, c),
      thing_record_rows' = thing_record_rows.put(id, set_one_apply(thing_record_rows.get(id), i, c).next),
      thing_record_out' = set_one_apply(thing_record_rows.get(id), i, c).follow,
    }
  }
  action do_add_one(id: ThingId, i: SetIn, c: Ctx): bool = {
    all {
      thing_record_rows.keys().contains(id),
      Set(On).contains(thing_record_rows.get(id).status),
      add_one_guard(thing_record_rows.get(id), i, c),
      thing_record_rows' = thing_record_rows.put(id, add_one_apply(thing_record_rows.get(id), i, c).next),
      thing_record_out' = add_one_apply(thing_record_rows.get(id), i, c).follow,
    }
  }
  action do_either(id: ThingId, i: SetIn, c: Ctx): bool = {
    all {
      thing_record_rows.keys().contains(id),
      Set(On).contains(thing_record_rows.get(id).status),
      either_guard(thing_record_rows.get(id), i, c),
      thing_record_rows' = thing_record_rows.put(id, either_apply(thing_record_rows.get(id), i, c).next),
      thing_record_out' = either_apply(thing_record_rows.get(id), i, c).follow,
    }
  }
  action thing_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_note = oneOf(Set("a", "b")) do_open(id, { note: k_note, }, c) },
      { nondet k_key = oneOf(Set("a", "b")) nondet k_n = oneOf(Set(0, 1, 2)) do_set_one(id, { key: k_key, n: k_n, }, c) },
      { nondet k_key = oneOf(Set("a", "b")) nondet k_n = oneOf(Set(0, 1, 2)) do_add_one(id, { key: k_key, n: k_n, }, c) },
      { nondet k_key = oneOf(Set("a", "b")) nondet k_n = oneOf(Set(0, 1, 2)) do_either(id, { key: k_key, n: k_n, }, c) },
    }
  }
  // temper:generated end
}

module forms {
  import temper.* from "./temper"
  import thing_record as thing_record

  pure val groups: List[str] = ["staff"]
  // temper:generated begin
  var now: Time
  action init: bool = all {
    now' = wrapper_start,
    thing_record::thing_record_init,
  }
  action step: bool = {
    nondet principal = oneOf(wrapper_people)
    val c: Ctx = { now: now, principal: principal, cause: ByRequest }
    all {
      now' = after(now, seconds(1)),
      any {
        all {
          thing_record::thing_record_step(c),
        },
      },
    }
  }
  // temper:generated end
}
