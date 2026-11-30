// One small app that works out each of the library's closed operators, on values picked so that no other operator gives
// the same answer. An operator with a sign is written both ways, since the skin reads a call and a sign apart.
// `checks/49-quint-forms` runs these moves through the real loader and the real step and holds each field to the answer
// worked out by hand there, and `checks/49-one-meaning` runs them on Quint's own simulator against the step. What Quint
// only stands in for, such as `digest`, is in `stamp`, whose fields that comparison leaves out where they differ.
module sums_record {
  import temper.* from "./temper"

  type SumsId = Id
  type Status = | Worked
  type Choice = First | Second(int)
  type Row = {
    status: Status,
    and_call: List[bool],
    and_sign: List[bool],
    and_block: List[bool],
    or_call: List[bool],
    or_sign: List[bool],
    or_block: List[bool],
    not_is: List[bool],
    implies_call: List[bool],
    implies_sign: List[bool],
    iff_call: List[bool],
    iff_sign: List[bool],
    eq_call: List[bool],
    eq_sign: List[bool],
    neq_call: List[bool],
    neq_sign: List[bool],
    if_is: List[int],
    match_is: List[int],
    iadd_call: int,
    iadd_sign: int,
    isub_call: int,
    isub_sign: int,
    imul_call: int,
    imul_sign: int,
    idiv_call: int,
    idiv_sign: int,
    imod_call: int,
    imod_sign: int,
    iuminus_call: int,
    iuminus_sign: int,
    ilt_call: List[bool],
    ilt_sign: List[bool],
    ilte_call: List[bool],
    ilte_sign: List[bool],
    igt_call: List[bool],
    igt_sign: List[bool],
    igte_call: List[bool],
    igte_sign: List[bool],
    make_set: Set[int],
    contains_is: List[bool],
    in_is: List[bool],
    union_is: Set[int],
    intersect_is: Set[int],
    exclude_is: Set[int],
    subseteq_is: List[bool],
    size_is: int,
    filter_is: Set[int],
    map_is: Set[int],
    forall_is: List[bool],
    exists_is: List[bool],
    fold_is: int,
    make_list: List[int],
    nth_is: int,
    index_is: int,
    append_is: List[int],
    concat_is: List[int],
    head_is: int,
    tail_is: List[int],
    length_is: int,
    select_is: List[int],
    foldl_is: int,
    make_map: str -> int,
    keys_is: Set[str],
    get_is: int,
    put_is: str -> int,
    set_is: str -> int,
    set_by_is: str -> int,
    map_by_is: int -> int,
    after_is: Time,
    between_is: Millis,
    milliseconds_is: Millis,
    seconds_is: Millis,
    minutes_is: Millis,
    hours_is: Millis,
    whole_days_is: Millis,
    owner: User,
    acting: User,
    callers: List[bool],
    causes: List[bool],
    kind_is: bool,
    said: str,
    mark: str,
    born: Time,
    moved: Time,
    kid: SumsId,
    field_is: int,
    with_is: int,
  }
  type Msg = NoMsgs
  type Ask = NoAsks
  type WorkIn = { whom: SumsId }

  pure val record: RecordDecl = { name: "Sums", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "work_out", from: FirstMove },
    { name: "ask", from: Statuses([Worked]) },
    { name: "stamp", from: Statuses([Worked]) },
  ]

  pure def picked(x: Choice): int = match x {
    | First => 1
    | Second(n) => n + 1
  }

  pure def work_out_guard(i: WorkIn, c: Ctx): bool = require(is_person(c) or is_agent(c), "A person or an agent works it out.")
  pure def work_out_apply(i: WorkIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      status: Worked,
      and_call: [and(true, true), and(true, false), and(false, true), and(false, false)],
      and_sign: [true and true, true and false, false and true, false and false],
      and_block: [and { true, true }, and { true, false }],
      or_call: [or(true, true), or(true, false), or(false, true), or(false, false)],
      or_sign: [true or true, true or false, false or true, false or false],
      or_block: [or { false, true }, or { false, false }],
      not_is: [not(true), not(false)],
      implies_call: [implies(true, true), implies(true, false), implies(false, true), implies(false, false)],
      implies_sign: [true implies true, true implies false, false implies true, false implies false],
      iff_call: [iff(true, true), iff(true, false), iff(false, true), iff(false, false)],
      iff_sign: [true iff true, true iff false, false iff true, false iff false],
      eq_call: [eq(1, 1), eq(1, 2)],
      eq_sign: [1 == 1, 1 == 2],
      neq_call: [neq(1, 1), neq(1, 2)],
      neq_sign: [1 != 1, 1 != 2],
      if_is: [if (true) 1 else 2, if (false) 1 else 2],
      match_is: [picked(First), picked(Second(4))],
      iadd_call: iadd(7, 2),
      iadd_sign: 7 + 2,
      isub_call: isub(7, 2),
      isub_sign: 7 - 2,
      imul_call: imul(7, 2),
      imul_sign: 7 * 2,
      idiv_call: idiv(7, 2),
      idiv_sign: 7 / 2,
      imod_call: imod(7, 2),
      imod_sign: 7 % 2,
      iuminus_call: iuminus(7),
      iuminus_sign: -7,
      ilt_call: [ilt(1, 2), ilt(2, 2), ilt(3, 2)],
      ilt_sign: [1 < 2, 2 < 2, 3 < 2],
      ilte_call: [ilte(1, 2), ilte(2, 2), ilte(3, 2)],
      ilte_sign: [1 <= 2, 2 <= 2, 3 <= 2],
      igt_call: [igt(1, 2), igt(2, 2), igt(3, 2)],
      igt_sign: [1 > 2, 2 > 2, 3 > 2],
      igte_call: [igte(1, 2), igte(2, 2), igte(3, 2)],
      igte_sign: [1 >= 2, 2 >= 2, 3 >= 2],
      make_set: Set(1, 2),
      contains_is: [Set(1, 2, 3).contains(1), Set(1, 2, 3).contains(9)],
      in_is: [in(1, Set(1, 2, 3)), in(9, Set(1, 2, 3))],
      union_is: Set(1, 2, 3).union(Set(2, 3, 4)),
      intersect_is: Set(1, 2, 3).intersect(Set(2, 3, 4)),
      exclude_is: Set(1, 2, 3).exclude(Set(2, 3, 4)),
      subseteq_is: [Set(2).subseteq(Set(1, 2)), Set(1, 2).subseteq(Set(2))],
      size_is: Set(1, 2, 3).size(),
      filter_is: Set(1, 2, 3).filter(n => n > 1),
      map_is: Set(1, 2, 3).map(n => n * 10),
      forall_is: [Set(1, 2, 3).forall(n => n > 0), Set(1, 2, 3).forall(n => n > 1)],
      exists_is: [Set(1, 2, 3).exists(n => n > 2), Set(1, 2, 3).exists(n => n > 3)],
      fold_is: Set(1, 2, 3).fold(0, (sum, n) => sum + n),
      make_list: List(5, 6),
      nth_is: [5, 6, 7].nth(1),
      index_is: [5, 6, 7][1],
      append_is: [5, 6].append(7),
      concat_is: [5].concat([6, 7]),
      head_is: [5, 6, 7].head(),
      tail_is: [5, 6, 7].tail(),
      length_is: [5, 6, 7].length(),
      select_is: [5, 6, 7].select(n => n > 5),
      foldl_is: [5, 6, 7].foldl(0, (sum, n) => sum * 10 + n),
      make_map: Map("a" -> 1),
      keys_is: Map("a" -> 1, "b" -> 2).keys(),
      get_is: Map("a" -> 1, "b" -> 2).get("b"),
      put_is: Map("a" -> 1, "b" -> 2).put("c", 3),
      set_is: Map("a" -> 1, "b" -> 2).set("a", 9),
      set_by_is: Map("a" -> 1, "b" -> 2).setBy("a", old => old + 10),
      map_by_is: Set(1, 2).mapBy(n => n * 2),
      after_is: after(c.now, seconds(2)),
      between_is: between(c.now, after(c.now, minutes(1))),
      milliseconds_is: milliseconds(5),
      seconds_is: seconds(2),
      minutes_is: minutes(2),
      hours_is: hours(2),
      whole_days_is: whole_days(2),
      owner: person_of(c.principal),
      acting: acting_for(c),
      callers: [],
      causes: [],
      kind_is: false,
      said: "",
      mark: "",
      born: c.now,
      moved: c.now,
      kid: i.whom,
      field_is: 0,
      with_is: 0,
    },
    follow: [],
  }

  pure def ask_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def ask_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      ...t,
      callers: [is_person(c), is_agent(c), is_app(c), is_platform(c), is_anonymous(c)],
      causes: [by_request(c), by_timer(c), by_intent(c), by_message(c), by_module_answer(c), by_effect_answer(c)],
      kind_is: agent_kind_is(c, "helper"),
    },
    follow: [],
  }

  pure def stamp_guard(t: Row, i: WorkIn, c: Ctx): bool = true
  pure def stamp_apply(t: Row, i: WorkIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      ...t,
      said: format("{} and {}", [as_text(t.iadd_call), "b"]),
      mark: digest("abc"),
      born: created_at(t),
      moved: updated_at(t),
      kid: child_id(i.whom, "x"),
      field_is: t.field("iadd_call") + 1,
      with_is: t.with("with_is", 3).with_is,
    },
    follow: [],
  }

  val sums_are_not_below_zero: bool = rule(every(sums_record_rows, s => s.iadd_call >= 0), "A sum is never below zero.")
  pure def sums_stay(before: Row, after_move: Row): bool = step_rule(after_move.iadd_call == before.iadd_call, "A sum stays what it was.")
  // temper:generated begin
  type Do =
    | DoWork_out(WorkIn)
    | DoAsk(NoInput)
    | DoStamp(WorkIn)
  var sums_record_rows: SumsId -> Row
  var sums_record_out: List[Follow[Do, Msg, Ask]]
  action sums_record_init: bool = all {
    sums_record_rows' = Map(),
    sums_record_out' = [],
  }
  action sums_record_keep: bool = all {
    sums_record_rows' = sums_record_rows,
    sums_record_out' = [],
  }
  action do_work_out(id: SumsId, i: WorkIn, c: Ctx): bool = {
    all {
      not(sums_record_rows.keys().contains(id)),
      work_out_guard(i, c),
      sums_record_rows' = sums_record_rows.put(id, work_out_apply(i, c).next),
      sums_record_out' = work_out_apply(i, c).follow,
    }
  }
  action do_ask(id: SumsId, i: NoInput, c: Ctx): bool = {
    all {
      sums_record_rows.keys().contains(id),
      Set(Worked).contains(sums_record_rows.get(id).status),
      ask_guard(sums_record_rows.get(id), i, c),
      sums_record_rows' = sums_record_rows.put(id, ask_apply(sums_record_rows.get(id), i, c).next),
      sums_record_out' = ask_apply(sums_record_rows.get(id), i, c).follow,
    }
  }
  action do_stamp(id: SumsId, i: WorkIn, c: Ctx): bool = {
    all {
      sums_record_rows.keys().contains(id),
      Set(Worked).contains(sums_record_rows.get(id).status),
      stamp_guard(sums_record_rows.get(id), i, c),
      sums_record_rows' = sums_record_rows.put(id, stamp_apply(sums_record_rows.get(id), i, c).next),
      sums_record_out' = stamp_apply(sums_record_rows.get(id), i, c).follow,
    }
  }
  action sums_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_whom = oneOf(wrapper_ids) do_work_out(id, { whom: k_whom, }, c) },
      { do_ask(id, Nothing, c) },
      { nondet k_whom = oneOf(wrapper_ids) do_stamp(id, { whom: k_whom, }, c) },
    }
  }
  // temper:generated end
}

module operators {
  import temper.* from "./temper"
  import sums_record as sums_record

  pure val agent_kinds: List[str] = ["helper"]

  val sums_by_a_fact: bool = rule_proved(
    sums_record::sums_record_rows.keys().size() >= 0,
    "There are never fewer than no sums, by a helper fact.",
    [
      HelperFact({ name: "every_sum", holds: every(sums_record::sums_record_rows, s => s.iadd_call >= 0) }),
      ProofStep({ claim: every(sums_record::sums_record_rows, s => s.iadd_call >= 0), cites: ["every_sum"] }),
    ],
  )
  val worked_stays: bool = leads_to(
    every(sums_record::sums_record_rows, s => s.status == sums_record::Worked),
    every(sums_record::sums_record_rows, s => s.status == sums_record::Worked),
    "A worked sum stays worked.",
  )
  val worked_stays_by: bool = leads_to_by(
    every(sums_record::sums_record_rows, s => s.status == sums_record::Worked),
    every(sums_record::sums_record_rows, s => s.status == sums_record::Worked),
    [every(sums_record::sums_record_rows, s => s.iadd_call >= 0)],
    "A worked sum stays worked, through its own sums.",
  )
  val worked_each_stays: bool = each_leads_to(
    sums_record::sums_record_rows,
    s => s.status == sums_record::Worked,
    s => s.status == sums_record::Worked,
    "Each worked sum stays worked.",
  )
  val worked_each_stays_by: bool = each_leads_to_by(
    sums_record::sums_record_rows,
    s => s.status == sums_record::Worked,
    s => s.status == sums_record::Worked,
    s => [s.iadd_call >= 0],
    "Each worked sum stays worked, through its own sums.",
  )
  val nobody_unknown_works: bool = policy_rule(CallerAnonymous, MovesOf({ record: "Sums", moves: ["work_out"] }), Forbid, "Nobody unknown works a sum out.")
  // temper:generated begin
  var now: Time
  action init: bool = all {
    now' = wrapper_start,
    sums_record::sums_record_init,
  }
  action step: bool = {
    nondet principal = oneOf(wrapper_people_of(Set("helper")))
    val c: Ctx = { now: now, principal: principal, cause: ByRequest }
    all {
      now' = after(now, seconds(1)),
      any {
        all {
          sums_record::sums_record_step(c),
        },
      },
    }
  }
  // temper:generated end
}
