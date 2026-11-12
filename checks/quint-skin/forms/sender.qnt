// `own_id` and `sender`, read where a move may read them (S-IR-02, S-WORK-05, decisions 164 (s) and 191 (j)): the move's
// own id as a made record's id, and the record whose message a move takes, which the kernel hands it. `checks/49-quint-forms`
// runs these moves through the real loader and the real step: a note's first move makes its entry under the note's own id,
// typed, as an id of the note's own type the make names its entry by, and a later one makes it again if missing under
// the same id, which finds it there (decision 191 (p)); the entry, made by that message, answers the record that
// sent it, by its sender and not by anything the note wrote into its input; and the note, told so by a message, keeps who
// told it. Quint only stands in for both.
module entry_record {
  import temper.* from "./temper"

  type EntryId = Id
  type EntryStatus = | Logged
  type Row = { status: EntryStatus, note: str }
  type Msg = DoNoted({ by: str })
  type Ask = NoAsks
  type LogIn = { note: str }

  pure val record: RecordDecl = { name: "Entry", status: "status" }
  pure val moves: List[MoveDecl[EntryStatus]] = [{ name: "log", from: FirstMove }]

  pure def log_guard(i: LogIn, c: Ctx): bool = require(by_message(c), "An entry is made by its note.")
  pure def log_apply(i: LogIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Logged, note: i.note },
    follow: [SendToRecord({ to: sender(c), msg: DoNoted({ by: "its entry" }), paths: no_paths })],
  }
}

module note_record {
  import temper.* from "./temper"
  import entry_record as entry_record

  type NoteId = Id
  type NoteStatus = Current | Restated
  type Row = { status: NoteStatus, heard: str }
  type Msg = DoLog({ note: str })
  type Ask = NoAsks
  type NotedIn = { by: str }

  pure val record: RecordDecl = { name: "Note", status: "status" }
  pure val moves: List[MoveDecl[NoteStatus]] = [
    { name: "add", from: FirstMove },
    { name: "restate", from: Statuses([Current]) },
    { name: "noted", from: Statuses([Current, Restated]) },
  ]

  pure def add_guard(i: NoInput, c: Ctx): bool = true
  pure def add_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Current, heard: "" },
    follow: [Make({ record: "Entry", id: own_id(c), msg: DoLog({ note: "first" }), paths: no_paths })],
  }
  pure def restate_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def restate_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Restated },
    follow: [MakeIfMissing({ record: "Entry", id: own_id(c), msg: DoLog({ note: "again" }), paths: no_paths })],
  }
  pure def noted_guard(t: Row, i: NotedIn, c: Ctx): bool = require(by_message(c), "A note hears from its entry by a message.")
  pure def noted_apply(t: Row, i: NotedIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, heard: format("{} from {}", [i.by, as_text(sender(c))]) },
    follow: [],
  }
}

module own_ids_and_senders {
  import temper.* from "./temper"
  import entry_record as entry_record
  import note_record as note_record
}
