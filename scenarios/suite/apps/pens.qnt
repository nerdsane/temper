// Waits that hold notes, written for scenarios/lists' in_parts.rs (S-READ-04): real Quint through the generator and the
// one loader, loaded under the waits' verdict as an edited waits app is (`apps::pens`). It says nothing true of any wait.
// A wait opens; a pen, a record of its own, writes a note on it by a message, which the wait's jot takes, making the note,
// a child record in the wait's own actor, with the part and text the pen was given, and counting it on the wait; a pen's
// add writes a note's second text the same way. So one actor's records can together be longer than one ask carries, each
// written by a move well under a request's body, and no caller's move ever lands on an actor holding more than its own.
module note_record {
  import temper.* from "./temper"

  type NoteId = Id
  type NoteStatus = | Kept
  type Row = { status: NoteStatus, text: str, more: str }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Note", status: "status" }
  pure val moves: List[MoveDecl[NoteStatus]] = []
  pure val marks: List[Mark] = [ChildOf("Wait")]
}

module wait_record {
  import temper.* from "./temper"
  import note_record as note_record

  type WaitId = Id
  type WaitStatus = | Open
  type Row = { status: WaitStatus, jots: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type JotIn = { part: str, text: str }

  pure val record: RecordDecl = { name: "Wait", status: "status" }
  pure val moves: List[MoveDecl[WaitStatus]] = [
    { name: "open", from: FirstMove },
    { name: "jot", from: Statuses([Open]) },
    { name: "add", from: Statuses([Open]) },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open, jots: 0 }, follow: [] }
  pure def jot_guard(v: View, i: JotIn, c: Ctx): bool = and {
    require(by_message(c), "A note comes by a pen's message."),
    require(i.part != "", "A note has a part."),
  }
  pure def jot_apply(v: View, i: JotIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: {
      ...v,
      self: { ...v.self, jots: v.self.jots + 1 },
      note_record_rows: v.note_record_rows.put(child_id(v.id, i.part), { status: note_record::Kept, text: i.text, more: "" }),
    },
    follow: [],
  }
  pure def add_guard(v: View, i: JotIn, c: Ctx): bool = and {
    require(by_message(c), "A note comes by a pen's message."),
    require(v.note_record_rows.keys().contains(child_id(v.id, i.part)), "A note is added to once it is there."),
  }
  pure def add_apply(v: View, i: JotIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: {
      ...v,
      self: { ...v.self, jots: v.self.jots + 1 },
      note_record_rows: v.note_record_rows.set(child_id(v.id, i.part), { ...v.note_record_rows.get(child_id(v.id, i.part)), more: i.text }),
    },
    follow: [],
  }
}

module pen_record {
  import temper.* from "./temper"
  import wait_record as wait_record

  type PenId = Id
  type PenStatus = Sent | Landed | Turned
  type Row = { status: PenStatus, wait: wait_record::WaitId }
  type Msg = DoJot({ part: str, text: str }) | DoAdd({ part: str, text: str })
  type Ask = NoAsks
  type WriteIn = { wait: wait_record::WaitId, part: str, text: str }

  pure val record: RecordDecl = { name: "Pen", status: "status" }
  pure val moves: List[MoveDecl[PenStatus]] = [
    { name: "write", from: FirstMove },
    { name: "write_more", from: FirstMove },
    { name: "pen_landed", from: Statuses([Sent]) },
    { name: "pen_turned", from: Statuses([Sent]) },
  ]
  pure val ended: Paths = { applied: Some("pen_landed"), failed: Some("pen_turned"), unknown: Some("pen_turned"), refused: Some("pen_turned") }

  pure def write_guard(i: WriteIn, c: Ctx): bool = true
  pure def write_apply(i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Sent, wait: i.wait },
    follow: [SendToRecord({ to: i.wait, msg: DoJot({ part: i.part, text: i.text }), paths: ended })],
  }
  pure def write_more_guard(i: WriteIn, c: Ctx): bool = true
  pure def write_more_apply(i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Sent, wait: i.wait },
    follow: [SendToRecord({ to: i.wait, msg: DoAdd({ part: i.part, text: i.text }), paths: ended })],
  }
  pure def pen_landed_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A pen lands by how its message ended.")
  pure def pen_landed_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Landed }, follow: [] }
  pure def pen_turned_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A pen turns back by how its message ended.")
  pure def pen_turned_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Turned }, follow: [] }
}

module waits {
  import temper.* from "./temper"
  import note_record as note_record
  import wait_record as wait_record
  import pen_record as pen_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Wait", moves: ["open", "jot", "add"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Pen", moves: ["write", "write_more", "pen_landed", "pen_turned"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Wait", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Note", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Pen", fields: AllFields }), when: Always },
  ]
}
