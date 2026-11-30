// The worked example's loss message (S-IR-04), with what that app does around it left out. A test is judging,
// and its loss is recorded. `t` is the record before the move, as Quint means it, so the message must take the
// new loss time from the input: `t.verdict_ms` still holds the time before this loss. v1 read a trigger's
// arguments after the move, so a v1 trigger reading the time sent the new one, and sequential effects would too.
// The message says both, and the move keeps the old time in a field written after the new one.
module test_record {
  import temper.* from "./temper"

  type TestId = Id
  type Status = Judging | Complete
  type Row = {
    status: Status,
    last_checked_ms: int,
    verdict_ms: int,
    was_verdict_ms: int,
  }
  type Msg = DoNote_transfer_loss({ transfer_lost_ms: int, verdict_ms_before: int })
  type Ask = NoAsks
  type StartIn = { last_checked_ms: int }
  type LossIn = { last_checked_ms: int }

  pure val record: RecordDecl = { name: "Test", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "start", from: FirstMove },
    { name: "record_loss", from: Statuses([Judging]) },
  ]

  pure def start_guard(i: StartIn, c: Ctx): bool = true
  pure def start_apply(i: StartIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Judging, last_checked_ms: i.last_checked_ms, verdict_ms: 0, was_verdict_ms: 0 },
    follow: [],
  }
  pure def record_loss_guard(t: Row, i: LossIn, c: Ctx): bool =
    require(t.status == Judging, "A loss is recorded only while the test is judging.")
  pure def record_loss_apply(t: Row, i: LossIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      ...t,
      status: Complete,
      last_checked_ms: i.last_checked_ms,
      verdict_ms: i.last_checked_ms,
      was_verdict_ms: t.verdict_ms,
    },
    follow: [
      SendToApp({
        alias: "commons",
        msg: DoNote_transfer_loss({ transfer_lost_ms: i.last_checked_ms, verdict_ms_before: t.verdict_ms }),
        foreign_id: None,
        paths: no_paths,
      }),
    ],
  }
}

module loss {
  import temper.* from "./temper"
  import test_record as test_record

  type NoteIn = { transfer_lost_ms: int, verdict_ms_before: int }

  pure val imports: List[ImportDecl] = [
    { alias: "commons", app: "app-commons", published: [{ move: "note_transfer_loss", shape: "NoteIn", personal: [] }] },
  ]
}
