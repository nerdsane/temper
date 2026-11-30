module tally_record {
  import temper.* from "./temper"

  type TallyId = Id
  type Phase = Counting | Stopped
  type Row = { phase: Phase, count: int, label: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type OpenIn = { label: str }

  pure val record: RecordDecl = { name: "Tally", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "open", from: FirstMove },
    { name: "bump", from: Statuses([Counting]) },
    { name: "stop", from: Statuses([Counting]) },
  ]

  pure def open_guard(i: OpenIn, c: Ctx): bool = true
  pure def open_apply(i: OpenIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Counting, count: 0, label: i.label }, follow: [] }
  pure def bump_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def bump_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, count: t.count + 1 }, follow: [] }
  pure def stop_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def stop_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Stopped }, follow: [] }
  // temper:generated begin
  type Do =
    | DoOpen(OpenIn)
    | DoBump(NoInput)
    | DoStop(NoInput)
  var tally_record_rows: TallyId -> Row
  var tally_record_out: List[Follow[Do, Msg, Ask]]
  action tally_record_init: bool = all {
    tally_record_rows' = Map(),
    tally_record_out' = [],
  }
  action tally_record_keep: bool = all {
    tally_record_rows' = tally_record_rows,
    tally_record_out' = [],
  }
  action do_open(id: TallyId, i: OpenIn, c: Ctx): bool = {
    all {
      not(tally_record_rows.keys().contains(id)),
      open_guard(i, c),
      tally_record_rows' = tally_record_rows.put(id, open_apply(i, c).next),
      tally_record_out' = open_apply(i, c).follow,
    }
  }
  action do_bump(id: TallyId, i: NoInput, c: Ctx): bool = {
    all {
      tally_record_rows.keys().contains(id),
      Set(Counting).contains(tally_record_rows.get(id).phase),
      bump_guard(tally_record_rows.get(id), i, c),
      tally_record_rows' = tally_record_rows.put(id, bump_apply(tally_record_rows.get(id), i, c).next),
      tally_record_out' = bump_apply(tally_record_rows.get(id), i, c).follow,
    }
  }
  action do_stop(id: TallyId, i: NoInput, c: Ctx): bool = {
    all {
      tally_record_rows.keys().contains(id),
      Set(Counting).contains(tally_record_rows.get(id).phase),
      stop_guard(tally_record_rows.get(id), i, c),
      tally_record_rows' = tally_record_rows.put(id, stop_apply(tally_record_rows.get(id), i, c).next),
      tally_record_out' = stop_apply(tally_record_rows.get(id), i, c).follow,
    }
  }
  action tally_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_label = oneOf(Set("a", "b")) do_open(id, { label: k_label, }, c) },
      { do_bump(id, Nothing, c) },
      { do_stop(id, Nothing, c) },
    }
  }
  // temper:generated end
}

module tallies {
  import temper.* from "./temper"
  import tally_record as tally_record

  pure val roles: List[str] = ["stopper"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Tally", moves: ["open", "bump"] }), when: Always },
    { decide: Permit, who: HasRole("stopper"), what: MovesOf({ record: "Tally", moves: ["stop"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Tally", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  var now: Time
  action init: bool = all {
    now' = wrapper_start,
    tally_record::tally_record_init,
  }
  action step: bool = {
    nondet principal = oneOf(wrapper_people)
    val c: Ctx = { now: now, principal: principal, cause: ByRequest }
    all {
      now' = after(now, seconds(1)),
      any {
        all {
          tally_record::tally_record_step(c),
        },
      },
    }
  }
  // temper:generated end
}
