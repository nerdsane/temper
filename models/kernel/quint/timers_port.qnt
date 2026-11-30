// -*- mode: Bluespec; -*-
/// A step-for-step port of ../stateright/timers/src/model.rs, for COMPARISON.md only: the same
/// steps, the same state and the same fields, so that both checkers walk one state graph and
/// must count the same states. timers.qnt is the model; it was written from the protocol alone.
module timers_port {
  /// The first node's clock offset is 1, the last node's is -1 if it runs behind, any other's 0.
  const NODE_COUNT: int
  const LAST_NODE_RUNS_BEHIND: bool
  /// Which client moves, as the Stateright model's sizes list them.
  const WORKLOAD: str
  const MAX_CRASHES: int
  const MAX_STEALS: int
  const MAX_UNLOADS: int
  const MAX_FAILURES: int
  const LAST_TIME: int

  type Option[a] = Some(a) | Nothing
  type Role = Follower | Recovering | Holder
  type Move =
    | Arm(int)
    | Cancel(int)
    | Replace({ arming: int, due: int })
    | Fire(int)
    | GiveUp(int)
  type Record = {
    key: Option[int], move: Move, next: Option[int], at: int, epoch: int, spot: int, by: int, late: bool,
  }
  type Body = Snap(List[Record]) | Write(Record)
  type Part = { epoch: int, spot: int, body: Body }
  type Area = { snap: Option[List[Record]], writes: List[Record] }
  type NodeState = {
    up: bool,
    role: Role,
    epoch: int,
    view: List[Record],
    loaded: bool,
    next_spot: int,
    in_flight: Option[Part],
    timer: Option[int],
    a_delivery_failed: bool,
    offset: int,
  }

  var state: {
    store_epoch: int,
    store_owner: Option[int],
    areas: List[Area],
    nodes: int -> NodeState,
    wire: Set[Part],
    now: int,
    spent: { crashes: int, steals: int, unloads: int, failures: int },
  }

  val nodes = state.nodes
  val spent = state.spent
  val now = state.now

  pure val REQUESTS: List[Move] =
    if (WORKLOAD == "arm") [Arm(1)]
    else if (WORKLOAD == "two_arms") [Arm(1), Arm(2)]
    else if (WORKLOAD == "arm_replace_cancel") [Arm(1), Replace({ arming: 0, due: 2 }), Cancel(1)]
    else [Arm(1), Arm(2), Replace({ arming: 0, due: 2 }), Cancel(1)]
  pure val NODES: Set[int] = 0.to(NODE_COUNT - 1)
  pure def offset_of(n: int): int =
    if (n == 0) 1 else if (n == NODE_COUNT - 1 and LAST_NODE_RUNS_BEHIND) -1 else 0

  pure def blank_node(offset: int): NodeState = {
    up: true, role: Follower, epoch: 0, view: [], loaded: false, next_spot: 0, in_flight: Nothing,
    timer: Nothing, a_delivery_failed: false, offset: offset,
  }
  pure val EMPTY_AREA: Area = { snap: Nothing, writes: [] }

  pure def without(live: int -> int, arming: int): int -> int =
    live.keys().exclude(Set(arming)).mapBy(each => live.get(each))

  /// `live` in `fold` (protocol 3.2): each live arming's id and due time.
  pure def apply(live: int -> int, position: int, move: Move): int -> int =
    match move {
      | Arm(due) => live.put(position, due)
      | Cancel(arming) => live.without(arming)
      | Fire(arming) => live.without(arming)
      | GiveUp(arming) => live.without(arming)
      | Replace(replace) => live.without(replace.arming).put(position, replace.due)
    }

  pure def fold_list(list: List[Record]): int -> int =
    list.foldl({ live: Map(), position: 0 }, (so_far, record) => {
      live: apply(so_far.live, so_far.position, record.move),
      position: so_far.position + 1,
    }).live

  pure def earliest(live: int -> int): Option[int] =
    live.keys().fold(Nothing, (so_far, arming) => match so_far {
      | Nothing => Some(live.get(arming))
      | Some(due) => if (live.get(arming) < due) Some(live.get(arming)) else so_far
    })

  /// `restore(a)` (protocol 4.9), newest area first.
  pure def restore(areas: List[Area]): List[Record] =
    areas.foldl([], (restored, area) => match area.snap {
      | Some(list) => list.concat(area.writes)
      | Nothing => restored
    })

  val restored: List[Record] = restore(state.areas)

  def holds(part: Part): bool = {
    val area = state.areas[part.epoch]
    match part.body {
      | Snap(list) => area.snap == Some(list)
      | Write(record) =>
        part.spot - 1 < area.writes.length()
          and area.writes[part.spot - 1].move == record.move
          and area.writes[part.spot - 1].by == record.by
    }
  }

  pure def is_serving(x: NodeState): bool =
    x.up and x.role == Holder and x.loaded and x.in_flight == Nothing

  val is_a_steal: bool = match state.store_owner {
    | Nothing => false
    | Some(owner) =>
      nodes.get(owner).up and nodes.get(owner).role != Follower and nodes.get(owner).epoch == state.store_epoch
  }

  action stage(n: int, key: Option[int], move: Move): bool = {
    val x = nodes.get(n)
    val ends_an_arming = match move {
      | Fire(_) => true
      | GiveUp(_) => true
      | _ => false
    }
    val next_due = earliest(apply(fold_list(x.view), x.view.length(), move))
    val record = {
      key: key,
      move: move,
      next: next_due,
      at: if (ends_an_arming) now + x.offset else 0,
      epoch: x.epoch,
      spot: x.next_spot,
      by: n,
      late: false,
    }
    val part = { epoch: x.epoch, spot: x.next_spot, body: Write(record) }
    state' = {
      ...state,
      wire: state.wire.union(Set(part)),
      nodes: nodes.set(n, {
        ...x,
        in_flight: Some(part),
        timer: next_due,
        a_delivery_failed: x.a_delivery_failed and not(ends_an_arming),
      }),
    }
  }

  action acquire(n: int): bool = {
    val x = nodes.get(n)
    all {
      x.up,
      not(x.role != Follower and x.epoch == state.store_epoch),
      not(is_a_steal and spent.steals >= MAX_STEALS),
      state' = {
        ...state,
        spent: { ...spent, steals: spent.steals + (if (is_a_steal) 1 else 0) },
        store_epoch: state.store_epoch + 1,
        store_owner: Some(n),
        areas: state.areas.append(EMPTY_AREA),
        nodes: nodes.set(n, { ...blank_node(x.offset), role: Recovering, epoch: state.store_epoch + 1 }),
      },
    }
  }

  action recover(n: int): bool = {
    val x = nodes.get(n)
    val part = { epoch: x.epoch, spot: 0, body: Snap(restored) }
    all {
      x.up,
      x.role == Recovering,
      x.in_flight == Nothing,
      x.epoch == state.store_epoch,
      state' = {
        ...state,
        wire: state.wire.union(Set(part)),
        nodes: nodes.set(n, {
          ...x,
          timer: if (restored.length() == 0) Nothing else restored[restored.length() - 1].next,
          view: restored,
          in_flight: Some(part),
        }),
      },
    }
  }

  action recheck(n: int): bool = {
    val x = nodes.get(n)
    match x.in_flight {
      | Nothing => all { false, state' = state }
      | Some(part) => all {
        x.up,
        part.epoch == state.store_epoch,
        holds(part),
        state' = match part.body {
          | Snap(_) => {
            ...state,
            nodes: nodes.set(n, { ...x, next_spot: x.next_spot + 1, in_flight: Nothing, role: Holder, loaded: true }),
          }
          | Write(_) => {
            ...state,
            nodes: nodes.set(n, {
              ...x,
              next_spot: x.next_spot + 1,
              in_flight: Nothing,
              view: x.view.append(state.areas[part.epoch].writes[part.spot - 1]),
            }),
          }
        },
      }
    }
  }

  action request(n: int, key: int): bool = {
    val x = nodes.get(n)
    val move = REQUESTS[key]
    val live = fold_list(x.view)
    all {
      is_serving(x),
      x.view.select(record => record.key == Some(key)).length() == 0,
      match move {
        | Cancel(arming) => live.keys().contains(arming)
        | Replace(replace) => live.keys().contains(replace.arming)
        | _ => true
      },
      stage(n, Some(key), move),
    }
  }

  def is_deliverable(x: NodeState, arming: int): bool = {
    val clock = now + x.offset
    val live = fold_list(x.view)
    is_serving(x)
      and (match x.timer {
        | Some(row) => clock >= row
        | Nothing => false
      })
      and live.keys().contains(arming)
      and clock >= live.get(arming)
  }

  action deliver(n: int, arming: int): bool = all {
    is_deliverable(nodes.get(n), arming),
    stage(n, Nothing, Fire(arming)),
  }

  action give_up(n: int, arming: int): bool = all {
    nodes.get(n).a_delivery_failed,
    is_deliverable(nodes.get(n), arming),
    stage(n, Nothing, GiveUp(arming)),
  }

  action delivery_fails(n: int): bool = {
    val x = nodes.get(n)
    all {
      is_serving(x),
      match x.timer {
        | Some(row) => now + x.offset >= row
        | Nothing => false
      },
      spent.failures < MAX_FAILURES,
      state' = {
        ...state,
        spent: { ...spent, failures: spent.failures + 1 },
        nodes: nodes.set(n, { ...x, a_delivery_failed: true }),
      },
    }
  }

  action unload(n: int): bool = all {
    is_serving(nodes.get(n)),
    spent.unloads < MAX_UNLOADS,
    state' = {
      ...state,
      spent: { ...spent, unloads: spent.unloads + 1 },
      nodes: nodes.setBy(n, x => { ...x, view: [], loaded: false }),
    },
  }

  action load(n: int): bool = {
    val x = nodes.get(n)
    all {
      x.up,
      x.role == Holder,
      not(x.loaded),
      state' = { ...state, nodes: nodes.set(n, { ...x, view: restored, loaded: true }) },
    }
  }

  action store_receive(part: Part): bool = {
    val area = state.areas[part.epoch]
    state' = {
      ...state,
      wire: state.wire.exclude(Set(part)),
      areas: state.areas.replaceAt(part.epoch, match part.body {
        | Snap(list) => { ...area, snap: Some(list) }
        | Write(record) => { ...area, writes: area.writes.append({ ...record, late: part.epoch != state.store_epoch }) }
      }),
    }
  }

  action crash(n: int): bool = {
    val x = nodes.get(n)
    all {
      x.up,
      spent.crashes < MAX_CRASHES,
      state' = {
        ...state,
        spent: { ...spent, crashes: spent.crashes + 1 },
        nodes: nodes.set(n, { ...blank_node(x.offset), up: false }),
      },
    }
  }

  action tick: bool = all {
    now < LAST_TIME,
    state' = { ...state, now: now + 1 },
  }

  /// The one step of a state at rest that may be at rest: L-3 as quiescence. Any other state
  /// with no enabled step is a deadlock, which TLC reports.
  action no_arming_is_live: bool = all {
    fold_list(restored) == Map(),
    state' = state,
  }

  action init: bool = state' = {
    store_epoch: 0,
    store_owner: Nothing,
    areas: [EMPTY_AREA],
    nodes: NODES.mapBy(n => blank_node(offset_of(n))),
    wire: Set(),
    now: 0,
    spent: { crashes: 0, steals: 0, unloads: 0, failures: 0 },
  }

  action step: bool = any {
    no_arming_is_live,
    tick,
    nondet part = state.wire.oneOf() store_receive(part),
    nondet n = NODES.oneOf() any {
      acquire(n), recover(n), recheck(n), delivery_fails(n), unload(n), load(n), crash(n),
      { nondet key = REQUESTS.indices().oneOf() request(n, key) },
      { nondet arming = fold_list(nodes.get(n).view).keys().oneOf() any { deliver(n, arming), give_up(n, arming) } },
    },
  }

  /// The live armings before each position, with the record that fills it.
  pure def with_live_before(list: List[Record]): Set[{ record: Record, live: int -> int }] =
    list.indices().map(position => {
      record: list[position],
      live: fold_list(list.slice(0, position)),
    })

  val a_fire_applies_once_and_only_while_its_arming_is_live: bool =
    with_live_before(restored).forall(each => match each.record.move {
      | Fire(arming) => each.live.keys().contains(arming)
      | GiveUp(arming) => each.live.keys().contains(arming)
      | _ => true
    })

  pure def is_at_or_after_due(each: { record: Record, live: int -> int }, arming: int): bool =
    if (each.live.keys().contains(arming)) each.record.at >= each.live.get(arming) else true

  val a_fire_is_never_early_against_stored_time: bool =
    with_live_before(restored).forall(each => match each.record.move {
      | Fire(arming) => is_at_or_after_due(each, arming)
      | GiveUp(arming) => is_at_or_after_due(each, arming)
      | _ => true
    })

  val each_commit_stores_the_next_due_time_after_it: bool =
    restored.indices().forall(position =>
      restored[position].next == earliest(fold_list(restored.slice(0, position + 1))))

  val a_holders_timer_is_the_next_due_time: bool =
    NODES.forall(n => {
      val x = nodes.get(n)
      val expected = match x.in_flight {
        | Some(part) => match part.body {
          | Write(record) => if (holds(part)) earliest(fold_list(restored)) else record.next
          | Snap(_) => earliest(fold_list(restored))
        }
        | Nothing => earliest(fold_list(restored))
      }
      (x.up and x.role == Holder and x.epoch == state.store_epoch) implies x.timer == expected
    })
}
