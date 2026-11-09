//! Byte for byte the file scenarios/kernel/quint-apps/texts/parcels.qnt.

pub const TEXT: &str = r####"// A small carrier's parcels, written for scenarios/kernel/quint-apps: real Quint through the one loader, on the real machine, under
// faults. It says nothing true of any real carrier. Every move here is one the action table offers a workload: a parcel is booked,
// loaded on a van, which arms the timer of one delivery attempt, and is delivered or missed, until it is given back.
module label_record {
  import temper.* from "./temper"

  type LabelId = Id
  type LabelStatus = Printed | Scanned
  type Row = { status: LabelStatus, scans: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Label", status: "status" }
  pure val moves: List[MoveDecl[LabelStatus]] = [
    { name: "scan", from: Statuses([Printed, Scanned]) },
  ]
  pure val marks: List[Mark] = [ChildOf("Parcel")]

  pure def scan_guard(t: Row, i: NoInput, c: Ctx): bool = require(t.scans < 5, "A label is scanned five times at most.")
  pure def scan_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Scanned, scans: t.scans + 1 },
    follow: [],
  }
  // temper:generated begin
  type Do =
    | DoScan(NoInput)
  var label_record_rows: LabelId -> Row
  var label_record_out: List[Follow[Do, Msg, Ask]]
  action label_record_init: bool = all {
    label_record_rows' = Map(),
    label_record_out' = [],
  }
  action label_record_keep: bool = all {
    label_record_rows' = label_record_rows,
    label_record_out' = [],
  }
  action do_scan(id: LabelId, i: NoInput, c: Ctx): bool = {
    all {
      label_record_rows.keys().contains(id),
      Set(Printed, Scanned).contains(label_record_rows.get(id).status),
      scan_guard(label_record_rows.get(id), i, c),
      label_record_rows' = label_record_rows.put(id, scan_apply(label_record_rows.get(id), i, c).next),
      label_record_out' = scan_apply(label_record_rows.get(id), i, c).follow,
    }
  }
  action label_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { do_scan(id, Nothing, c) },
    }
  }
  // temper:generated end
}

module parcel_record {
  import temper.* from "./temper"
  import label_record as label_record

  type ParcelId = Id
  type ParcelStatus = Booked | OnVan | Delivered | GivenBack
  type Row = { status: ParcelStatus, weight: int, attempts: int, last_seen: Time, note: str, insured: bool }
  type Msg = NoMsgs
  type Ask = NoAsks
  type BookIn = { weight: int, note: str, insured: bool }
  type ReweighIn = { weight: int }
  type ReviseIn = { attempts: int }
  type LabelIn = { part: str }

  pure val record: RecordDecl = { name: "Parcel", status: "status" }
  pure val moves: List[MoveDecl[ParcelStatus]] = [
    { name: "book", from: FirstMove },
    { name: "reweigh", from: Statuses([Booked]) },
    { name: "revise", from: Statuses([Booked, OnVan]) },
    { name: "print_label", from: Statuses([Booked, OnVan]) },
    { name: "load", from: Statuses([Booked]) },
    { name: "deliver", from: Statuses([OnVan]) },
    { name: "attempt_missed", from: Statuses([OnVan]) },
    { name: "give_back", from: Statuses([OnVan]) },
    { name: "archive", from: Statuses([Delivered, GivenBack]) },
  ]
  pure val timers: List[TimerDecl] = [
    { name: "attempt", fires: "attempt_missed", when: WaitFor(seconds(40)) },
  ]

  pure def book_guard(i: BookIn, c: Ctx): bool = and {
    require(i.weight > 0, "A parcel weighs something."),
    require(i.note != "lost", "No parcel is booked as lost."),
    require(is_person(c) or is_agent(c), "A person books a parcel, in person or through an agent."),
  }
  pure def book_apply(i: BookIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Booked, weight: i.weight, attempts: 0, last_seen: c.now, note: i.note, insured: i.insured },
    follow: [],
  }
  /// The guard lets a weight of zero or less through, so what stops one is the rule.
  pure def reweigh_guard(v: View, i: ReweighIn, c: Ctx): bool = require(i.weight <= 1000, "A van carries up to a thousand.")
  pure def reweigh_apply(v: View, i: ReweighIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, weight: i.weight, last_seen: c.now } },
    follow: [],
  }
  /// The guard lets a count that falls through, so what stops one is the rule across moves.
  pure def revise_guard(v: View, i: ReviseIn, c: Ctx): bool = require(i.attempts <= 100, "A parcel has a hundred attempts at most.")
  pure def revise_apply(v: View, i: ReviseIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, attempts: i.attempts } },
    follow: [],
  }
  pure def print_label_guard(v: View, i: LabelIn, c: Ctx): bool = and {
    require(i.part != "", "A label has a part."),
    require(not(v.label_record_rows.keys().contains(child_id(v.id, i.part))), "It is a new label."),
  }
  pure def print_label_apply(v: View, i: LabelIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: {
      ...v,
      label_record_rows: v.label_record_rows.put(child_id(v.id, i.part), { status: label_record::Printed, scans: 0 }),
    },
    follow: [],
  }
  /// Loading a parcel arms its one delivery attempt.
  pure def load_guard(v: View, i: NoInput, c: Ctx): bool = require(v.self.weight <= 500 or v.self.insured, "A heavy parcel is insured.")
  pure def load_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, status: OnVan, last_seen: c.now } },
    follow: [ArmTimer({ timer: "attempt", input: DoAttempt_missed(Nothing) })],
  }
  /// Delivered in time, its attempt is over, and its archive is a later move on the same actor.
  pure def deliver_guard(v: View, i: NoInput, c: Ctx): bool = require(by_request(c), "A driver says a parcel is delivered.")
  pure def deliver_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, status: Delivered, last_seen: c.now } },
    follow: [CancelTimer("attempt"), Intent(DoArchive(Nothing))],
  }
  /// The attempt's time is up. A request can't say so. It counts, and arms the next attempt.
  pure def attempt_missed_guard(v: View, i: NoInput, c: Ctx): bool = require(by_timer(c), "Only the attempt's own time says it was missed.")
  pure def attempt_missed_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, attempts: v.self.attempts + 1, last_seen: c.now } },
    follow: [ArmTimer({ timer: "attempt", input: DoAttempt_missed(Nothing) })],
  }
  pure def give_back_guard(v: View, i: NoInput, c: Ctx): bool = require(v.self.attempts >= 1, "A parcel goes back after at least one attempt.")
  pure def give_back_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, status: GivenBack, last_seen: c.now } },
    follow: [CancelTimer("attempt"), Intent(DoArchive(Nothing))],
  }
  pure def archive_guard(v: View, i: NoInput, c: Ctx): bool = true
  pure def archive_apply(v: View, i: NoInput, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, self: { ...v.self, note: "archived" } },
    follow: [],
  }

  val weight_is_positive: bool = rule(every(parcel_record_rows, p => p.weight > 0), "A parcel weighs something.")
  pure def attempts_never_fall(before: Row, after_move: Row): bool = step_rule(after_move.attempts >= before.attempts, "A parcel's attempts never fall.")
  // temper:generated begin
  type Do =
    | DoBook(BookIn)
    | DoReweigh(ReweighIn)
    | DoRevise(ReviseIn)
    | DoPrint_label(LabelIn)
    | DoLoad(NoInput)
    | DoDeliver(NoInput)
    | DoAttempt_missed(NoInput)
    | DoGive_back(NoInput)
    | DoArchive(NoInput)
  type View = {
    id: ParcelId,
    self: Row,
    label_record_rows: label_record::LabelId -> label_record::Row,
  }
  var parcel_record_rows: ParcelId -> Row
  var parcel_record_out: List[Follow[Do, Msg, Ask]]
  action parcel_record_init: bool = all {
    parcel_record_rows' = Map(),
    parcel_record_out' = [],
  }
  action parcel_record_keep: bool = all {
    parcel_record_rows' = parcel_record_rows,
    parcel_record_out' = [],
  }
  action do_book(id: ParcelId, i: BookIn, c: Ctx): bool = {
    all {
      not(parcel_record_rows.keys().contains(id)),
      book_guard(i, c),
      parcel_record_rows' = parcel_record_rows.put(id, book_apply(i, c).next),
      parcel_record_out' = book_apply(i, c).follow,
      label_record::label_record_rows' = label_record::label_record_rows,
      label_record::label_record_out' = [],
    }
  }
  action do_reweigh(id: ParcelId, i: ReweighIn, c: Ctx): bool = {
    val v: View = {
      id: id,
      self: parcel_record_rows.get(id),
      label_record_rows: children_of(label_record::label_record_rows, id),
    }
    all {
      parcel_record_rows.keys().contains(id),
      Set(Booked).contains(v.self.status),
      reweigh_guard(v, i, c),
      parcel_record_rows' = parcel_record_rows.put(id, reweigh_apply(v, i, c).next.self),
      parcel_record_out' = reweigh_apply(v, i, c).follow,
      label_record::label_record_rows' = written_over(label_record::label_record_rows, reweigh_apply(v, i, c).next.label_record_rows),
      label_record::label_record_out' = [],
    }
  }
  action do_revise(id: ParcelId, i: ReviseIn, c: Ctx): bool = {
    val v: View = {
      id: id,
      self: parcel_record_rows.get(id),
      label_record_rows: children_of(label_record::label_record_rows, id),
    }
    all {
      parcel_record_rows.keys().contains(id),
      Set(Booked, OnVan).contains(v.self.status),
      revise_guard(v, i, c),
      parcel_record_rows' = parcel_record_rows.put(id, revise_apply(v, i, c).next.self),
      parcel_record_out' = revise_apply(v, i, c).follow,
      label_record::label_record_rows' = written_over(label_record::label_record_rows, revise_apply(v, i, c).next.label_record_rows),
      label_record::label_record_out' = [],
    }
  }
  action do_print_label(id: ParcelId, i: LabelIn, c: Ctx): bool = {
    val v: View = {
      id: id,
      self: parcel_record_rows.get(id),
      label_record_rows: children_of(label_record::label_record_rows, id),
    }
    all {
      parcel_record_rows.keys().contains(id),
      Set(Booked, OnVan).contains(v.self.status),
      print_label_guard(v, i, c),
      parcel_record_rows' = parcel_record_rows.put(id, print_label_apply(v, i, c).next.self),
      parcel_record_out' = print_label_apply(v, i, c).follow,
      label_record::label_record_rows' = written_over(label_record::label_record_rows, print_label_apply(v, i, c).next.label_record_rows),
      label_record::label_record_out' = [],
    }
  }
  action do_load(id: ParcelId, i: NoInput, c: Ctx): bool = {
    val v: View = {
      id: id,
      self: parcel_record_rows.get(id),
      label_record_rows: children_of(label_record::label_record_rows, id),
    }
    all {
      parcel_record_rows.keys().contains(id),
      Set(Booked).contains(v.self.status),
      load_guard(v, i, c),
      parcel_record_rows' = parcel_record_rows.put(id, load_apply(v, i, c).next.self),
      parcel_record_out' = load_apply(v, i, c).follow,
      label_record::label_record_rows' = written_over(label_record::label_record_rows, load_apply(v, i, c).next.label_record_rows),
      label_record::label_record_out' = [],
    }
  }
  action do_deliver(id: ParcelId, i: NoInput, c: Ctx): bool = {
    val v: View = {
      id: id,
      self: parcel_record_rows.get(id),
      label_record_rows: children_of(label_record::label_record_rows, id),
    }
    all {
      parcel_record_rows.keys().contains(id),
      Set(OnVan).contains(v.self.status),
      deliver_guard(v, i, c),
      parcel_record_rows' = parcel_record_rows.put(id, deliver_apply(v, i, c).next.self),
      parcel_record_out' = deliver_apply(v, i, c).follow,
      label_record::label_record_rows' = written_over(label_record::label_record_rows, deliver_apply(v, i, c).next.label_record_rows),
      label_record::label_record_out' = [],
    }
  }
  action do_attempt_missed(id: ParcelId, i: NoInput, c: Ctx): bool = {
    val v: View = {
      id: id,
      self: parcel_record_rows.get(id),
      label_record_rows: children_of(label_record::label_record_rows, id),
    }
    all {
      parcel_record_rows.keys().contains(id),
      Set(OnVan).contains(v.self.status),
      attempt_missed_guard(v, i, c),
      parcel_record_rows' = parcel_record_rows.put(id, attempt_missed_apply(v, i, c).next.self),
      parcel_record_out' = attempt_missed_apply(v, i, c).follow,
      label_record::label_record_rows' = written_over(label_record::label_record_rows, attempt_missed_apply(v, i, c).next.label_record_rows),
      label_record::label_record_out' = [],
    }
  }
  action do_give_back(id: ParcelId, i: NoInput, c: Ctx): bool = {
    val v: View = {
      id: id,
      self: parcel_record_rows.get(id),
      label_record_rows: children_of(label_record::label_record_rows, id),
    }
    all {
      parcel_record_rows.keys().contains(id),
      Set(OnVan).contains(v.self.status),
      give_back_guard(v, i, c),
      parcel_record_rows' = parcel_record_rows.put(id, give_back_apply(v, i, c).next.self),
      parcel_record_out' = give_back_apply(v, i, c).follow,
      label_record::label_record_rows' = written_over(label_record::label_record_rows, give_back_apply(v, i, c).next.label_record_rows),
      label_record::label_record_out' = [],
    }
  }
  action do_archive(id: ParcelId, i: NoInput, c: Ctx): bool = {
    val v: View = {
      id: id,
      self: parcel_record_rows.get(id),
      label_record_rows: children_of(label_record::label_record_rows, id),
    }
    all {
      parcel_record_rows.keys().contains(id),
      Set(Delivered, GivenBack).contains(v.self.status),
      archive_guard(v, i, c),
      parcel_record_rows' = parcel_record_rows.put(id, archive_apply(v, i, c).next.self),
      parcel_record_out' = archive_apply(v, i, c).follow,
      label_record::label_record_rows' = written_over(label_record::label_record_rows, archive_apply(v, i, c).next.label_record_rows),
      label_record::label_record_out' = [],
    }
  }
  action parcel_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_weight = oneOf(Set(0, 1)) nondet k_note = oneOf(Set("a", "b")) nondet k_insured = oneOf(Set(true, false)) do_book(id, { weight: k_weight, note: k_note, insured: k_insured, }, c) },
      { nondet k_weight = oneOf(Set(0, 1)) do_reweigh(id, { weight: k_weight, }, c) },
      { nondet k_attempts = oneOf(Set(0, 1)) do_revise(id, { attempts: k_attempts, }, c) },
      { nondet k_part = oneOf(Set("a", "b")) do_print_label(id, { part: k_part, }, c) },
      { do_load(id, Nothing, c) },
      { do_deliver(id, Nothing, c) },
      { do_attempt_missed(id, Nothing, c) },
      { do_give_back(id, Nothing, c) },
      { do_archive(id, Nothing, c) },
    }
  }
  // temper:generated end
}

module parcels {
  import temper.* from "./temper"
  import label_record as label_record
  import parcel_record as parcel_record

  pure val statements: List[Statement] = [
    {
      decide: Permit,
      who: CallerPerson,
      what: MovesOf({ record: "Parcel", moves: ["book", "reweigh", "revise", "print_label", "load", "attempt_missed", "deliver", "give_back", "archive"] }),
      when: Always,
    },
    { decide: Permit, who: CallerAgent, what: MovesOf({ record: "Parcel", moves: ["book", "deliver"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Label", moves: ["scan"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Label", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  var now: Time
  action init: bool = all {
    now' = wrapper_start,
    label_record::label_record_init,
    parcel_record::parcel_record_init,
  }
  action step: bool = {
    nondet principal = oneOf(wrapper_people)
    val c: Ctx = { now: now, principal: principal, cause: ByRequest }
    all {
      now' = after(now, seconds(1)),
      any {
        all {
          label_record::label_record_step(c),
          parcel_record::parcel_record_keep,
        },
        all {
          parcel_record::parcel_record_step(c),
        },
      },
    }
  }
  // temper:generated end
}
"####;
