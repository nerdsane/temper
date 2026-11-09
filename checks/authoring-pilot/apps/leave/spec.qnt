module allowance_record {
  import temper.* from "./temper"

  type AllowanceId = Id
  type Status = | Active
  type Row = { status: Status, days: int }
  type Msg = NoMsgs
  type Ask = NoAsks

  type OpenIn = { days: int }
  type TopUpIn = { days: int }
  type TakeIn = { days: int }

  pure val record: RecordDecl = { name: "Allowance", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "top_up", from: Statuses([Active]) },
    { name: "take", from: Statuses([Active]) },
  ]

  pure def open_guard(i: OpenIn, c: Ctx): bool = require(i.days >= 0, "A starting allowance can't be negative.")
  pure def open_apply(i: OpenIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Active, days: i.days }, follow: [] }

  pure def top_up_guard(t: Row, i: TopUpIn, c: Ctx): bool = require(i.days >= 1, "A top-up must add at least one day.")
  pure def top_up_apply(t: Row, i: TopUpIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, days: t.days + i.days }, follow: [] }

  pure def take_guard(t: Row, i: TakeIn, c: Ctx): bool = require(t.days >= i.days, "The allowance doesn't have that many days left.")
  pure def take_apply(t: Row, i: TakeIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, days: t.days - i.days }, follow: [] }

  // temper:generated begin
  // temper:generated end
}

module leave_request_record {
  import temper.* from "./temper"
  import allowance_record as allowance_record

  type LeaveRequestId = Id
  type Status = Pending | Approving | Approved | Rejected | Withdrawn | Lapsed | Declined
  type Row = { status: Status, allowance: allowance_record::AllowanceId, days: int, reason: str, requester: User }
  type Msg = DoTake({ days: int })
  type Ask = NoAsks

  type SubmitIn = { allowance: allowance_record::AllowanceId, days: int, reason: str }

  pure val record: RecordDecl = { name: "LeaveRequest", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "submit", from: FirstMove },
    { name: "withdraw", from: Statuses([Pending]) },
    { name: "lapse", from: Statuses([Pending]) },
    { name: "approve", from: Statuses([Pending]) },
    { name: "reject", from: Statuses([Pending]) },
    { name: "approved", from: Statuses([Approving]) },
    { name: "declined", from: Statuses([Approving]) },
  ]

  pure val timers: List[TimerDecl] = [
    { name: "lapse", fires: "lapse", when: WaitFor(whole_days(7)) },
  ]

  pure def submit_guard(i: SubmitIn, c: Ctx): bool =
    require(i.days >= 1, "A request must ask for at least one day.")
  pure def submit_apply(i: SubmitIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Pending, allowance: i.allowance, days: i.days, reason: i.reason, requester: acting_for(c) },
    follow: [ArmTimer({ timer: "lapse", input: DoLapse(Nothing) })],
  }

  pure def withdraw_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(acting_for(c) == t.requester, "Only the person who asked can withdraw the request.")
  pure def withdraw_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, status: Withdrawn }, follow: [CancelTimer("lapse")] }

  pure def lapse_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(by_timer(c), "Only the timer lapses a request.")
  pure def lapse_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, status: Lapsed }, follow: [] }

  pure def approve_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(is_person(c), "Only a person can approve a request.")
  pure def approve_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Approving },
    follow: [
      CancelTimer("lapse"),
      SendToRecord({
        to: t.allowance,
        msg: DoTake({ days: t.days }),
        paths: { applied: Some("approved"), failed: None, unknown: None, refused: Some("declined") },
      }),
    ],
  }

  pure def reject_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(is_person(c), "Only a person can reject a request.")
  pure def reject_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, status: Rejected }, follow: [CancelTimer("lapse")] }

  pure def approved_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def approved_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, status: Approved }, follow: [] }

  pure def declined_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def declined_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, status: Declined }, follow: [] }

  // temper:generated begin
  // temper:generated end
}

module leave {
  import temper.* from "./temper"
  import allowance_record as allowance_record
  import leave_request_record as leave_request_record

  pure val roles: List[str] = ["hr"]
  pure val groups: List[str] = ["managers"]

  pure val statements: List[Statement] = [
    { decide: Permit, who: HasRole("hr"), what: MovesOf({ record: "Allowance", moves: ["open", "top_up"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "LeaveRequest", moves: ["submit", "withdraw"] }), when: Always },
    { decide: Permit, who: CallerAgent, what: MovesOf({ record: "LeaveRequest", moves: ["submit"] }), when: Always },
    { decide: Permit, who: InGroup("managers"), what: MovesOf({ record: "LeaveRequest", moves: ["approve", "reject"] }), when: Always },
    { decide: Forbid, who: CallerAgent, what: MovesOf({ record: "LeaveRequest", moves: ["approve", "reject"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
