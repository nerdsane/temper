// A filer, written for scenarios/files' uploads (S-READ-08): real Quint through the one loader and real admission. A
// person files a doc or a note by uploading its bytes, the record's first move, which takes them as stored bytes. A
// doc's file reads back to every person; a note's file to none, since no statement lets anyone read it, so a read of
// it is refused.
module doc_record {
  import temper.* from "./temper"

  type DocId = Id
  // Withdrawn is never reached; the loader reads a status as a sum type of two or more, as relay's Shut.
  type DocStatus = Filed | Withdrawn
  type Row = { status: DocStatus, file: Blob }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AttachIn = { file: Blob }

  pure val record: RecordDecl = { name: "Doc", status: "status" }
  pure val moves: List[MoveDecl[DocStatus]] = [{ name: "attach", from: FirstMove }]
  pure val marks: List[Mark] = [
    ServerDerived("file"),
    KeyStoredBytes({ move: "attach", key: "file" }),
  ]

  pure def attach_guard(i: AttachIn, c: Ctx): bool = true
  pure def attach_apply(i: AttachIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Filed, file: i.file }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module note_record {
  import temper.* from "./temper"

  type NoteId = Id
  type NoteStatus = Kept | Dropped
  type Row = { status: NoteStatus, file: Blob }
  type Msg = NoMsgs
  type Ask = NoAsks
  type KeepIn = { file: Blob }

  pure val record: RecordDecl = { name: "Note", status: "status" }
  pure val moves: List[MoveDecl[NoteStatus]] = [{ name: "keep", from: FirstMove }]
  pure val marks: List[Mark] = [
    ServerDerived("file"),
    KeyStoredBytes({ move: "keep", key: "file" }),
  ]

  pure def keep_guard(i: KeepIn, c: Ctx): bool = true
  pure def keep_apply(i: KeepIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Kept, file: i.file }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module filer {
  import temper.* from "./temper"
  import doc_record as doc_record
  import note_record as note_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Doc", moves: ["attach"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Doc", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Note", moves: ["keep"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Note", fields: OnlyFields(["status"]) }), when: Always },
  ]
  pure val limits: List[LimitDecl] = [
    BlobSizeLimit({ record: "Doc", field: "file", bytes: 65536 }),
    BlobSizeLimit({ record: "Note", field: "file", bytes: 65536 }),
  ]
}
