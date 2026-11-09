// An invented app for a team that shares tools: people ask for a tool, keepers lend it, agents help for a person.
module loan_record {
  import temper.* from "./temper"

  type LoanId = Id
  type Status = Asked | Out | Back | WrittenOff | Sealed
  type Row = { status: Status, tool: str, deposit: int, note: str, borrower: User }
  type Msg = NoMsgs
  type Ask = NoAsks

  type AskIn = { tool: str, deposit: int, note: str }
  type NoteIn = { note: str }

  pure val record: RecordDecl = { name: "Loan", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "ask", from: FirstMove },
    { name: "lend", from: Statuses([Asked]) },
    { name: "take_out", from: Statuses([Asked]) },
    { name: "annotate", from: Statuses([Asked, Out]) },
    { name: "give_back", from: Statuses([Out]) },
    { name: "withdraw", from: Statuses([Asked]) },
    { name: "write_off", from: Statuses([Asked, Out]) },
    { name: "seal", from: Statuses([Asked, Out, Back]) },
  ]

  pure def is_borrower(t: Row, c: Ctx): bool = acting_for(c) == t.borrower
  pure def deposit_is_large(t: Row, c: Ctx): bool = t.deposit >= 1000

  pure def ask_guard(i: AskIn, c: Ctx): bool = require(i.deposit >= 0, "A deposit can't be negative.")
  pure def ask_apply(i: AskIn, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { status: Asked, tool: i.tool, deposit: i.deposit, note: i.note, borrower: acting_for(c) }, follow: [] }
  pure def lend_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def lend_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Out }, follow: [] }
  pure def take_out_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def take_out_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Out }, follow: [] }
  pure def annotate_guard(t: Row, i: NoteIn, c: Ctx): bool = true
  pure def annotate_apply(t: Row, i: NoteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, note: i.note }, follow: [] }
  pure def give_back_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def give_back_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Back }, follow: [] }
  pure def withdraw_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(acting_for(c) == t.borrower, "Only the person who asked can withdraw.")
  pure def withdraw_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Back }, follow: [] }
  pure def write_off_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def write_off_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: WrittenOff }, follow: [] }
  pure def seal_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def seal_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Sealed }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module cabinet_record {
  import temper.* from "./temper"

  type CabinetId = Id
  type Status = | Locked
  type Row = { status: Status, combination: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type PlaceIn = { combination: str }

  pure val record: RecordDecl = { name: "Cabinet", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "place", from: FirstMove },
  ]

  pure def place_guard(i: PlaceIn, c: Ctx): bool = true
  pure def place_apply(i: PlaceIn, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { status: Locked, combination: i.combination }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module lending {
  import temper.* from "./temper"
  import loan_record as loan_record
  import cabinet_record as cabinet_record

  pure val groups: List[str] = ["keepers"]
  pure val roles: List[str] = ["treasurer"]
  pure val agent_kinds: List[str] = ["helper", "scraper"]

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Loan", moves: ["ask", "annotate", "withdraw"] }), when: Always },
    { decide: Permit, who: CallerAgent, what: MovesOf({ record: "Loan", moves: ["ask"] }), when: Always },
    { decide: Permit, who: CallerAgentOfKind("helper"), what: MovesOf({ record: "Loan", moves: ["annotate"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Loan", moves: ["take_out", "give_back"] }), when: WhenHolds("is_borrower") },
    { decide: Permit, who: CallerAgent, what: MovesOf({ record: "Loan", moves: ["give_back"] }), when: WhenHolds("is_borrower") },
    { decide: Forbid, who: CallerAgent, what: MovesOf({ record: "Loan", moves: ["annotate"] }), when: WhenHolds("deposit_is_large") },
    { decide: Permit, who: InGroup("keepers"), what: MovesOf({ record: "Loan", moves: ["lend"] }), when: Always },
    { decide: Permit, who: HasRole("treasurer"), what: MovesOf({ record: "Loan", moves: ["write_off"] }), when: Always },
    { decide: Forbid, who: CallerAgent, what: MovesOf({ record: "Loan", moves: ["write_off"] }), when: Always },
    { decide: Permit, who: AppOwners, what: MovesOf({ record: "Loan", moves: ["seal"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Loan", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerAgent, what: ReadsOf({ record: "Loan", fields: OnlyFields(["tool", "status"]) }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Cabinet", moves: ["place"] }), when: Always },
    { decide: Permit, who: AppOwners, what: ReadsOf({ record: "Cabinet", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerAgent, what: ReadsOf({ record: "Cabinet", fields: OnlyFields(["status"]) }), when: Always },
    { decide: Forbid, who: CallerAgentOfKind("scraper"), what: ReadsOf({ record: "Cabinet", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOfApp(AppGrants), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
