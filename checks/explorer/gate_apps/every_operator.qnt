// An app whose one action reads each of the library's closed operators, written for checks/82-proof-budget: the step runs over
// solver terms on every one of them, and what the proof language has no form for stays unknown, which only loses a proof.
module gauge_record {
  import temper.* from "./temper"

  type GaugeId = Id
  type Status = Idle | Reading
  type Part = Whole | Piece(int)
  type Row = {
    status: Status,
    level: int,
    note: str,
    since: Time,
    span: Millis,
    tags: Set[str],
    marks: List[str],
    counts: str -> int,
    part: Part,
    owner: User,
  }
  type Msg = NoMsgs
  type Ask = NoAsks
  type ReadIn = { amount: int, label: str, chosen: Opt[int] }

  pure val record: RecordDecl = { name: "Gauge", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "set_up", from: FirstMove },
    { name: "read_it", from: Statuses([Idle]) },
  ]
  pure val timers: List[TimerDecl] = [
    { name: "nightly", fires: "read_it", when: CronAt({ schedule: "0 0 * * *", zone: "UTC" }) },
  ]

  pure def set_up_guard(i: NoInput, c: Ctx): bool = true
  pure def set_up_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      status: Idle,
      level: 0,
      note: "",
      since: c.now,
      span: seconds(1),
      tags: Set(),
      marks: [],
      counts: Map(),
      part: Whole,
      owner: person_of(c.principal),
    },
    follow: [],
  }
  pure def read_it_guard(t: Row, i: ReadIn, c: Ctx): bool = and {
    require(i.amount * 2 >= i.amount / 2 + i.amount % 2, "It adds up."),
    require(-i.amount <= t.level or not(is_some(i.chosen)), "It is near."),
    require(t.tags.union(Set("a")).intersect(Set("a", "b")).exclude(Set("b")).size() <= 2, "Few tags."),
    require(Set("a").subseteq(t.tags) or t.tags.contains(i.label) or i.label.in(t.tags), "A known tag."),
    require(t.marks.length() >= 0, "It has marks."),
    require(t.marks.length() == 0 or t.marks.head() != "" or t.marks.tail() == t.marks, "Marks hold."),
    require(t.marks.length() == 0 or t.marks.nth(0) != "", "A mark is there."),
    require(t.counts.keys().contains(i.label) implies t.counts.get(i.label) >= 0, "A count is there."),
    require(t.tags.forall(tag => tag != "") or t.tags.exists(tag => tag == "a"), "Tags hold."),
    require(t.tags.filter(tag => tag == "a").map(tag => tag).size() <= t.tags.fold(1, (sum, tag) => sum + 1), "It folds."),
    require(t.marks.select(mark => mark == i.label).foldl(0, (sum, mark) => sum + 1) >= 0, "It folds again."),
    require(after(c.now, between(t.since, c.now)) >= t.since, "Time holds."),
    require(created_at(t) <= updated_at(t) or utc_year(c.now) >= utc_month(c.now), "Stamps hold."),
    require(utc_day(c.now) + utc_hour(c.now) + utc_minute(c.now) + utc_second(c.now) + utc_weekday(c.now) >= 0, "A date holds."),
    require(digest(i.label) != format("{} {}", [as_text(i.amount), as_text(t.owner)]), "A digest differs."),
    require(cron_next("nightly", c.now) >= c.now, "A next time comes."),
    require(acting_for(c) == t.owner or is_person(c) or is_agent(c) or is_app(c) or is_platform(c) or is_anonymous(c), "A caller."),
    require(by_request(c) or by_timer(c) or by_intent(c) or by_message(c) or by_module_answer(c) or by_effect_answer(c), "A cause."),
    require(match t.part { | Piece(held) => held >= 0 | Whole => true }, "A part holds."),
    require(if (t.level >= 0) iff(t.level >= 0, true) else t.level != 0, "A level."),
  }
  pure def read_it_apply(t: Row, i: ReadIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      ...t,
      status: Reading,
      level: minus_stop_at_zero(t.level + i.amount, 1),
      span: t.span,
      marks: t.marks.append(i.label).concat([i.label]),
      tags: Set(i.label),
      counts: t.counts.put(i.label, 1).set(i.label, 2).setBy(i.label, old => old + 1),
      part: Piece(i.amount),
      note: format("{}", [as_text(i.amount)]),
      since: after(after(after(after(c.now, milliseconds(1)), minutes(1)), hours(1)), whole_days(1)),
    },
    follow: [],
  }
  val level_is_kept: bool = rule(every(gauge_record_rows, gauge => gauge.level >= 0), "A level is never below zero.")
  val note_is_read: bool = rule(every(gauge_record_rows, gauge => gauge.marks.foldl(0, (sum, mark) => sum + 1) >= 0), "Marks are never below none.")
  // temper:generated begin
  // temper:generated end
}

module gauges {
  import temper.* from "./temper"
  import gauge_record as gauge_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Gauge", moves: ["set_up", "read_it"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
