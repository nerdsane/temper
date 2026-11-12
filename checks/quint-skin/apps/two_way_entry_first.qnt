// Two record types that each send the other a message under the skin's `Do<Action>` convention (S-IR-02): a
// note's moves make its entry, and the entry's first move answers the note that sent it. Each Msg is a sum of one
// variant whose label the other module's Do, of two moves or more, declares too. Quint 0.33 types such a constructor
// as a sum of more variants with that label declared before it in another module, imported or not, so whichever of the
// two comes first, the other's Msg is refused unless the generator names the variants of each such Do apart (DST
// findings 192). The entry comes first here, and the note in `two_way_note_first.qnt`.
module entry_record {
  import temper.* from "./temper"

  type EntryId = Id
  type EntryStatus = | Logged
  type Row = { status: EntryStatus, note: str }
  type Msg = DoNoted({ by: str })
  type Ask = NoAsks
  type LogIn = { note: str }

  pure val record: RecordDecl = { name: "Entry", status: "status" }
  pure val moves: List[MoveDecl[EntryStatus]] = [{ name: "log", from: FirstMove }, { name: "relog", from: Statuses([Logged]) }]

  pure def log_guard(i: LogIn, c: Ctx): bool = require(by_message(c), "An entry is made by its note.")
  pure def log_apply(i: LogIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Logged, note: i.note },
    follow: [SendToRecord({ to: sender(c), msg: DoNoted({ by: "its entry" }), paths: no_paths })],
  }
  pure def relog_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def relog_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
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

module two_way {
  import temper.* from "./temper"
  import entry_record as entry_record
  import note_record as note_record
}
