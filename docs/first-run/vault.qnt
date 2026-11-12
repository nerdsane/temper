
module note_record {
  import temper.* from "./temper"

  type NoteId = Id
  type Phase = Open | Closed
  type Row = { phase: Phase, says: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type WriteIn = { says: str }

  pure val record: RecordDecl = { name: "Note", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "write", from: FirstMove },
    { name: "amend", from: Statuses([Open]) },
    { name: "close", from: Statuses([Open]) },
  ]

  pure def write_guard(i: WriteIn, c: Ctx): bool = true
  pure def write_apply(i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Open, says: i.says }, follow: [] }
  pure def amend_guard(t: Row, i: WriteIn, c: Ctx): bool = true
  pure def amend_apply(t: Row, i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, says: i.says }, follow: [] }
  pure def close_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Closed }, follow: [] }
  // temper:generated begin
  type Do =
    | DoWrite(WriteIn)
    | DoAmend(WriteIn)
    | DoClose(NoInput)
  var note_record_rows: NoteId -> Row
  var note_record_out: List[Follow[Do, Msg, Ask]]
  action note_record_init: bool = all {
    note_record_rows' = Map(),
    note_record_out' = [],
  }
  action note_record_keep: bool = all {
    note_record_rows' = note_record_rows,
    note_record_out' = [],
  }
  action do_write(id: NoteId, i: WriteIn, c: Ctx): bool = {
    all {
      not(note_record_rows.keys().contains(id)),
      write_guard(i, c),
      note_record_rows' = note_record_rows.put(id, write_apply(i, c).next),
      note_record_out' = write_apply(i, c).follow,
    }
  }
  action do_amend(id: NoteId, i: WriteIn, c: Ctx): bool = {
    all {
      note_record_rows.keys().contains(id),
      Set(Open).contains(note_record_rows.get(id).phase),
      amend_guard(note_record_rows.get(id), i, c),
      note_record_rows' = note_record_rows.put(id, amend_apply(note_record_rows.get(id), i, c).next),
      note_record_out' = amend_apply(note_record_rows.get(id), i, c).follow,
    }
  }
  action do_close(id: NoteId, i: NoInput, c: Ctx): bool = {
    all {
      note_record_rows.keys().contains(id),
      Set(Open).contains(note_record_rows.get(id).phase),
      close_guard(note_record_rows.get(id), i, c),
      note_record_rows' = note_record_rows.put(id, close_apply(note_record_rows.get(id), i, c).next),
      note_record_out' = close_apply(note_record_rows.get(id), i, c).follow,
    }
  }
  action note_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_says = oneOf(Set("a", "b")) do_write(id, { says: k_says, }, c) },
      { nondet k_says = oneOf(Set("a", "b")) do_amend(id, { says: k_says, }, c) },
      { do_close(id, Nothing, c) },
    }
  }
  // temper:generated end
}

module notes {
  import temper.* from "./temper"
  import note_record as note_record

  pure val roles: List[str] = ["owner", "closer"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppPropose), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppDeploy), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppGiveGrant), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppTakeGrant), when: Always },
    { decide: Permit, who: HasRole("owner"), what: MovesOf({ record: "Note", moves: ["write"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Note", moves: ["amend"] }), when: Always },
    { decide: Permit, who: HasRole("closer"), what: MovesOf({ record: "Note", moves: ["write", "close"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Note", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppWriteVaultKey), when: Always },
    { decide: Permit, who: CallerAgent, what: ChangesOfApp(AppWriteVaultKey), when: Always },
  ]
  // temper:generated begin
  var now: Time
  action init: bool = all {
    now' = wrapper_start,
    note_record::note_record_init,
  }
  action step: bool = {
    nondet principal = oneOf(wrapper_people)
    val c: Ctx = { now: now, principal: principal, cause: ByRequest }
    all {
      now' = after(now, seconds(1)),
      any {
        all {
          note_record::note_record_step(c),
        },
      },
    }
  }
  // temper:generated end
}
