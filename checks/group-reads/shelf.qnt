// A shelf and its books, where a book's move reads the other books of its own shelf (S-IR-04: a guard reads any record of
// its action's entity group, records of its own type among them; decision 204 (c)). The shelf makes its books, and only
// one book of a shelf is lent at a time: a book's lend reads its own type's table in its group, which holds the books of
// its shelf and no other's. Only the authored part is here: a check writes the marked part as an authoring tool would,
// and then the one loader reads it.
module book_record {
  import temper.* from "./temper"

  type BookId = Id
  type Status = In | Lent
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Book", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "lend", from: Statuses([In]) },
    { name: "give_back", from: Statuses([Lent]) },
  ]
  pure val marks: List[Mark] = [ChildOf("Shelf")]

  pure def lend_guard(v: View, i: NoInput, c: Ctx): bool = require(
    v.book_record_rows.keys().forall(other => other == v.id or v.book_record_rows.get(other).status == In),
    "One book of a shelf is lent at a time."
  )
  pure def lend_apply(v: View, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...v.self, status: Lent }, follow: [] }
  pure def give_back_guard(v: View, i: NoInput, c: Ctx): bool = true
  pure def give_back_apply(v: View, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...v.self, status: In }, follow: [] }
}

module shelf_record {
  import temper.* from "./temper"
  import book_record as book_record

  type ShelfId = Id
  type Status = | Up
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks
  type PartIn = { part: str }

  pure val record: RecordDecl = { name: "Shelf", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "put_up", from: FirstMove },
    { name: "shelve", from: Statuses([Up]) },
  ]

  pure def put_up_guard(i: NoInput, c: Ctx): bool = true
  pure def put_up_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Up }, follow: [] }
  pure def shelve_guard(v: View, i: PartIn, c: Ctx): bool = and {
    require(i.part != "", "A book has a part."),
    require(not(v.book_record_rows.keys().contains(child_id(v.id, i.part))), "It is a new book."),
  }
  pure def shelve_apply(v: View, i: PartIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, book_record_rows: v.book_record_rows.put(child_id(v.id, i.part), { status: book_record::In }) },
    follow: [],
  }
}

module shelf {
  import temper.* from "./temper"
  import book_record as book_record
  import shelf_record as shelf_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Shelf", moves: ["put_up", "shelve"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Book", moves: ["lend", "give_back"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Shelf", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Book", fields: AllFields }), when: Always },
  ]
}
