// A shelf of tools people borrow: lend one, renew it at most twice, give it back. A first-time user's own app.
module loan_record {
  import temper.* from "./temper"

  type LoanId = Id
  type Phase = Out | Back
  type Row = { phase: Phase, borrower: str, renewals: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type LendIn = { borrower: str }

  pure val record: RecordDecl = { name: "Loan", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "lend", from: FirstMove },
    { name: "renew", from: Statuses([Out]) },
    { name: "give_back", from: Statuses([Out]) },
  ]

  pure def lend_guard(i: LendIn, c: Ctx): bool = true
  pure def lend_apply(i: LendIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Out, borrower: i.borrower, renewals: 0 }, follow: [] }
  pure def renew_guard(t: Row, i: NoInput, c: Ctx): bool = require(t.renewals < 2, "A loan is renewed at most twice.")
  pure def renew_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, renewals: t.renewals + 1 }, follow: [] }
  pure def give_back_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def give_back_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Back }, follow: [] }

  val at_most_two_renewals: bool = rule(every(loan_record_rows, one => one.renewals <= 2), "A loan is renewed at most twice.")
  // temper:generated begin
  type Do =
    | DoLend(LendIn)
    | DoRenew(NoInput)
    | DoGive_back(NoInput)
  var loan_record_rows: LoanId -> Row
  var loan_record_out: List[Follow[Do, Msg, Ask]]
  action loan_record_init: bool = all {
    loan_record_rows' = Map(),
    loan_record_out' = [],
  }
  action loan_record_keep: bool = all {
    loan_record_rows' = loan_record_rows,
    loan_record_out' = [],
  }
  action do_lend(id: LoanId, i: LendIn, c: Ctx): bool = {
    all {
      not(loan_record_rows.keys().contains(id)),
      lend_guard(i, c),
      loan_record_rows' = loan_record_rows.put(id, lend_apply(i, c).next),
      loan_record_out' = lend_apply(i, c).follow,
    }
  }
  action do_renew(id: LoanId, i: NoInput, c: Ctx): bool = {
    all {
      loan_record_rows.keys().contains(id),
      Set(Out).contains(loan_record_rows.get(id).phase),
      renew_guard(loan_record_rows.get(id), i, c),
      loan_record_rows' = loan_record_rows.put(id, renew_apply(loan_record_rows.get(id), i, c).next),
      loan_record_out' = renew_apply(loan_record_rows.get(id), i, c).follow,
    }
  }
  action do_give_back(id: LoanId, i: NoInput, c: Ctx): bool = {
    all {
      loan_record_rows.keys().contains(id),
      Set(Out).contains(loan_record_rows.get(id).phase),
      give_back_guard(loan_record_rows.get(id), i, c),
      loan_record_rows' = loan_record_rows.put(id, give_back_apply(loan_record_rows.get(id), i, c).next),
      loan_record_out' = give_back_apply(loan_record_rows.get(id), i, c).follow,
    }
  }
  action loan_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_borrower = oneOf(Set("a", "b")) do_lend(id, { borrower: k_borrower, }, c) },
      { do_renew(id, Nothing, c) },
      { do_give_back(id, Nothing, c) },
    }
  }
  // temper:generated end
}

module shelf {
  import temper.* from "./temper"
  import loan_record as loan_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Loan", moves: ["lend", "renew", "give_back"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Loan", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  var now: Time
  action init: bool = all {
    now' = wrapper_start,
    loan_record::loan_record_init,
  }
  action step: bool = {
    nondet principal = oneOf(wrapper_people)
    val c: Ctx = { now: now, principal: principal, cause: ByRequest }
    all {
      now' = after(now, seconds(1)),
      any {
        all {
          loan_record::loan_record_step(c),
        },
      },
    }
  }
  // temper:generated end
}
