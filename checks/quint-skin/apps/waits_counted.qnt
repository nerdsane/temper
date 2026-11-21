// A wait counted from other waits, written for checks/49-quint-walks-the-step: real Quint through the one loader and the
// step. A snooze holds a wait in milliseconds and a step it changes by. Growing adds the step to the wait; easing takes it
// off while the wait is longer than the step, and otherwise keeps the wait. So the step reckons a sum and a difference
// of two durations, and a choice between computed durations, as Quint does.
module snooze_record {
  import temper.* from "./temper"

  type SnoozeId = Id
  type SnoozeStatus = Snoozing | Done
  type Row = { status: SnoozeStatus, wait: Millis, step: Millis, later: Millis, grown: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Snooze", status: "status" }
  pure val moves: List[MoveDecl[SnoozeStatus]] = [
    { name: "set", from: FirstMove },
    { name: "grow", from: Statuses([Snoozing]) },
    { name: "ease", from: Statuses([Snoozing]) },
    { name: "finish", from: Statuses([Snoozing]) },
  ]

  pure def set_guard(i: NoInput, c: Ctx): bool = true
  pure def set_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Snoozing, wait: minutes(1), step: seconds(40), later: minutes(1) + seconds(40), grown: 0 },
    follow: [],
  }
  pure def grow_guard(t: Row, i: NoInput, c: Ctx): bool = require(t.grown < 3, "A snooze grows three times at most.")
  pure def grow_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, wait: t.wait + t.step, later: t.wait + t.step + t.step, grown: t.grown + 1 },
    follow: [],
  }
  pure def ease_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def ease_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, wait: if (t.wait > t.step) t.wait - t.step else t.wait, later: t.wait },
    follow: [],
  }
  pure def finish_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def finish_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Done }, follow: [] }
  // temper:generated begin
  type Do =
    | DoSet(NoInput)
    | DoGrow(NoInput)
    | DoEase(NoInput)
    | DoFinish(NoInput)
  var snooze_record_rows: SnoozeId -> Row
  var snooze_record_out: List[Follow[Do, Msg, Ask]]
  action snooze_record_init: bool = all {
    snooze_record_rows' = Map(),
    snooze_record_out' = [],
  }
  action snooze_record_keep: bool = all {
    snooze_record_rows' = snooze_record_rows,
    snooze_record_out' = [],
  }
  action do_set(id: SnoozeId, i: NoInput, c: Ctx): bool = {
    all {
      not(snooze_record_rows.keys().contains(id)),
      set_guard(i, c),
      snooze_record_rows' = snooze_record_rows.put(id, set_apply(i, c).next),
      snooze_record_out' = set_apply(i, c).follow,
    }
  }
  action do_grow(id: SnoozeId, i: NoInput, c: Ctx): bool = {
    all {
      snooze_record_rows.keys().contains(id),
      Set(Snoozing).contains(snooze_record_rows.get(id).status),
      grow_guard(snooze_record_rows.get(id), i, c),
      snooze_record_rows' = snooze_record_rows.put(id, grow_apply(snooze_record_rows.get(id), i, c).next),
      snooze_record_out' = grow_apply(snooze_record_rows.get(id), i, c).follow,
    }
  }
  action do_ease(id: SnoozeId, i: NoInput, c: Ctx): bool = {
    all {
      snooze_record_rows.keys().contains(id),
      Set(Snoozing).contains(snooze_record_rows.get(id).status),
      ease_guard(snooze_record_rows.get(id), i, c),
      snooze_record_rows' = snooze_record_rows.put(id, ease_apply(snooze_record_rows.get(id), i, c).next),
      snooze_record_out' = ease_apply(snooze_record_rows.get(id), i, c).follow,
    }
  }
  action do_finish(id: SnoozeId, i: NoInput, c: Ctx): bool = {
    all {
      snooze_record_rows.keys().contains(id),
      Set(Snoozing).contains(snooze_record_rows.get(id).status),
      finish_guard(snooze_record_rows.get(id), i, c),
      snooze_record_rows' = snooze_record_rows.put(id, finish_apply(snooze_record_rows.get(id), i, c).next),
      snooze_record_out' = finish_apply(snooze_record_rows.get(id), i, c).follow,
    }
  }
  action snooze_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { do_set(id, Nothing, c) },
      { do_grow(id, Nothing, c) },
      { do_ease(id, Nothing, c) },
      { do_finish(id, Nothing, c) },
    }
  }
  // temper:generated end
}

module waits_counted {
  import temper.* from "./temper"
  import snooze_record as snooze_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Snooze", moves: ["set", "grow", "ease", "finish"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Snooze", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  var now: Time
  action init: bool = all {
    now' = wrapper_start,
    snooze_record::snooze_record_init,
  }
  action step: bool = {
    nondet principal = oneOf(wrapper_people)
    val c: Ctx = { now: now, principal: principal, cause: ByRequest }
    all {
      now' = after(now, seconds(1)),
      any {
        all {
          snooze_record::snooze_record_step(c),
        },
      },
    }
  }
  // temper:generated end
}
