// Eight kinds of record, each added and then bumped, so asks spread over many actors of many types. For checks/85-vacuity-and-seeds.
module bolt_record {
  import temper.* from "./temper"

  type BoltId = Id
  type BoltStatus = | Kept
  type Row = { status: BoltStatus, level: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddIn = { level: int }

  pure val record: RecordDecl = { name: "Bolt", status: "status" }
  pure val moves: List[MoveDecl[BoltStatus]] = [
    { name: "add", from: FirstMove },
    { name: "bump", from: Statuses([Kept]) },
  ]

  pure def add_guard(i: AddIn, c: Ctx): bool = require(i.level >= 0, "A bolt is added at a level of zero or more.")
  pure def add_apply(i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Kept, level: i.level }, follow: [] }
  pure def bump_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def bump_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, level: t.level + 1 }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module cog_record {
  import temper.* from "./temper"

  type CogId = Id
  type CogStatus = | Kept
  type Row = { status: CogStatus, level: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddIn = { level: int }

  pure val record: RecordDecl = { name: "Cog", status: "status" }
  pure val moves: List[MoveDecl[CogStatus]] = [
    { name: "add", from: FirstMove },
    { name: "bump", from: Statuses([Kept]) },
  ]

  pure def add_guard(i: AddIn, c: Ctx): bool = require(i.level >= 0, "A cog is added at a level of zero or more.")
  pure def add_apply(i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Kept, level: i.level }, follow: [] }
  pure def bump_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def bump_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, level: t.level + 1 }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module gear_record {
  import temper.* from "./temper"

  type GearId = Id
  type GearStatus = | Kept
  type Row = { status: GearStatus, level: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddIn = { level: int }

  pure val record: RecordDecl = { name: "Gear", status: "status" }
  pure val moves: List[MoveDecl[GearStatus]] = [
    { name: "add", from: FirstMove },
    { name: "bump", from: Statuses([Kept]) },
  ]

  pure def add_guard(i: AddIn, c: Ctx): bool = require(i.level >= 0, "A gear is added at a level of zero or more.")
  pure def add_apply(i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Kept, level: i.level }, follow: [] }
  pure def bump_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def bump_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, level: t.level + 1 }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module hinge_record {
  import temper.* from "./temper"

  type HingeId = Id
  type HingeStatus = | Kept
  type Row = { status: HingeStatus, level: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddIn = { level: int }

  pure val record: RecordDecl = { name: "Hinge", status: "status" }
  pure val moves: List[MoveDecl[HingeStatus]] = [
    { name: "add", from: FirstMove },
    { name: "bump", from: Statuses([Kept]) },
  ]

  pure def add_guard(i: AddIn, c: Ctx): bool = require(i.level >= 0, "A hinge is added at a level of zero or more.")
  pure def add_apply(i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Kept, level: i.level }, follow: [] }
  pure def bump_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def bump_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, level: t.level + 1 }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module latch_record {
  import temper.* from "./temper"

  type LatchId = Id
  type LatchStatus = | Kept
  type Row = { status: LatchStatus, level: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddIn = { level: int }

  pure val record: RecordDecl = { name: "Latch", status: "status" }
  pure val moves: List[MoveDecl[LatchStatus]] = [
    { name: "add", from: FirstMove },
    { name: "bump", from: Statuses([Kept]) },
  ]

  pure def add_guard(i: AddIn, c: Ctx): bool = require(i.level >= 0, "A latch is added at a level of zero or more.")
  pure def add_apply(i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Kept, level: i.level }, follow: [] }
  pure def bump_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def bump_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, level: t.level + 1 }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module pin_record {
  import temper.* from "./temper"

  type PinId = Id
  type PinStatus = | Kept
  type Row = { status: PinStatus, level: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddIn = { level: int }

  pure val record: RecordDecl = { name: "Pin", status: "status" }
  pure val moves: List[MoveDecl[PinStatus]] = [
    { name: "add", from: FirstMove },
    { name: "bump", from: Statuses([Kept]) },
  ]

  pure def add_guard(i: AddIn, c: Ctx): bool = require(i.level >= 0, "A pin is added at a level of zero or more.")
  pure def add_apply(i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Kept, level: i.level }, follow: [] }
  pure def bump_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def bump_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, level: t.level + 1 }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module rivet_record {
  import temper.* from "./temper"

  type RivetId = Id
  type RivetStatus = | Kept
  type Row = { status: RivetStatus, level: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddIn = { level: int }

  pure val record: RecordDecl = { name: "Rivet", status: "status" }
  pure val moves: List[MoveDecl[RivetStatus]] = [
    { name: "add", from: FirstMove },
    { name: "bump", from: Statuses([Kept]) },
  ]

  pure def add_guard(i: AddIn, c: Ctx): bool = require(i.level >= 0, "A rivet is added at a level of zero or more.")
  pure def add_apply(i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Kept, level: i.level }, follow: [] }
  pure def bump_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def bump_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, level: t.level + 1 }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module spring_record {
  import temper.* from "./temper"

  type SpringId = Id
  type SpringStatus = | Kept
  type Row = { status: SpringStatus, level: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddIn = { level: int }

  pure val record: RecordDecl = { name: "Spring", status: "status" }
  pure val moves: List[MoveDecl[SpringStatus]] = [
    { name: "add", from: FirstMove },
    { name: "bump", from: Statuses([Kept]) },
  ]

  pure def add_guard(i: AddIn, c: Ctx): bool = require(i.level >= 0, "A spring is added at a level of zero or more.")
  pure def add_apply(i: AddIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Kept, level: i.level }, follow: [] }
  pure def bump_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def bump_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, level: t.level + 1 }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module parts {
  import temper.* from "./temper"
  import bolt_record as bolt_record
  import cog_record as cog_record
  import gear_record as gear_record
  import hinge_record as hinge_record
  import latch_record as latch_record
  import pin_record as pin_record
  import rivet_record as rivet_record
  import spring_record as spring_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Bolt", moves: ["add", "bump"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Cog", moves: ["add", "bump"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Gear", moves: ["add", "bump"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Hinge", moves: ["add", "bump"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Latch", moves: ["add", "bump"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Pin", moves: ["add", "bump"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Rivet", moves: ["add", "bump"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Spring", moves: ["add", "bump"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
