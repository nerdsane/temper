//! The fixture app of S-VERIFY-05, in Quint. The scenarios binary compiles only Rust and reads no file when it runs, so
//! the app stands here as text: this is its one copy, and the checks' Quint check takes what is between the quotes.
pub const SPEC: &str = r#"// The small fixture of S-VERIFY-05: a counter guarded at both bounds, a boolean, an ordered list, a status and a reset.
// `fixture_key.rs` beside it says by hand what a fixed list of requests must come to, an undeclared action among them.
module counter_record {
  import temper.* from "./temper"

  type CounterId = Id
  type Phase = Open | Closed
  type Row = { phase: Phase, count: int, flag: bool, items: List[int] }
  type Msg = NoMsgs
  type Ask = NoAsks
  type CreateIn = { start: int }
  type ByIn = { by: int }
  type PushIn = { item: int }

  pure val record: RecordDecl = { name: "Counter", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "create", from: FirstMove },
    { name: "increment", from: Statuses([Open]) },
    { name: "decrement", from: Statuses([Open]) },
    { name: "toggle", from: Statuses([Open]) },
    { name: "push", from: Statuses([Open]) },
    { name: "close", from: Statuses([Open]) },
    { name: "reset", from: Statuses([Closed]) },
  ]
  pure val initial: { flag: bool, items: List[int] } = { flag: false, items: [] }
  pure val LOWEST: int = -2
  pure val HIGHEST: int = 3

  pure def create_guard(i: CreateIn, c: Ctx): bool = and {
    require(i.start >= LOWEST, "A counter starts at its lower bound or above."),
    require(i.start <= HIGHEST, "A counter starts at its upper bound or below."),
  }
  pure def create_apply(i: CreateIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Open, count: i.start, flag: false, items: [] },
    follow: [],
  }
  pure def increment_guard(t: Row, i: ByIn, c: Ctx): bool = and {
    require(i.by > 0, "An increment adds something."),
    require(t.count + i.by <= HIGHEST, "A counter stays at its upper bound or below."),
  }
  pure def increment_apply(t: Row, i: ByIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, count: t.count + i.by }, follow: [] }
  pure def decrement_guard(t: Row, i: ByIn, c: Ctx): bool = and {
    require(i.by > 0, "A decrement takes something away."),
    require(t.count - i.by >= LOWEST, "A counter stays at its lower bound or above."),
  }
  pure def decrement_apply(t: Row, i: ByIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, count: t.count - i.by }, follow: [] }
  pure def toggle_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def toggle_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, flag: not(t.flag) }, follow: [] }
  pure def push_guard(t: Row, i: PushIn, c: Ctx): bool = true
  pure def push_apply(t: Row, i: PushIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, items: t.items.append(i.item) }, follow: [] }
  pure def close_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Closed }, follow: [] }
  pure def reset_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def reset_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Open, count: 0, flag: false, items: [] },
    follow: [],
  }

  val items_stay_short: bool = rule(every(counter_record_rows, counter => counter.items.length() <= 2), "A counter holds two items at most.")
  // temper:generated begin
  type Do =
    | DoCreate(CreateIn)
    | DoIncrement(ByIn)
    | DoDecrement(ByIn)
    | DoToggle(NoInput)
    | DoPush(PushIn)
    | DoClose(NoInput)
    | DoReset(NoInput)
  var counter_record_rows: CounterId -> Row
  var counter_record_out: List[Follow[Do, Msg, Ask]]
  action counter_record_init: bool = all {
    counter_record_rows' = Map(),
    counter_record_out' = [],
  }
  action counter_record_keep: bool = all {
    counter_record_rows' = counter_record_rows,
    counter_record_out' = [],
  }
  action do_create(id: CounterId, i: CreateIn, c: Ctx): bool = {
    all {
      not(counter_record_rows.keys().contains(id)),
      create_guard(i, c),
      counter_record_rows' = counter_record_rows.put(id, create_apply(i, c).next),
      counter_record_out' = create_apply(i, c).follow,
    }
  }
  action do_increment(id: CounterId, i: ByIn, c: Ctx): bool = {
    all {
      counter_record_rows.keys().contains(id),
      Set(Open).contains(counter_record_rows.get(id).phase),
      increment_guard(counter_record_rows.get(id), i, c),
      counter_record_rows' = counter_record_rows.put(id, increment_apply(counter_record_rows.get(id), i, c).next),
      counter_record_out' = increment_apply(counter_record_rows.get(id), i, c).follow,
    }
  }
  action do_decrement(id: CounterId, i: ByIn, c: Ctx): bool = {
    all {
      counter_record_rows.keys().contains(id),
      Set(Open).contains(counter_record_rows.get(id).phase),
      decrement_guard(counter_record_rows.get(id), i, c),
      counter_record_rows' = counter_record_rows.put(id, decrement_apply(counter_record_rows.get(id), i, c).next),
      counter_record_out' = decrement_apply(counter_record_rows.get(id), i, c).follow,
    }
  }
  action do_toggle(id: CounterId, i: NoInput, c: Ctx): bool = {
    all {
      counter_record_rows.keys().contains(id),
      Set(Open).contains(counter_record_rows.get(id).phase),
      toggle_guard(counter_record_rows.get(id), i, c),
      counter_record_rows' = counter_record_rows.put(id, toggle_apply(counter_record_rows.get(id), i, c).next),
      counter_record_out' = toggle_apply(counter_record_rows.get(id), i, c).follow,
    }
  }
  action do_push(id: CounterId, i: PushIn, c: Ctx): bool = {
    all {
      counter_record_rows.keys().contains(id),
      Set(Open).contains(counter_record_rows.get(id).phase),
      push_guard(counter_record_rows.get(id), i, c),
      counter_record_rows' = counter_record_rows.put(id, push_apply(counter_record_rows.get(id), i, c).next),
      counter_record_out' = push_apply(counter_record_rows.get(id), i, c).follow,
    }
  }
  action do_close(id: CounterId, i: NoInput, c: Ctx): bool = {
    all {
      counter_record_rows.keys().contains(id),
      Set(Open).contains(counter_record_rows.get(id).phase),
      close_guard(counter_record_rows.get(id), i, c),
      counter_record_rows' = counter_record_rows.put(id, close_apply(counter_record_rows.get(id), i, c).next),
      counter_record_out' = close_apply(counter_record_rows.get(id), i, c).follow,
    }
  }
  action do_reset(id: CounterId, i: NoInput, c: Ctx): bool = {
    all {
      counter_record_rows.keys().contains(id),
      Set(Closed).contains(counter_record_rows.get(id).phase),
      reset_guard(counter_record_rows.get(id), i, c),
      counter_record_rows' = counter_record_rows.put(id, reset_apply(counter_record_rows.get(id), i, c).next),
      counter_record_out' = reset_apply(counter_record_rows.get(id), i, c).follow,
    }
  }
  action counter_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_start = oneOf(Set(0, 1, 2)) do_create(id, { start: k_start, }, c) },
      { nondet k_by = oneOf(Set(0, 1, 2)) do_increment(id, { by: k_by, }, c) },
      { nondet k_by = oneOf(Set(0, 1, 2)) do_decrement(id, { by: k_by, }, c) },
      { do_toggle(id, Nothing, c) },
      { nondet k_item = oneOf(Set(0, 1, 2)) do_push(id, { item: k_item, }, c) },
      { do_close(id, Nothing, c) },
      { do_reset(id, Nothing, c) },
    }
  }
  // temper:generated end
}

module fixture {
  import temper.* from "./temper"
  import counter_record as counter_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Counter", moves: ["create", "increment", "decrement", "toggle", "push", "close", "reset"] }), when: Always },
  ]
  // temper:generated begin
  var now: Time
  action init: bool = all {
    now' = wrapper_start,
    counter_record::counter_record_init,
  }
  action step: bool = {
    nondet principal = oneOf(wrapper_people)
    val c: Ctx = { now: now, principal: principal, cause: ByRequest }
    all {
      now' = after(now, seconds(1)),
      any {
        all {
          counter_record::counter_record_step(c),
        },
      },
    }
  }
  // temper:generated end
}
"#;
