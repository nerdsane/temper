// A shelf and its books, where a book's lend reads every other book of its shelf (S-READ-01: a guard's read of another
// record of its own actor is decided by the read authorization for the move's caller). The shelf makes its books. Only the
// authored part is here: the check writes the marked part as an authoring tool would, and then the one loader reads it.
module book_record {
  import temper.* from "./temper"

  type BookId = Id
  type Status = In | Lent
  type Row = { status: Status, pages: List[int] }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Book", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "lend", from: Statuses([In]) },
  ]
  pure val marks: List[Mark] = [ChildOf("Shelf")]

  pure def lend_guard(v: View, i: NoInput, c: Ctx): bool = require(
    v.book_record_rows.keys().forall(other => v.book_record_rows.get(other).status == In),
    "One book of a shelf is lent at a time."
  )
  pure def lend_apply(v: View, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...v.self, status: Lent }, follow: [] }

  // Checked on every move of the shelf's actor, over every book: each reads the table's ids, as a guard does.
  val books_have_pages: bool = rule(
    book_record_rows.keys().forall(book => book_record_rows.get(book).pages.length() >= 1),
    "Every book has pages."
  )
  val lent_books_have_pages: bool = rule(every(book_record_rows, book => book.status == In or book.pages.length() >= 1), "A lent book has pages.")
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
  pure def shelve_guard(v: View, i: PartIn, c: Ctx): bool = require(i.part != "", "A book has a part.")
  pure def shelve_apply(v: View, i: PartIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: {
      ...v,
      book_record_rows: v.book_record_rows.put(child_id(v.id, i.part), { status: book_record::In, pages: [1, 2, 3, 4, 5, 6, 7, 8] }),
    },
    follow: [],
  }
}

module shelf {
  import temper.* from "./temper"
  import book_record as book_record
  import shelf_record as shelf_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Shelf", moves: ["put_up", "shelve"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Book", moves: ["lend"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Shelf", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Book", fields: AllFields }), when: Always },
  ]
}
