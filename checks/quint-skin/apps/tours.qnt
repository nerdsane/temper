// Tours that make their tickets, passes and venues, walked by checks/49-quint-walks-the-step and compared with Quint by
// checks/49-quint-skin: the sample
// scenarios/kernel/quint-apps/texts/tours.qnt, retired with its scenarios (decision 204 (a)), with each make's id typed, the
// tour's own id (decision 191 (p)), where that file gives ids from the tour's fields. It says nothing true of any real tour.
// Booking a tour makes a ticket and a pass, each a record of its own type under the tour's own id, so the two share that id
// and stay two records, apart from the tour too. It also makes its venue if missing, under the same id, so a venue there
// already under it is told so and changes nothing. Each make is a message, and how it ended comes back to the tour on the
// path it declares. One venue per name across tours is what a unique value's claim is for (S-COMMIT-04).
module venue_record {
  import temper.* from "./temper"

  type VenueId = Id
  type VenueStatus = Opened | Closed
  type Row = { status: VenueStatus, opened_by: str, seats: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type OpenIn = { by: str, seats: int }

  pure val record: RecordDecl = { name: "Venue", status: "status" }
  pure val moves: List[MoveDecl[VenueStatus]] = [
    { name: "open_venue", from: FirstMove },
    { name: "close_venue", from: Statuses([Opened]) },
  ]

  pure def open_venue_guard(i: OpenIn, c: Ctx): bool = require(by_message(c), "A venue is made by the tour that needs it.")
  pure def open_venue_apply(i: OpenIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Opened, opened_by: i.by, seats: i.seats },
    follow: [],
  }
  pure def close_venue_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_venue_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Closed }, follow: [] }
}

module ticket_record {
  import temper.* from "./temper"

  type TicketId = Id
  type TicketStatus = Issued | Used
  type Row = { status: TicketStatus, tour: str, seats: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type IssueIn = { tour: str, seats: int }

  pure val record: RecordDecl = { name: "Ticket", status: "status" }
  pure val moves: List[MoveDecl[TicketStatus]] = [
    { name: "issue", from: FirstMove },
    { name: "use_ticket", from: Statuses([Issued]) },
  ]

  pure def issue_guard(i: IssueIn, c: Ctx): bool = require(by_message(c), "A ticket is made by its tour.")
  pure def issue_apply(i: IssueIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Issued, tour: i.tour, seats: i.seats },
    follow: [],
  }
  pure def use_ticket_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def use_ticket_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Used }, follow: [] }
}

module pass_record {
  import temper.* from "./temper"

  type PassId = Id
  type PassStatus = Printed | Handed
  type Row = { status: PassStatus, tour: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type PrintIn = { tour: str }

  pure val record: RecordDecl = { name: "Pass", status: "status" }
  pure val moves: List[MoveDecl[PassStatus]] = [
    { name: "print_pass", from: FirstMove },
    { name: "hand_over", from: Statuses([Printed]) },
  ]

  pure def print_pass_guard(i: PrintIn, c: Ctx): bool = require(by_message(c), "A pass is made by its tour.")
  pure def print_pass_apply(i: PrintIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Printed, tour: i.tour }, follow: [] }
  pure def hand_over_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def hand_over_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Handed }, follow: [] }
}

module tour_record {
  import temper.* from "./temper"

  type TourId = Id
  type TourStatus = Planned | Booked
  // How one of the tour's makes came back: not yet, it stands, it was refused, or it failed or ended unknown.
  type Heard = Waiting | Made | Turned | Lost
  type Row = { status: TourStatus, code: str, venue: str, seats: int, ticket: Heard, pass: Heard, hall: Heard }
  type Msg =
    | DoIssue({ tour: str, seats: int })
    | DoPrint_pass({ tour: str })
    | DoOpen_venue({ by: str, seats: int })
  type Ask = NoAsks
  type PlanIn = { code: str, venue: str, seats: int }

  pure val record: RecordDecl = { name: "Tour", status: "status" }
  pure val moves: List[MoveDecl[TourStatus]] = [
    { name: "plan", from: FirstMove },
    { name: "book", from: Statuses([Planned]) },
    { name: "ticket_made", from: Statuses([Booked]) },
    { name: "ticket_turned", from: Statuses([Booked]) },
    { name: "ticket_lost", from: Statuses([Booked]) },
    { name: "pass_made", from: Statuses([Booked]) },
    { name: "pass_turned", from: Statuses([Booked]) },
    { name: "pass_lost", from: Statuses([Booked]) },
    { name: "hall_ready", from: Statuses([Booked]) },
    { name: "hall_turned", from: Statuses([Booked]) },
    { name: "hall_lost", from: Statuses([Booked]) },
  ]
  pure val ticket_paths: Paths = { applied: Some("ticket_made"), failed: Some("ticket_lost"), unknown: Some("ticket_lost"), refused: Some("ticket_turned") }
  pure val pass_paths: Paths = { applied: Some("pass_made"), failed: Some("pass_lost"), unknown: Some("pass_lost"), refused: Some("pass_turned") }
  pure val hall_paths: Paths = { applied: Some("hall_ready"), failed: Some("hall_lost"), unknown: Some("hall_lost"), refused: Some("hall_turned") }

  pure def plan_guard(i: PlanIn, c: Ctx): bool = true
  pure def plan_apply(i: PlanIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Planned, code: i.code, venue: i.venue, seats: i.seats, ticket: Waiting, pass: Waiting, hall: Waiting },
    follow: [],
  }
  // A ticket and a pass, each made under the tour's own id, and the venue, made only if none is there under it.
  pure def book_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def book_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Booked },
    follow: [
      Make({ record: "Ticket", id: own_id(c), msg: DoIssue({ tour: t.code, seats: t.seats }), paths: ticket_paths }),
      Make({ record: "Pass", id: own_id(c), msg: DoPrint_pass({ tour: t.code }), paths: pass_paths }),
      MakeIfMissing({ record: "Venue", id: own_id(c), msg: DoOpen_venue({ by: t.code, seats: t.seats }), paths: hall_paths }),
    ],
  }
  pure def ticket_made_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A tour hears how its ticket's make ended.")
  pure def ticket_made_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, ticket: Made }, follow: [] }
  pure def ticket_turned_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A tour hears how its ticket's make ended.")
  pure def ticket_turned_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, ticket: Turned }, follow: [] }
  pure def ticket_lost_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A tour hears how its ticket's make ended.")
  pure def ticket_lost_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, ticket: Lost }, follow: [] }
  pure def pass_made_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A tour hears how its pass's make ended.")
  pure def pass_made_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, pass: Made }, follow: [] }
  pure def pass_turned_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A tour hears how its pass's make ended.")
  pure def pass_turned_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, pass: Turned }, follow: [] }
  pure def pass_lost_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A tour hears how its pass's make ended.")
  pure def pass_lost_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, pass: Lost }, follow: [] }
  pure def hall_ready_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A tour hears whether its venue stands.")
  pure def hall_ready_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, hall: Made }, follow: [] }
  pure def hall_turned_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A tour hears whether its venue stands.")
  pure def hall_turned_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, hall: Turned }, follow: [] }
  pure def hall_lost_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A tour hears whether its venue stands.")
  pure def hall_lost_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, hall: Lost }, follow: [] }
}

module tours {
  import temper.* from "./temper"
  import venue_record as venue_record
  import ticket_record as ticket_record
  import pass_record as pass_record
  import tour_record as tour_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Venue", moves: ["open_venue", "close_venue"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Ticket", moves: ["issue", "use_ticket"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Pass", moves: ["print_pass", "hand_over"] }), when: Always },
    {
      decide: Permit,
      who: CallerPerson,
      what: MovesOf({
        record: "Tour",
        moves: [
          "plan", "book", "ticket_made", "ticket_turned", "ticket_lost", "pass_made", "pass_turned", "pass_lost", "hall_ready",
          "hall_turned", "hall_lost",
        ],
      }),
      when: Always,
    },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Venue", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Ticket", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Pass", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Tour", fields: AllFields }), when: Always },
  ]
}
