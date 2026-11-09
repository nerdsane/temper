//! Byte for byte the file scenarios/kernel/quint-apps/texts/shelves.qnt.

pub const TEXT: &str = r####"// A shop's shelves, written for scenarios/kernel/quint-apps: two rows compared whole, in a guard and in a rule across moves, which Quint
// reads as their declared fields. It says nothing true of any real shop.
module shelf_record {
  import temper.* from "./temper"

  type ShelfId = Id
  type ShelfStatus = InUse | Retired
  type Row = { status: ShelfStatus, label: str, slots: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type PutUpIn = { label: str, slots: int }
  type RelabelIn = { label: str }

  pure val record: RecordDecl = { name: "Shelf", status: "status" }
  pure val moves: List[MoveDecl[ShelfStatus]] = [
    { name: "put_up", from: FirstMove },
    { name: "relabel", from: Statuses([InUse]) },
    { name: "retire", from: Statuses([InUse]) },
  ]

  pure def put_up_guard(i: PutUpIn, c: Ctx): bool = require(i.slots > 0, "A shelf has a slot.")
  pure def put_up_apply(i: PutUpIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: InUse, label: i.label, slots: i.slots },
    follow: [],
  }
  /// A label that changes nothing is refused, by what the shelf would be against what it is.
  pure def relabel_guard(t: Row, i: RelabelIn, c: Ctx): bool = require({ ...t, label: i.label } != t, "A new label changes something.")
  pure def relabel_apply(t: Row, i: RelabelIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, label: i.label }, follow: [] }
  pure def retire_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def retire_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Retired }, follow: [] }

  /// Retiring a shelf changes nothing else about it.
  pure def retiring_changes_nothing_else(b: Row, a: Row): bool =
    step_rule(a.status == Retired implies a == { ...b, status: Retired }, "Retiring a shelf changes nothing else.")
  // temper:generated begin
  type Do =
    | DoPut_up(PutUpIn)
    | DoRelabel(RelabelIn)
    | DoRetire(NoInput)
  var shelf_record_rows: ShelfId -> Row
  var shelf_record_out: List[Follow[Do, Msg, Ask]]
  action shelf_record_init: bool = all {
    shelf_record_rows' = Map(),
    shelf_record_out' = [],
  }
  action shelf_record_keep: bool = all {
    shelf_record_rows' = shelf_record_rows,
    shelf_record_out' = [],
  }
  action do_put_up(id: ShelfId, i: PutUpIn, c: Ctx): bool = {
    all {
      not(shelf_record_rows.keys().contains(id)),
      put_up_guard(i, c),
      shelf_record_rows' = shelf_record_rows.put(id, put_up_apply(i, c).next),
      shelf_record_out' = put_up_apply(i, c).follow,
    }
  }
  action do_relabel(id: ShelfId, i: RelabelIn, c: Ctx): bool = {
    all {
      shelf_record_rows.keys().contains(id),
      Set(InUse).contains(shelf_record_rows.get(id).status),
      relabel_guard(shelf_record_rows.get(id), i, c),
      shelf_record_rows' = shelf_record_rows.put(id, relabel_apply(shelf_record_rows.get(id), i, c).next),
      shelf_record_out' = relabel_apply(shelf_record_rows.get(id), i, c).follow,
    }
  }
  action do_retire(id: ShelfId, i: NoInput, c: Ctx): bool = {
    all {
      shelf_record_rows.keys().contains(id),
      Set(InUse).contains(shelf_record_rows.get(id).status),
      retire_guard(shelf_record_rows.get(id), i, c),
      shelf_record_rows' = shelf_record_rows.put(id, retire_apply(shelf_record_rows.get(id), i, c).next),
      shelf_record_out' = retire_apply(shelf_record_rows.get(id), i, c).follow,
    }
  }
  action shelf_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_label = oneOf(Set("a", "b")) nondet k_slots = oneOf(Set(0, 1)) do_put_up(id, { label: k_label, slots: k_slots, }, c) },
      { nondet k_label = oneOf(Set("a", "b")) do_relabel(id, { label: k_label, }, c) },
      { do_retire(id, Nothing, c) },
    }
  }
  // temper:generated end
}

module shelves {
  import temper.* from "./temper"
  import shelf_record as shelf_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Shelf", moves: ["put_up", "relabel", "retire"] }), when: Always },
  ]
  // temper:generated begin
  var now: Time
  action init: bool = all {
    now' = wrapper_start,
    shelf_record::shelf_record_init,
  }
  action step: bool = {
    nondet principal = oneOf(wrapper_people)
    val c: Ctx = { now: now, principal: principal, cause: ByRequest }
    all {
      now' = after(now, seconds(1)),
      any {
        all {
          shelf_record::shelf_record_step(c),
        },
      },
    }
  }
  // temper:generated end
}
"####;
