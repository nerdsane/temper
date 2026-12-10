// Founders, written for scenarios/roles_from_records: a role a record gives (S-POLICY-03). An owner writes papers, which
// only an owner or a founder reads, and makes someone a founder by a Founder record naming them. Its moves give and take
// the role founder by the library's follow-on, and each goes on by the path its outcome takes, so the record says where
// its grant stands. It is the shape of a V1 principal record (Automaton Concept's Founder, Australia's Family and
// Friend), as the V1 import carries one over.
module paper_record {
  import temper.* from "./temper"

  type PaperId = Id
  type Phase = Written | Torn
  type Row = { phase: Phase, words: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type WriteIn = { words: str }

  pure val record: RecordDecl = { name: "Paper", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "write", from: FirstMove },
    { name: "tear", from: Statuses([Written]) },
  ]

  pure def write_guard(i: WriteIn, c: Ctx): bool = true
  pure def write_apply(i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Written, words: i.words }, follow: [] }
  pure def tear_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def tear_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Torn }, follow: [] }
}

module founder_record {
  import temper.* from "./temper"

  type FounderId = Id
  type Phase = Giving | Holding | Taking | Gone | Turned
  type Row = { phase: Phase, holder: User }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddIn = { holder: User }

  pure val record: RecordDecl = { name: "Founder", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "add", from: FirstMove },
    { name: "given", from: Statuses([Giving]) },
    { name: "remove", from: Statuses([Holding]) },
    { name: "taken", from: Statuses([Taking]) },
    { name: "restore", from: Statuses([Gone]) },
    { name: "turned", from: Statuses([Giving, Taking]) },
  ]
  pure val giving: Paths = { applied: Some("given"), failed: Some("turned"), unknown: Some("turned"), refused: Some("turned") }
  pure val taking: Paths = { applied: Some("taken"), failed: Some("turned"), unknown: Some("turned"), refused: Some("turned") }

  pure def add_guard(i: AddIn, c: Ctx): bool = true
  pure def add_apply(i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Giving, holder: i.holder },
    follow: [GiveGrant({ holder: i.holder, what: GrantRole("founder"), scope: None, expiry: None, budget: None, paths: giving })],
  }
  pure def given_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A founder holds the role by how its give ended.")
  pure def given_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Holding }, follow: [] }
  pure def remove_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def remove_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, phase: Taking },
    follow: [TakeGrant({ holder: t.holder, what: GrantRole("founder"), scope: None, expiry: None, budget: None, paths: taking })],
  }
  pure def taken_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A founder is gone by how its take ended.")
  pure def taken_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Gone }, follow: [] }
  pure def restore_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def restore_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, phase: Giving },
    follow: [GiveGrant({ holder: t.holder, what: GrantRole("founder"), scope: None, expiry: None, budget: None, paths: giving })],
  }
  pure def turned_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A founder turns by how its grant's change ended.")
  pure def turned_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Turned }, follow: [] }
}

// A seat, written for scenarios/roles_in_order: a record whose moves give, take and give its holder the role founder
// again without waiting for each change to end, so its grants are in flight at once and must reach the app's control
// actor, and end, in the order its moves asked them (S-WORK-05's lane, S-WORK-09). Its place says what it asked last,
// and each change's end counts in `settled` or `missed`, never moving it.
module seat_record {
  import temper.* from "./temper"

  type SeatId = Id
  type Phase = Seated | Unseated
  type Row = { phase: Phase, holder: User, settled: int, missed: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type SeatIn = { holder: User }

  pure val record: RecordDecl = { name: "Seat", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "seat", from: FirstMove },
    { name: "unseat", from: Statuses([Seated]) },
    { name: "reseat", from: Statuses([Unseated]) },
    { name: "settled", from: Statuses([Seated, Unseated]) },
    { name: "missed", from: Statuses([Seated, Unseated]) },
  ]
  pure val ends: Paths = { applied: Some("settled"), failed: Some("missed"), unknown: Some("missed"), refused: Some("missed") }

  pure def seat_guard(i: SeatIn, c: Ctx): bool = true
  pure def seat_apply(i: SeatIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Seated, holder: i.holder, settled: 0, missed: 0 },
    follow: [GiveGrant({ holder: i.holder, what: GrantRole("founder"), scope: None, expiry: None, budget: None, paths: ends })],
  }
  pure def unseat_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def unseat_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, phase: Unseated },
    follow: [TakeGrant({ holder: t.holder, what: GrantRole("founder"), scope: None, expiry: None, budget: None, paths: ends })],
  }
  pure def reseat_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def reseat_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, phase: Seated },
    follow: [GiveGrant({ holder: t.holder, what: GrantRole("founder"), scope: None, expiry: None, budget: None, paths: ends })],
  }
  pure def settled_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A seat's change settles by how it ended.")
  pure def settled_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, settled: t.settled + 1 }, follow: [] }
  pure def missed_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(by_request(c)), "A seat's change misses by how it ended.")
  pure def missed_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, missed: t.missed + 1 }, follow: [] }
}

module founders {
  import temper.* from "./temper"
  import paper_record as paper_record
  import founder_record as founder_record
  import seat_record as seat_record

  // A nominator, for scenarios/roles_refused, may add a Founder record (and take the paths its give's end takes) but
  // holds no change of the app's grants, so the give its add asks is refused where the control actor decides it
  // (S-POLICY-09). It reads papers as a founder does, since admission refuses a move whose maker lacks what the role it
  // gives may do (temper-check's raising check).
  pure val roles: List[str] = ["owner", "founder", "nominator"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: HasRole("owner"), what: MovesOf({ record: "Paper", moves: ["write", "tear"] }), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ReadsOf({ record: "Paper", fields: AllFields }), when: Always },
    { decide: Permit, who: HasRole("founder"), what: ReadsOf({ record: "Paper", fields: AllFields }), when: Always },
    { decide: Permit, who: HasRole("owner"), what: MovesOf({ record: "Founder", moves: ["add", "given", "remove", "taken", "restore", "turned"] }), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ReadsOf({ record: "Founder", fields: AllFields }), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppGiveGrant), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppTakeGrant), when: Always },
    { decide: Permit, who: HasRole("nominator"), what: MovesOf({ record: "Founder", moves: ["add", "given", "turned"] }), when: Always },
    { decide: Permit, who: HasRole("nominator"), what: ReadsOf({ record: "Paper", fields: AllFields }), when: Always },
    { decide: Permit, who: HasRole("owner"), what: MovesOf({ record: "Seat", moves: ["seat", "unseat", "reseat", "settled", "missed"] }), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ReadsOf({ record: "Seat", fields: AllFields }), when: Always },
  ]
}
