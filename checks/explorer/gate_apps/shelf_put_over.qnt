// An app for the install gate's dead-move check (S-VERIFY-10), written for checks/82-proof-budget: relabel needs a book
// of its shelf and writes it with put, which makes a new book and is refused where that book is there (S-COMMIT-04), so
// no move of relabel ever commits. Its rule is false of a relabel that could: relabel changes the label. Its five
// shelf marks put its inputs past what the bounded search tries, so that search cannot show relabel dead, as on a large
// app. A proof over a move that never commits holds of nothing, so the gate refuses relabel rather than prove the rule.
// With set in place of put relabel commits, and the rule is never proven.
module book_record {
  import temper.* from "./temper"

  type BookId = Id
  type Status = In | Lent
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Book", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "lend", from: Statuses([In]) }]
  pure val marks: List[Mark] = [ChildOf("Shelf")]

  pure def lend_guard(v: View, i: NoInput, c: Ctx): bool = true
  pure def lend_apply(v: View, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...v.self, status: Lent }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module shelf_record {
  import temper.* from "./temper"
  import book_record as book_record

  type ShelfId = Id
  type Status = | Up
  type Row = { status: Status, label: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type PartIn = { part: str }
  type LabelIn = { part: str, a: int, b: int, c: int, d: int, e: int }

  pure val record: RecordDecl = { name: "Shelf", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "put_up", from: FirstMove },
    { name: "shelve", from: Statuses([Up]) },
    { name: "relabel", from: Statuses([Up]) },
  ]

  pure def put_up_guard(i: NoInput, c: Ctx): bool = true
  pure def put_up_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Up, label: "" }, follow: [] }
  pure def shelve_guard(v: View, i: PartIn, c: Ctx): bool = and {
    require(i.part != "", "A book has a part."),
    require(not(v.book_record_rows.keys().contains(child_id(v.id, i.part))), "It is a new book."),
  }
  pure def shelve_apply(v: View, i: PartIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, book_record_rows: v.book_record_rows.put(child_id(v.id, i.part), { status: book_record::In }) },
    follow: [],
  }
  pure def relabel_guard(v: View, i: LabelIn, c: Ctx): bool = and {
    require(i.part != "", "A label names a book."),
    require(i.a >= 0 and i.a <= 100, "Mark a is a percentage."),
    require(i.b >= 0 and i.b <= 100, "Mark b is a percentage."),
    require(i.c >= 0 and i.c <= 100, "Mark c is a percentage."),
    require(i.d >= 0 and i.d <= 100, "Mark d is a percentage."),
    require(i.e >= 0 and i.e <= 100, "Mark e is a percentage."),
    require(v.book_record_rows.keys().contains(child_id(v.id, i.part)), "The shelf holds that book."),
  }
  pure def relabel_apply(v: View, i: LabelIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: {
      ...v,
      self: { ...v.self, label: i.part },
      book_record_rows: v.book_record_rows.put(child_id(v.id, i.part), { status: book_record::Lent }),
    },
    follow: [],
  }

  /// False of a relabel that commits: it changes the label.
  pure def label_never_changes(before: Row, after_move: Row): bool = step_rule(
    after_move.label == before.label,
    "A shelf's label is never changed."
  )
  // temper:generated begin
  // temper:generated end
}

module shelves {
  import temper.* from "./temper"
  import book_record as book_record
  import shelf_record as shelf_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Shelf", moves: ["put_up", "shelve", "relabel"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Book", moves: ["lend"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
