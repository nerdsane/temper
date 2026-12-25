// Shelves of books, written for a version that adds a field to records already stored (S-EVOLVE-02, S-READ-02): real
// Quint through the generator and the one loader, loaded under the waits' verdict as an edited app is
// (`apps::shelves`). This is its first version. `apps::shelves_graded` adds `grade` to a book, which starts at 7, and
// `apps::shelves_regraded` has it start at 9. A book is put once, in its own actor, and no move touches it again, so a
// book put before a version is stored as that version found it. It is no shelf's child: the suite's judges take up no
// app whose actors hold child records (inv_grants).
module book_record {
  import temper.* from "./temper"

  type BookId = Id
  type BookStatus = | Kept
  type Row = { status: BookStatus, title: str, score: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type PutIn = { title: str, score: int }

  pure val record: RecordDecl = { name: "Book", status: "status" }
  pure val moves: List[MoveDecl[BookStatus]] = [{ name: "put", from: FirstMove }]

  pure def put_guard(i: PutIn, c: Ctx): bool = require(i.title != "", "A book has a title.")
  pure def put_apply(i: PutIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Kept, title: i.title, score: i.score }, follow: [] }
}

module shelves {
  import temper.* from "./temper"
  import book_record as book_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Book", moves: ["put"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Book", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppPropose), when: Always },
    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppDeploy), when: Always },
    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppReadProposals), when: Always },
  ]
}
