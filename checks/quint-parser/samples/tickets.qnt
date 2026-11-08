// -*- mode: Bluespec; -*-
/// A help desk's tickets: written for checks/49-quint-parser, whose gate holds no one's private app. It
/// says nothing true of any real desk. It is here for the shapes real specs take, whole and in one file.
module tickets {
  const AGENTS: Set[str]
  const MAX_TICKETS: int
  assume enough_tickets = MAX_TICKETS > 0
  assume _ = AGENTS.size() >= 1

  /// What a ticket is doing.
  type Status = Open | Assigned(str) | Waiting({ on: str, since: int }) | Closed
  type Ticket = { id: int, title: str, status: Status, notes: List[str] }
  type Desk = int -> Ticket

  var desk: Desk
  var clock: int
  var last_event: (str, int)

  pure val NOTHING_YET = ("none", 0)
  pure val TITLES = Set("printer", "login", "billing")
  pure def is_open(ticket: Ticket): bool = match ticket.status {
    | Open => true
    | Assigned(_) => true
    | Waiting(_) => true
    | Closed => false
  }
  pure def holder(ticket: Ticket): str = match ticket.status {
    | Assigned(agent) => agent
    | Waiting(reason) => reason.on
    | _ => ""
  }
  pure def open_ids(tickets: Desk): Set[int] =
    tickets.keys().filter(id => is_open(tickets.get(id)))
  pure def with_note(ticket: Ticket, note: str): Ticket =
    { ...ticket, notes: ticket.notes.append(note) }
  def load(agent: str): int = desk.keys().filter(id => holder(desk.get(id)) == agent).size()
  val idle_agents = AGENTS.filter(agent => load(agent) == 0)

  action init = all {
    desk' = Map(),
    clock' = 0,
    last_event' = NOTHING_YET,
  }
  action happened(what: str): bool = all {
    clock' = clock + 1,
    last_event' = (what, clock),
  }
  action open(title: str): bool = {
    val id = desk.keys().size()
    all {
      id < MAX_TICKETS,
      desk' = desk.put(id, { id: id, title: title, status: Open, notes: [] }),
      happened("open"),
    }
  }
  action assign_to(id: int, agent: str): bool = all {
    id.in(desk.keys()),
    desk.get(id).status == Open,
    desk' = desk.setBy(id, ticket => { ...ticket, status: Assigned(agent) }),
    happened("assign"),
  }
  action wait_on(id: int, other: str): bool = all {
    id.in(desk.keys()),
    match desk.get(id).status {
      | Assigned(agent) => agent != other
      | _ => false
    },
    desk' = desk.set(id, with_note({ ...desk.get(id), status: Waiting({ on: other, since: clock }) }, "waiting")),
    happened("wait"),
  }
  action close(id: int): bool = all {
    id.in(open_ids(desk)),
    desk' = desk.setBy(id, ticket => { ...ticket, status: Closed }),
    happened("close"),
  }
  action step = any {
    nondet title = oneOf(TITLES)
    open(title),
    nondet id = oneOf(0.to(MAX_TICKETS - 1))
    nondet agent = oneOf(AGENTS)
    any {
      assign_to(id, agent),
      wait_on(id, agent),
      close(id),
    },
  }

  val ids_match = desk.keys().forall(id => desk.get(id).id == id)
  val a_holder_is_an_agent = open_ids(desk).forall(id => {
    val who = holder(desk.get(id))
    who == "" or who.in(AGENTS)
  })
  val no_more_than_allowed = desk.keys().size() <= MAX_TICKETS and clock >= 0
  temporal every_ticket_ends = desk.keys().forall(id => always(eventually(not(is_open(desk.get(id))))))
  temporal steps_are_fair = weakFair(step, (desk, clock, last_event))
}

module busy_desk {
  import tickets(AGENTS = Set("ana", "bo"), MAX_TICKETS = 3) as desk from "./tickets"
  import tickets(AGENTS = Set("ana"), MAX_TICKETS = 1).* from "./tickets"
  export desk.*

  /// Open two, close one.
  run opens_and_closes = desk::init
    .then(desk::open("login"))
    .then(desk::open("printer"))
    .then(desk::assign_to(1, "bo"))
    .then(desk::close(0))
    .then(all {
      assert(desk::clock == 4),
      desk::desk' = desk::desk,
      desk::clock' = desk::clock,
      desk::last_event' = desk::last_event,
    })
  run a_full_desk_refuses = desk::init
    .then(3.reps(_ => desk::open("billing")))
    .then(desk::open("one too many"))
    .fail()
}
