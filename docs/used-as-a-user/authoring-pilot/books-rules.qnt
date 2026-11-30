module book_record {
  import temper.* from "./temper"

  type BookId = Id
  type Status = OnShelf | Lent | Retired
  type Row = { status: Status, title: str, loans: int, borrower: Opt[User] }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddIn = { title: str }

  pure val record: RecordDecl = { name: "Book", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "add", from: FirstMove },
    { name: "borrow", from: Statuses([OnShelf]) },
    { name: "give_back", from: Statuses([Lent]) },
    { name: "retire", from: Statuses([OnShelf]) },
  ]

  pure def add_guard(i: AddIn, c: Ctx): bool =
    require(i.title != "", "A book needs a title.")
  pure def add_apply(i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { status: OnShelf, title: i.title, loans: 0, borrower: None }, follow: [] }

  pure def borrow_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(is_person(c) or is_agent(c), "Only someone signed in can borrow a book.")
  pure def borrow_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, status: Lent, loans: t.loans + 1, borrower: Some(acting_for(c)) }, follow: [] }

  pure def give_back_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(is_person(c), "Only a person can give a book back.") and
    require(t.borrower == Some(acting_for(c)), "Only the borrower can give this book back.")
  pure def give_back_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, status: OnShelf, borrower: None }, follow: [] }

  pure def retire_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def retire_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, status: Retired }, follow: [] }

  val loans_never_negative: bool = rule(every(book_record_rows, b => b.loans >= 0), "A book's loans are never below zero.")
  // temper:generated begin
  // temper:generated end
}

module shelf {
  import temper.* from "./temper"
  import book_record as book_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Book", moves: ["add", "borrow", "give_back", "retire"] }), when: Always },
    { decide: Permit, who: CallerAgent, what: MovesOf({ record: "Book", moves: ["borrow"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Book", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerAgent, what: ReadsOf({ record: "Book", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
