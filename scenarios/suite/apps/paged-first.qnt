// The first version of a person's own pager in scenarios/lists/evolved_module.rs: the page of pager.qnt with no door and no
// module, whose one move only records the ask, and whose people may also propose and deploy a version of it and read its
// proposals, so a second can go live at all. Its second version is evolved-pager.qnt, pager.qnt's page over this one, which
// adds the keeper's door and the calling module pager.rs, so a node that took this one up must load that one's module.
module page_record {
  import temper.* from "./temper"

  type PageId = Id
  type Phase = | Asked
  type Row = { phase: Phase, path: str, status: int, asked: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AskIn = { path: str }

  pure val record: RecordDecl = { name: "Page", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "ask", from: FirstMove },
  ]

  pure def ask_guard(i: AskIn, c: Ctx): bool = true
  pure def ask_apply(i: AskIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Asked, path: i.path, status: 0, asked: 1 },
    follow: [],
  }
  // temper:generated begin
  // temper:generated end
}

module pager {
  import temper.* from "./temper"
  import page_record as page_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Page", moves: ["ask"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Page", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppPropose), when: Always },
    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppDeploy), when: Always },
    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppReadProposals), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
