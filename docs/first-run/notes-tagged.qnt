// A later version of notes-signed.qnt, as its author wrote it, its marked parts left to the real generator: each note
// gains a field, `tag`, with no initial value, which `write` sets. A note stored before it holds no tag, so after a
// deploy it would be in no state of this version: it strands (S-EVOLVE-02), and admission refuses it, naming the type,
// the field, which clause of the strand definition it fails and what would fix it (S-EVOLVE-13).

module note_record {
  import temper.* from "./temper"

  type NoteId = Id
  type Phase = Open | Closed
  type Row = { phase: Phase, says: str, tag: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type WriteIn = { says: str }

  pure val record: RecordDecl = { name: "Note", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "write", from: FirstMove },
    { name: "amend", from: Statuses([Open]) },
    { name: "close", from: Statuses([Open]) },
    { name: "sign", from: Statuses([Open]) },
  ]

  pure def write_guard(i: WriteIn, c: Ctx): bool = true
  pure def write_apply(i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Open, says: i.says, tag: "" }, follow: [] }
  pure def amend_guard(t: Row, i: WriteIn, c: Ctx): bool = true
  pure def amend_apply(t: Row, i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, says: i.says }, follow: [] }
  pure def close_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Closed }, follow: [] }
  pure def sign_guard(t: Row, i: WriteIn, c: Ctx): bool = true
  pure def sign_apply(t: Row, i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, says: i.says }, follow: [] }
  // temper:generated begin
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
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Note", moves: ["sign"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
