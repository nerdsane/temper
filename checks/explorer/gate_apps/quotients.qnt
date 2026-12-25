// Quotients and remainders by literals, for checks/explorer: what the solver terms must prove, truncated toward zero as
// the step divides, what they must not, and a divisor that is not a literal, which stays a named gap.
module ledger_record {
  import temper.* from "./temper"

  type LedgerId = Id
  type Status = Open | Shut
  type Row = {
    status: Status,
    level: int,
    half: int,
    rest: int,
    neg: int,
    ratio: int,
  }
  type Msg = NoMsgs
  type Ask = NoAsks
  type SetIn = { amount: int }

  pure val record: RecordDecl = { name: "Ledger", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "set", from: Statuses([Open]) },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Open, level: 0, half: 0, rest: 0, neg: 0, ratio: 0 },
    follow: [],
  }
  pure def set_guard(t: Row, i: SetIn, c: Ctx): bool = require(i.amount >= 0, "Not below none.")
  pure def set_apply(t: Row, i: SetIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      ...t,
      level: i.amount,
      half: i.amount / 2,
      rest: i.amount % 3,
      neg: (0 - i.amount) / 2,
      ratio: i.amount / (i.amount + 1),
    },
    follow: [],
  }
  // True: a quotient of a number at or above none by 2.
  val half_is_kept: bool = rule(every(ledger_record_rows, l => l.half >= 0), "Half is never below none.")
  // True: a remainder by 3 of a number at or above none.
  val rest_is_small: bool = rule(every(ledger_record_rows, l => l.rest >= 0 and l.rest < 3), "A rest is below three.")
  // True only of division truncated toward zero: -3 / 2 is -1, so twice it is above -3.
  val neg_rounds_toward_none: bool = rule(every(ledger_record_rows, l => l.neg * 2 >= 0 - l.level), "Halving rounds toward none.")
  // False: it is what flooring would say, and level 1 breaks it.
  val neg_rounds_down: bool = rule(every(ledger_record_rows, l => l.neg * 2 <= 0 - l.level), "Halving rounds down.")
  // True, read in the rule itself rather than a move.
  val level_halves: bool = rule(every(ledger_record_rows, l => l.level / 2 <= l.level), "Half a level is at most the level.")
  // A divisor that is not a literal stays a named gap.
  val ratio_is_kept: bool = rule(every(ledger_record_rows, l => l.ratio >= 0), "A ratio is never below none.")
  // temper:generated begin
  // temper:generated end
}

module ledgers {
  import temper.* from "./temper"
  import ledger_record as ledger_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Ledger", moves: ["open", "set"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
