module page_record {
  import temper.* from "./temper"

  type PageId = Id
  type Status = Waiting | Exhausted | Acknowledged | Resolved
  type Row = { status: Status, service: str, summary: str, level: int, handler: Opt[User], note: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type RaiseIn = { service: str, summary: str }
  type ResolveIn = { note: str }

  pure val record: RecordDecl = { name: "Page", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "raise", from: FirstMove },
    { name: "escalate", from: Statuses([Waiting]) },
    { name: "acknowledge", from: Statuses([Waiting, Exhausted]) },
    { name: "resolve", from: Statuses([Acknowledged]) },
  ]

  pure val timers: List[TimerDecl] = [
    { name: "escalation", fires: "escalate", when: WaitFor(minutes(5)) },
  ]

  pure def raise_guard(i: RaiseIn, c: Ctx): bool =
    require(is_person(c) or is_agent(c), "Only someone signed in can raise a page.")
  pure def raise_apply(i: RaiseIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Waiting, service: i.service, summary: i.summary, level: 0, handler: None, note: "" },
    follow: [ArmTimer({ timer: "escalation", input: DoEscalate(Nothing) })],
  }

  pure def escalate_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(t.level < 3, "A page at level 3 no longer escalates.")
  pure def escalate_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: if (t.level + 1 >= 3) Exhausted else Waiting, level: t.level + 1 },
    follow: [ArmTimer({ timer: "escalation", input: DoEscalate(Nothing) })],
  }

  pure def acknowledge_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(is_person(c) or is_agent(c), "Only someone signed in can acknowledge a page.")
  pure def acknowledge_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Acknowledged, handler: Some(acting_for(c)) },
    follow: [CancelTimer("escalation")],
  }

  pure def resolve_guard(t: Row, i: ResolveIn, c: Ctx): bool =
    require(is_person(c), "Only a person can resolve a page.") and
    require(t.handler == Some(acting_for(c)), "Only the handler can resolve this page.")
  pure def resolve_apply(t: Row, i: ResolveIn, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { ...t, status: Resolved, note: i.note }, follow: [] }

  // temper:generated begin
  // temper:generated end
}

module pages {
  import temper.* from "./temper"
  import page_record as page_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Page", moves: ["raise", "acknowledge", "resolve"] }), when: Always },
    { decide: Permit, who: CallerAgent, what: MovesOf({ record: "Page", moves: ["raise", "acknowledge"] }), when: Always },
    { decide: Permit, who: CallerPlatform, what: MovesOf({ record: "Page", moves: ["escalate"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Page", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
