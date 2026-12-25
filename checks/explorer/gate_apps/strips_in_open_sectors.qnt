// An app for the install gate's rules over every child with its parent, written for checks/82-proof-budget: a sector
// opens, and add_strip puts a held strip under it only while it is open. The rule climbs from each strip to its sector
// by parent_of, so it is one actor's (S-COMMIT-04), and it is proven only where the solver knows that the parent of
// child_id(sector, part) is that sector. Given a close move as well, a strip is held in a closed sector and the rule is
// false.
module strip_record {
  import temper.* from "./temper"

  type StripId = Id
  type Status = Held | Free
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Strip", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "release", from: Statuses([Held]) }]
  pure val marks: List[Mark] = [ChildOf("Sector")]

  pure def release_guard(v: View, i: NoInput, c: Ctx): bool = true
  pure def release_apply(v: View, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...v.self, status: Free }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module sector_record {
  import temper.* from "./temper"
  import strip_record as strip_record

  type SectorId = Id
  type Status = Open | Closed
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks
  type PartIn = { part: str }

  pure val record: RecordDecl = { name: "Sector", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open", from: FirstMove },
    { name: "add_strip", from: Statuses([Open]) },
  ]

  pure def open_guard(i: NoInput, c: Ctx): bool = true
  pure def open_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Open }, follow: [] }
  pure def add_strip_guard(v: View, i: PartIn, c: Ctx): bool = and {
    require(i.part != "", "A strip has a part."),
    require(not(v.strip_record_rows.keys().contains(child_id(v.id, i.part))), "It is a new strip."),
  }
  pure def add_strip_apply(v: View, i: PartIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: { ...v, strip_record_rows: v.strip_record_rows.put(child_id(v.id, i.part), { status: strip_record::Held }) },
    follow: [],
  }
  // temper:generated begin
  // temper:generated end
}

module sectors {
  import temper.* from "./temper"
  import strip_record as strip_record
  import sector_record as sector_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Sector", moves: ["open", "add_strip"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Strip", moves: ["release"] }), when: Always },
  ]

  /// Every held strip's sector is open, read from the strip by its parent's id.
  val held_in_an_open_sector: bool = rule(
    strip_record::strip_record_rows.keys().forall(c =>
      sector_record::sector_record_rows.keys().contains(parent_of(c)) implies (
        strip_record::strip_record_rows.get(c).status == strip_record::Held
          implies sector_record::sector_record_rows.get(parent_of(c)).status == sector_record::Open
      )
    ),
    "A held strip's sector is open."
  )
  // temper:generated begin
  // temper:generated end
}
