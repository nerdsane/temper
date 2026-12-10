module member_record {
  import temper.* from "./temper"

  type MemberId = Id
  type Status = Joined | Told
  type Row = { status: Status, owner: User, email: Personal[str] }
  type Msg = NoMsgs
  type Ask = AskMailer({ email: Personal[str] })
  type JoinIn = { email: str }

  pure val record: RecordDecl = { name: "Member", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "join", from: FirstMove },
    { name: "tell", from: Statuses([Joined, Told]) },
  ]
  pure val marks: List[Mark] = [
    ServerDerived("owner"),
    PersonalTo({ field: "email", owner: "owner" }),
  ]

  pure def join_guard(i: JoinIn, c: Ctx): bool = require(i.email != "", "A member has an email.")
  pure def join_apply(i: JoinIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Joined, owner: person_of(c.principal), email: PersonalValue(i.email) },
    follow: [],
  }
  pure def tell_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def tell_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Told },
    follow: [CallOutside({ destination: "mailer", request: AskMailer({ email: t.email }), paths: no_paths })],
  }
  // temper:generated begin
  // temper:generated end
}

module members {
  import temper.* from "./temper"
  import member_record as member_record

  pure val integrations: List[IntegrationDecl] = [
    Destination({
      name: "mailer", deadline: seconds(5), honours_keys: true, may_carry_personal_data: false,
      keeps_keys_for: Some(whole_days(1)), status_query: Some("/v1/status"), at_most_once: false,
      middleware: None, params: [], keys: [], reach: ReachEndpoint({ scheme: SecureHttp, host: "mailer.example.com", port: 443, path_prefix: "/v1/", streamed: None }),
    }),
  ]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Member", moves: ["join", "tell"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Member", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
