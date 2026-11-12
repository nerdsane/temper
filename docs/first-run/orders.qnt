module order_record {
  import temper.* from "./temper"

  type OrderId = Id
  type Phase = Open | Paid
  type Row = { phase: Phase, label: str, total: int, due: Time }
  type Msg = NoMsgs
  type Ask = NoAsks
  type PlaceIn = { label: str, total: int, due: Time }
  type AdjustIn = { total: int }

  pure val record: RecordDecl = { name: "Order", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "place", from: FirstMove },
    { name: "adjust", from: Statuses([Open]) },
    { name: "pay", from: Statuses([Open]) },
  ]
  pure val marks: List[Mark] = [KeepsTextForm("total")]

  pure def place_guard(i: PlaceIn, c: Ctx): bool = true
  pure def place_apply(i: PlaceIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Open, label: i.label, total: i.total, due: i.due }, follow: [] }
  pure def adjust_guard(t: Row, i: AdjustIn, c: Ctx): bool = true
  pure def adjust_apply(t: Row, i: AdjustIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, total: i.total }, follow: [] }
  pure def pay_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def pay_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Paid }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module customer_record {
  import temper.* from "./temper"

  type CustomerId = Id
  type Phase = | Standing
  type Row = { phase: Phase, email: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type SignUpIn = { email: str }

  pure val record: RecordDecl = { name: "Customer", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [{ name: "sign_up", from: FirstMove }]
  pure val marks: List[Mark] = [AlternateId({ name: "by_email", fields: ["email"] })]

  pure def sign_up_guard(i: SignUpIn, c: Ctx): bool = true
  pure def sign_up_apply(i: SignUpIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Standing, email: i.email }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module orders {
  import temper.* from "./temper"
  import order_record as order_record
  import customer_record as customer_record

  pure val roles: List[str] = ["owner"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppPropose), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppDeploy), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppGiveGrant), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppTakeGrant), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Order", moves: ["place", "adjust", "pay"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Order", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Customer", moves: ["sign_up"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Customer", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerAgent, what: MovesOf({ record: "Order", moves: ["adjust", "pay"] }), when: Always },
    { decide: Forbid, who: CallerAgent, what: MovesOf({ record: "Order", moves: ["pay"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
