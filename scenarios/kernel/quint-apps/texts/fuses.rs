//! Byte for byte the file scenarios/kernel/quint-apps/texts/fuses.qnt.

pub const TEXT: &str = r####"// Fuses, written for scenarios/kernel/quint-apps: a timer's fire arms another timer from a field of its record, which can be too far off
// for any host to set, so that every delivery of the first fails until the host gives up on it. It says nothing true of any real fuse.
module fuse_record {
  import temper.* from "./temper"

  type FuseId = Id
  type FuseStatus = Lit | Burning | Spent
  type Row = { status: FuseStatus, length: Millis }
  type Msg = NoMsgs
  type Ask = NoAsks
  type LightIn = { length: Millis }

  pure val record: RecordDecl = { name: "Fuse", status: "status" }
  pure val moves: List[MoveDecl[FuseStatus]] = [
    { name: "light", from: FirstMove },
    { name: "burn", from: Statuses([Lit]) },
    { name: "go_off", from: Statuses([Burning]) },
  ]
  pure val timers: List[TimerDecl] = [
    { name: "spark", fires: "burn", when: WaitFor(seconds(1)) },
    { name: "far_end", fires: "go_off", when: WaitFromRecord },
  ]

  pure def far_end_wait(t: Row): Millis = t.length

  pure def light_guard(i: LightIn, c: Ctx): bool = require(i.length > milliseconds(0), "A fuse has a length.")
  pure def light_apply(i: LightIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Lit, length: i.length },
    follow: [ArmTimer({ timer: "spark", input: DoBurn(Nothing) })],
  }
  pure def burn_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "Only the spark lights the far end.")
  pure def burn_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Burning },
    follow: [ArmTimer({ timer: "far_end", input: DoGo_off(Nothing) })],
  }
  pure def go_off_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "Only the far end goes off.")
  pure def go_off_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Spent }, follow: [] }
  // temper:generated begin
  type Do =
    | DoLight(LightIn)
    | DoBurn(NoInput)
    | DoGo_off(NoInput)
  var fuse_record_rows: FuseId -> Row
  var fuse_record_out: List[Follow[Do, Msg, Ask]]
  action fuse_record_init: bool = all {
    fuse_record_rows' = Map(),
    fuse_record_out' = [],
  }
  action fuse_record_keep: bool = all {
    fuse_record_rows' = fuse_record_rows,
    fuse_record_out' = [],
  }
  action do_light(id: FuseId, i: LightIn, c: Ctx): bool = {
    all {
      not(fuse_record_rows.keys().contains(id)),
      light_guard(i, c),
      fuse_record_rows' = fuse_record_rows.put(id, light_apply(i, c).next),
      fuse_record_out' = light_apply(i, c).follow,
    }
  }
  action do_burn(id: FuseId, i: NoInput, c: Ctx): bool = {
    all {
      fuse_record_rows.keys().contains(id),
      Set(Lit).contains(fuse_record_rows.get(id).status),
      burn_guard(fuse_record_rows.get(id), i, c),
      fuse_record_rows' = fuse_record_rows.put(id, burn_apply(fuse_record_rows.get(id), i, c).next),
      fuse_record_out' = burn_apply(fuse_record_rows.get(id), i, c).follow,
    }
  }
  action do_go_off(id: FuseId, i: NoInput, c: Ctx): bool = {
    all {
      fuse_record_rows.keys().contains(id),
      Set(Burning).contains(fuse_record_rows.get(id).status),
      go_off_guard(fuse_record_rows.get(id), i, c),
      fuse_record_rows' = fuse_record_rows.put(id, go_off_apply(fuse_record_rows.get(id), i, c).next),
      fuse_record_out' = go_off_apply(fuse_record_rows.get(id), i, c).follow,
    }
  }
  action fuse_record_step(c: Ctx): bool = {
    nondet id = oneOf(wrapper_ids)
    any {
      { nondet k_length = oneOf(wrapper_spans) do_light(id, { length: k_length, }, c) },
      { do_burn(id, Nothing, c) },
      { do_go_off(id, Nothing, c) },
    }
  }
  // temper:generated end
}

module fuses {
  import temper.* from "./temper"
  import fuse_record as fuse_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Fuse", moves: ["light", "burn", "go_off"] }), when: Always },
  ]
  // temper:generated begin
  var now: Time
  action init: bool = all {
    now' = wrapper_start,
    fuse_record::fuse_record_init,
  }
  action step: bool = {
    nondet principal = oneOf(wrapper_people)
    val c: Ctx = { now: now, principal: principal, cause: ByRequest }
    all {
      now' = after(now, seconds(1)),
      any {
        all {
          fuse_record::fuse_record_step(c),
        },
      },
    }
  }
  // temper:generated end
}
"####;
