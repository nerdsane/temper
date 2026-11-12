// An errand and the desk it is sent to, written for scenarios/kernel/quint-apps and docs/first-run: real Quint through the one
// loader, on the real machine. It says nothing true of any real office. A desk is an actor of its own and an errand another, so an
// errand reaches a desk only by a message, whose end comes back to the errand on the path it declares. A desk tidies itself by a
// timer of its own, which comes due with nothing asking.
module desk_record {
  import temper.* from "./temper"

  type DeskId = Id
  type DeskStatus = Open | Shut
  type Row = { status: DeskStatus, taken: int, last_from: str, tidied: bool }
  type Msg = NoMsgs
  type Ask = NoAsks
  type TakeIn = { from: str }

  pure val record: RecordDecl = { name: "Desk", status: "status" }
  pure val moves: List[MoveDecl[DeskStatus]] = [
    { name: "open_desk", from: FirstMove },
    { name: "take", from: Statuses([Open]) },
    { name: "tidy", from: Statuses([Open]) },
    { name: "shut", from: Statuses([Open]) },
  ]
  pure val timers: List[TimerDecl] = [
    { name: "tidying", fires: "tidy", when: WaitFor(seconds(20)) },
  ]

  pure def open_desk_guard(i: NoInput, c: Ctx): bool = true
  pure def open_desk_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Open, taken: 0, last_from: "", tidied: false },
    follow: [ArmTimer({ timer: "tidying", input: DoTidy(Nothing) })],
  }
  pure def take_guard(t: Row, i: TakeIn, c: Ctx): bool = require(by_message(c), "A desk takes an errand by a message.")
  pure def take_apply(t: Row, i: TakeIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, taken: t.taken + 1, last_from: i.from }, follow: [] }
  pure def tidy_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "A desk tidies by its timer.")
  pure def tidy_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, tidied: true }, follow: [] }
  pure def shut_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def shut_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Shut }, follow: [] }
  // temper:generated begin
  type Do =
    | DoOpen_desk(NoInput)
    | DoTake(TakeIn)
    | DoTidy(NoInput)
    | DoShut(NoInput)
  var desk_record_rows: DeskId -> Row
  var desk_record_out: List[Follow[Do, Msg, Ask]]
  action desk_record_init: bool = all {
    desk_record_rows' = Map(),
    desk_record_out' = [],
  }
  action desk_record_keep: bool = all {
    desk_record_rows' = desk_record_rows,
    desk_record_out' = [],
  }
  action do_open_desk(id: DeskId, i: NoInput, c: Ctx): bool = {
    all {
      not(desk_record_rows.keys().contains(id)),
      open_desk_guard(i, c),
      desk_record_rows' = desk_record_rows.put(id, open_desk_apply(i, c).next),
      desk_record_out' = open_desk_apply(i, c).follow,
    }
  }
  action do_take(id: DeskId, i: TakeIn, c: Ctx): bool = {
    all {
      desk_record_rows.keys().contains(id),
      Set(Open).contains(desk_record_rows.get(id).status),
      take_guard(desk_record_rows.get(id), i, c),
      desk_record_rows' = desk_record_rows.put(id, take_apply(desk_record_rows.get(id), i, c).next),
      desk_record_out' = take_apply(desk_record_rows.get(id), i, c).follow,
    }
  }
  action do_tidy(id: DeskId, i: NoInput, c: Ctx): bool = {
    all {
      desk_record_rows.keys().contains(id),
      Set(Open).contains(desk_record_rows.get(id).status),
      tidy_guard(desk_record_rows.get(id), i, c),
      desk_record_rows' = desk_record_rows.put(id, tidy_apply(desk_record_rows.get(id), i, c).next),
      desk_record_out' = tidy_apply(desk_record_rows.get(id), i, c).follow,
    }
  }
  action do_shut(id: DeskId, i: NoInput, c: Ctx): bool = {
    all {
      desk_record_rows.keys().contains(id),
      Set(Open).contains(desk_record_rows.get(id).status),
      shut_guard(desk_record_rows.get(id), i, c),
      desk_record_rows' = desk_record_rows.put(id, shut_apply(desk_record_rows.get(id), i, c).next),
      desk_record_out' = shut_apply(desk_record_rows.get(id), i, c).follow,
    }
  }
  action desk_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { do_open_desk(id, Nothing, c) },
      { nondet k_from = oneOf(Set("a", "b")) do_take(id, { from: k_from, }, c) },
      { do_tidy(id, Nothing, c) },
      { do_shut(id, Nothing, c) },
    }
  }
  // temper:generated end
}

module errand_record {
  import temper.* from "./temper"
  import desk_record as desk_record

  type ErrandId = Id
  type ErrandStatus = Sent | Landed | Turned
  type Row = { status: ErrandStatus, desk: desk_record::DeskId }
  // A message is the move it asks of the desk, named as the desk's generated `Do` names it. Quint keeps one name for each
  // variant across a file's modules, so this sum is the desk's whole `Do`: with fewer variants, `DoTake` would read as the
  // desk's and its type as no `Msg`. The loader reads what each send names, never this type.
  type Msg = DoOpen_desk(NoInput) | DoTake({ from: str }) | DoTidy(NoInput) | DoShut(NoInput)
  type Ask = NoAsks
  type SendIn = { desk: desk_record::DeskId }

  pure val record: RecordDecl = { name: "Errand", status: "status" }
  pure val moves: List[MoveDecl[ErrandStatus]] = [
    { name: "send", from: FirstMove },
    { name: "landed", from: Statuses([Sent]) },
    { name: "turned", from: Statuses([Sent]) },
  ]
  pure val ended: Paths = { applied: Some("landed"), failed: Some("turned"), unknown: Some("turned"), refused: Some("turned") }

  pure def send_guard(i: SendIn, c: Ctx): bool = true
  pure def send_apply(i: SendIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Sent, desk: i.desk },
    follow: [SendToRecord({ to: i.desk, msg: DoTake({ from: "an errand" }), paths: ended })],
  }
  pure def landed_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "An errand lands by how its message ended.")
  pure def landed_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Landed }, follow: [] }
  pure def turned_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "An errand turns back by how its message ended.")
  pure def turned_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Turned }, follow: [] }
  // temper:generated begin
  type Do =
    | DoSend(SendIn)
    | DoLanded(NoInput)
    | DoTurned(NoInput)
  var errand_record_rows: ErrandId -> Row
  var errand_record_out: List[Follow[Do, Msg, Ask]]
  action errand_record_init: bool = all {
    errand_record_rows' = Map(),
    errand_record_out' = [],
  }
  action errand_record_keep: bool = all {
    errand_record_rows' = errand_record_rows,
    errand_record_out' = [],
  }
  action do_send(id: ErrandId, i: SendIn, c: Ctx): bool = {
    all {
      not(errand_record_rows.keys().contains(id)),
      send_guard(i, c),
      errand_record_rows' = errand_record_rows.put(id, send_apply(i, c).next),
      errand_record_out' = send_apply(i, c).follow,
    }
  }
  action do_landed(id: ErrandId, i: NoInput, c: Ctx): bool = {
    all {
      errand_record_rows.keys().contains(id),
      Set(Sent).contains(errand_record_rows.get(id).status),
      landed_guard(errand_record_rows.get(id), i, c),
      errand_record_rows' = errand_record_rows.put(id, landed_apply(errand_record_rows.get(id), i, c).next),
      errand_record_out' = landed_apply(errand_record_rows.get(id), i, c).follow,
    }
  }
  action do_turned(id: ErrandId, i: NoInput, c: Ctx): bool = {
    all {
      errand_record_rows.keys().contains(id),
      Set(Sent).contains(errand_record_rows.get(id).status),
      turned_guard(errand_record_rows.get(id), i, c),
      errand_record_rows' = errand_record_rows.put(id, turned_apply(errand_record_rows.get(id), i, c).next),
      errand_record_out' = turned_apply(errand_record_rows.get(id), i, c).follow,
    }
  }
  action errand_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_desk = oneOf(wrapper_ids) do_send(id, { desk: k_desk, }, c) },
      { do_landed(id, Nothing, c) },
      { do_turned(id, Nothing, c) },
    }
  }
  // temper:generated end
}

module errands {
  import temper.* from "./temper"
  import desk_record as desk_record
  import errand_record as errand_record

  pure val roles: List[str] = ["owner"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppPropose), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppDeploy), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppGiveGrant), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppTakeGrant), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Desk", moves: ["open_desk", "take", "tidy", "shut"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Errand", moves: ["send", "landed", "turned"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Desk", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Errand", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  var now: Time
  action init: bool = all {
    now' = wrapper_start,
    desk_record::desk_record_init,
    errand_record::errand_record_init,
  }
  action step: bool = {
    nondet principal = oneOf(wrapper_people)
    val c: Ctx = { now: now, principal: principal, cause: ByRequest }
    all {
      now' = after(now, seconds(1)),
      any {
        all {
          desk_record::desk_record_step(c),
          errand_record::errand_record_keep,
        },
        all {
          errand_record::errand_record_step(c),
          desk_record::desk_record_keep,
        },
      },
    }
  }
  // temper:generated end
}
