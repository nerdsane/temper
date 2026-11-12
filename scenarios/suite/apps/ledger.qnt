// A ledger, written for scenarios/suite's inv_policy: real Quint through the one loader, on the real machine. Its policy
// turns on a grant and on a record's state, so a door asked under the wrong grants, or of the wrong record, decides one of
// its moves wrongly. A person opens an entry and amends it while it is a draft; only a holder of the clerk role, which a
// grant gives, posts it.
module entry_record {
  import temper.* from "./temper"

  type EntryId = Id
  type EntryStatus = Draft | Posted
  type Row = { status: EntryStatus, edits: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Entry", status: "status" }
  pure val moves: List[MoveDecl[EntryStatus]] = [
    { name: "open_entry", from: FirstMove },
    { name: "amend", from: Statuses([Draft, Posted]) },
    { name: "post", from: Statuses([Draft]) },
  ]

  /// An entry may be amended only while it is a draft: the policy says so, not the move, which runs from either status.
  pure def still_draft(t: Row, c: Ctx): bool = t.status == Draft

  pure def open_entry_guard(i: NoInput, c: Ctx): bool = true
  pure def open_entry_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Draft, edits: 0 }, follow: [] }
  pure def amend_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def amend_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, edits: t.edits + 1 }, follow: [] }
  pure def post_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def post_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Posted }, follow: [] }
}

module ledger {
  import temper.* from "./temper"
  import entry_record as entry_record

  pure val roles: List[str] = ["clerk"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Entry", moves: ["open_entry"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Entry", moves: ["amend"] }), when: WhenHolds("still_draft") },
    { decide: Permit, who: HasRole("clerk"), what: MovesOf({ record: "Entry", moves: ["post"] }), when: Always },
  ]
}
