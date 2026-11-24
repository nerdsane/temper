// docs/app-sim's helpers app: chores a person posts and an agent of the kind "helper" tidies for them. Only a helper
// tidies and only a person finishes, so checks/44-app-sim holds the app runner's callers to a node's: a person, an agent
// of each kind, and an agent of no kind, each acting for the person whose grants it holds.
module chore_record {
  import temper.* from "./temper"

  type ChoreId = Id
  type Phase = Open | Done
  type Row = { phase: Phase, says: str, by: User }
  type Msg = NoMsgs
  type Ask = NoAsks
  type SayIn = { says: str }

  pure val record: RecordDecl = { name: "Chore", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "post", from: FirstMove },
    { name: "tidy", from: Statuses([Open]) },
    { name: "finish", from: Statuses([Open]) },
  ]

  pure def post_guard(i: SayIn, c: Ctx): bool = true
  pure def post_apply(i: SayIn, c: Ctx): Move[Row, Do, Msg, Ask] =
    { next: { phase: Open, says: i.says, by: acting_for(c) }, follow: [] }
  pure def tidy_guard(t: Row, i: SayIn, c: Ctx): bool = true
  pure def tidy_apply(t: Row, i: SayIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, says: i.says }, follow: [] }
  pure def finish_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def finish_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Done }, follow: [] }
  // temper:generated begin
  type Do =
    | DoPost(SayIn)
    | DoTidy(SayIn)
    | DoFinish(NoInput)
  var chore_record_rows: ChoreId -> Row
  var chore_record_out: List[Follow[Do, Msg, Ask]]
  action chore_record_init: bool = all {
    chore_record_rows' = Map(),
    chore_record_out' = [],
  }
  action chore_record_keep: bool = all {
    chore_record_rows' = chore_record_rows,
    chore_record_out' = [],
  }
  action do_post(id: ChoreId, i: SayIn, c: Ctx): bool = {
    all {
      not(chore_record_rows.keys().contains(id)),
      post_guard(i, c),
      chore_record_rows' = chore_record_rows.put(id, post_apply(i, c).next),
      chore_record_out' = post_apply(i, c).follow,
    }
  }
  action do_tidy(id: ChoreId, i: SayIn, c: Ctx): bool = {
    all {
      chore_record_rows.keys().contains(id),
      Set(Open).contains(chore_record_rows.get(id).phase),
      tidy_guard(chore_record_rows.get(id), i, c),
      chore_record_rows' = chore_record_rows.put(id, tidy_apply(chore_record_rows.get(id), i, c).next),
      chore_record_out' = tidy_apply(chore_record_rows.get(id), i, c).follow,
    }
  }
  action do_finish(id: ChoreId, i: NoInput, c: Ctx): bool = {
    all {
      chore_record_rows.keys().contains(id),
      Set(Open).contains(chore_record_rows.get(id).phase),
      finish_guard(chore_record_rows.get(id), i, c),
      chore_record_rows' = chore_record_rows.put(id, finish_apply(chore_record_rows.get(id), i, c).next),
      chore_record_out' = finish_apply(chore_record_rows.get(id), i, c).follow,
    }
  }
  action chore_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_says = oneOf(Set("a", "b")) do_post(id, { says: k_says, }, c) },
      { nondet k_says = oneOf(Set("a", "b")) do_tidy(id, { says: k_says, }, c) },
      { do_finish(id, Nothing, c) },
    }
  }
  // temper:generated end
}

module helpers {
  import temper.* from "./temper"
  import chore_record as chore_record

  pure val roles: List[str] = ["owner"]
  pure val agent_kinds: List[str] = ["helper", "scraper"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppPropose), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppDeploy), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppGiveGrant), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppTakeGrant), when: Always },
    { decide: Permit, who: HasRole("owner"), what: MovesOf({ record: "Chore", moves: ["post"] }), when: Always },
    { decide: Permit, who: CallerAgentOfKind("helper"), what: MovesOf({ record: "Chore", moves: ["tidy"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Chore", moves: ["finish"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Chore", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerAgent, what: ReadsOf({ record: "Chore", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  var now: Time
  action init: bool = all {
    now' = wrapper_start,
    chore_record::chore_record_init,
  }
  action step: bool = {
    nondet principal = oneOf(wrapper_people_of(Set("helper", "scraper")))
    val c: Ctx = { now: now, principal: principal, cause: ByRequest }
    all {
      now' = after(now, seconds(1)),
      any {
        all {
          chore_record::chore_record_step(c),
        },
      },
    }
  }
  // temper:generated end
}
