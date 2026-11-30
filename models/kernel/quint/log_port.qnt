// -*- mode: Bluespec; -*-
/// A step-for-step port of ../stateright/log/src/model.rs, for COMPARISON.md only: the same
/// steps, the same state and the same fields, so that both checkers walk one state graph and
/// must count the same states. log.qnt is the model; it was written from the protocol alone.
module log_port {
  const NODES: Set[int]
  const KEYS: Set[int]
  const MAX_CRASHES: int
  const MAX_STEALS: int
  const MAX_DROPS: int
  const MAX_READS: int
  const MAX_UNLOADS: int

  type Option[a] = Some(a) | Nothing
  type Role = Follower | Recovering | Holder
  type Landed = WhileItsEpochWasCurrent | AfterTheEpochMovedOn | AfterALaterSnap
  type Commit = { key: int, epoch: int, spot: int, by: int, landed: Landed }
  type Body = Snap(List[Commit]) | Write(Commit)
  type Part = { epoch: int, spot: int, body: Body }
  type Area = { snap: Option[List[Commit]], writes: List[Commit] }
  type NodeState = {
    up: bool, role: Role, epoch: int, view: List[Commit], loaded: bool, next_spot: int, in_flight: Option[Part],
  }

  var state: {
    store_epoch: int,
    store_owner: Option[int],
    areas: List[Area],
    nodes: int -> NodeState,
    wire: Set[Part],
    receipts: Set[Commit],
    read_answers: Set[List[Commit]],
    grantee: List[Option[int]],
    stale_read: bool,
    shown: {
      reply_refused_for_a_stored_write: bool,
      repeat_answered_after_takeover: bool,
      replaced_holder_reloaded: bool,
      read_after_takeover: bool,
    },
    spent: { crashes: int, steals: int, drops: int, reads: int, unloads: int },
  }

  val nodes = state.nodes
  val shown = state.shown
  val spent = state.spent

  pure val BLANK_NODE: NodeState =
    { up: true, role: Follower, epoch: 0, view: [], loaded: false, next_spot: 0, in_flight: Nothing }
  pure val EMPTY_AREA: Area = { snap: Nothing, writes: [] }

  pure def is_some(option: Option[List[Commit]]): bool =
    match option {
      | Some(_) => true
      | Nothing => false
    }

  pure def area_length(area: Area): int =
    (if (is_some(area.snap)) 1 else 0) + area.writes.length()

  /// `restore(a)` (protocol 4.9), newest area first.
  pure def restore(areas: List[Area]): List[Commit] =
    areas.foldl([], (restored, area) => match area.snap {
      | Some(list) => list.concat(area.writes)
      | Nothing => restored
    })

  val restored: List[Commit] = restore(state.areas)

  pure def contains_commit(log: List[Commit], commit: Commit): bool =
    log.foldl(false, (found, each) => found or each == commit)

  def a_later_snap_is_stored(epoch: int): bool =
    state.areas.indices().exists(e => e > epoch and is_some(state.areas[e].snap))

  def holds(part: Part): bool = {
    val area = state.areas[part.epoch]
    match part.body {
      | Snap(list) => area.snap == Some(list)
      | Write(commit) =>
        part.spot - 1 < area.writes.length()
          and area.writes[part.spot - 1].key == commit.key
          and area.writes[part.spot - 1].by == commit.by
    }
  }

  def serving(n: int): bool = all {
    nodes.get(n).up,
    nodes.get(n).role == Holder,
    nodes.get(n).loaded,
    nodes.get(n).in_flight == Nothing,
  }

  action acquire(n: int): bool = {
    val x = nodes.get(n)
    val is_a_steal = match state.store_owner {
      | Nothing => false
      | Some(owner) =>
        nodes.get(owner).up and nodes.get(owner).role != Follower and nodes.get(owner).epoch == state.store_epoch
    }
    all {
      x.up,
      not(x.role != Follower and x.epoch == state.store_epoch),
      not(is_a_steal) or spent.steals < MAX_STEALS,
      state' = {
        ...state,
        store_epoch: state.store_epoch + 1,
        store_owner: Some(n),
        areas: state.areas.append(EMPTY_AREA),
        grantee: state.grantee.append(Some(n)),
        nodes: nodes.set(n, { ...BLANK_NODE, role: Recovering, epoch: state.store_epoch + 1 }),
        spent: { ...spent, steals: spent.steals + (if (is_a_steal) 1 else 0) },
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
        nodes: nodes.set(n, { ...x, view: restored, in_flight: Some(part) }),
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
            val stored = state.areas[part.epoch].writes[part.spot - 1]
            {
              ...state,
              nodes: nodes.set(n, { ...x, next_spot: x.next_spot + 1, in_flight: Nothing, view: x.view.append(stored) }),
              receipts: state.receipts.union(Set(stored)),
            }
          }
        },
      }
    }
  }

  action sync(n: int): bool = {
    val x = nodes.get(n)
    val refuses_a_stored_write = match x.in_flight {
      | Nothing => false
      | Some(part) => holds(part)
    }
    all {
      x.up,
      x.role != Follower,
      x.epoch != state.store_epoch,
      state' = {
        ...state,
        nodes: nodes.set(n, { ...BLANK_NODE, epoch: x.epoch }),
        shown: { ...shown, reply_refused_for_a_stored_write: shown.reply_refused_for_a_stored_write or refuses_a_stored_write },
      },
    }
  }

  action resend(n: int): bool = {
    val x = nodes.get(n)
    match x.in_flight {
      | Nothing => all { false, state' = state }
      | Some(part) => all {
        x.up,
        part.epoch == state.store_epoch,
        not(state.wire.contains(part)),
        not(holds(part)),
        state' = { ...state, wire: state.wire.union(Set(part)) },
      }
    }
  }

  action request(n: int, key: int): bool = {
    val x = nodes.get(n)
    val found = x.view.select(commit => commit.key == key)
    all {
      serving(n),
      if (found.length() > 0) all {
        x.epoch == state.store_epoch,
        not(state.receipts.contains(found[0])),
        state' = {
          ...state,
          receipts: state.receipts.union(Set(found[0])),
          shown: { ...shown, repeat_answered_after_takeover: shown.repeat_answered_after_takeover or found[0].epoch < x.epoch },
        },
      } else {
        val write = { key: key, epoch: x.epoch, spot: x.next_spot, by: n, landed: WhileItsEpochWasCurrent }
        val part = { epoch: x.epoch, spot: x.next_spot, body: Write(write) }
        state' = {
          ...state,
          wire: state.wire.union(Set(part)),
          nodes: nodes.set(n, { ...x, in_flight: Some(part) }),
        }
      },
    }
  }

  action read(n: int): bool = {
    val x = nodes.get(n)
    all {
      serving(n),
      x.epoch == state.store_epoch,
      spent.reads < MAX_READS,
      state' = {
        ...state,
        spent: { ...spent, reads: spent.reads + 1 },
        stale_read: state.stale_read or not(state.receipts.forall(commit => x.view.contains_commit(commit))),
        shown: {
          ...shown,
          read_after_takeover: shown.read_after_takeover or x.view.foldl(false, (found, commit) => found or commit.epoch < x.epoch),
        },
        read_answers: state.read_answers.union(Set(x.view)),
      },
    }
  }

  action unload(n: int): bool = all {
    serving(n),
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
      state' = {
        ...state,
        shown: { ...shown, replaced_holder_reloaded: shown.replaced_holder_reloaded or x.epoch != state.store_epoch },
        nodes: nodes.set(n, { ...x, view: restored, loaded: true }),
      },
    }
  }

  action store_receive(part: Part): bool = {
    val area = state.areas[part.epoch]
    val landed =
      if (a_later_snap_is_stored(part.epoch)) AfterALaterSnap
      else if (part.epoch != state.store_epoch) AfterTheEpochMovedOn
      else WhileItsEpochWasCurrent
    all {
      area_length(area) == part.spot,
      state' = {
        ...state,
        wire: state.wire.exclude(Set(part)),
        areas: state.areas.replaceAt(part.epoch, match part.body {
          | Snap(list) => { ...area, snap: Some(list) }
          | Write(commit) => { ...area, writes: area.writes.append({ ...commit, landed: landed }) }
        }),
      },
    }
  }

  action drop_part(part: Part): bool = all {
    spent.drops < MAX_DROPS,
    state' = { ...state, spent: { ...spent, drops: spent.drops + 1 }, wire: state.wire.exclude(Set(part)) },
  }

  action crash(n: int): bool = all {
    nodes.get(n).up,
    spent.crashes < MAX_CRASHES,
    state' = {
      ...state,
      spent: { ...spent, crashes: spent.crashes + 1 },
      nodes: nodes.set(n, { ...BLANK_NODE, up: false }),
    },
  }

  action restart(n: int): bool = all {
    not(nodes.get(n).up),
    state' = { ...state, nodes: nodes.setBy(n, x => { ...x, up: true }) },
  }

  /// The one step of a state at rest that may be at rest: L-2 as quiescence. Any other state
  /// with no enabled step is a deadlock, which TLC reports.
  action every_key_has_its_receipt: bool = all {
    state.receipts.size() == KEYS.size(),
    state' = state,
  }

  action init: bool = state' = {
    store_epoch: 0,
    store_owner: Nothing,
    areas: [EMPTY_AREA],
    nodes: NODES.mapBy(_ => BLANK_NODE),
    wire: Set(),
    receipts: Set(),
    read_answers: Set(),
    grantee: [Nothing],
    stale_read: false,
    shown: {
      reply_refused_for_a_stored_write: false,
      repeat_answered_after_takeover: false,
      replaced_holder_reloaded: false,
      read_after_takeover: false,
    },
    spent: { crashes: 0, steals: 0, drops: 0, reads: 0, unloads: 0 },
  }

  action step: bool = any {
    every_key_has_its_receipt,
    nondet part = state.wire.oneOf() any { store_receive(part), drop_part(part) },
    nondet n = NODES.oneOf() any {
      acquire(n), recover(n), recheck(n), sync(n), resend(n), read(n), unload(n), load(n), crash(n), restart(n),
      { nondet key = KEYS.oneOf() request(n, key) },
    },
  }

  val one_holder_per_epoch: bool = all {
    NODES.forall(a => NODES.forall(b => {
      val x = nodes.get(a)
      val y = nodes.get(b)
      (a != b and x.up and y.up and x.role != Follower and y.role != Follower) implies x.epoch != y.epoch
    })),
    state.areas.foldl(true, (holds_so_far, area) =>
      holds_so_far and area.writes.foldl(true, (holds_here, commit) => holds_here and state.grantee[commit.epoch] == Some(commit.by))),
  }

  pure def starts_with(log: List[Commit], start: List[Commit]): bool =
    start.length() <= log.length() and log.slice(0, start.length()) == start

  val an_answered_commit_is_in_every_later_restore: bool = all {
    state.receipts.forall(commit => restored.contains_commit(commit)),
    state.read_answers.forall(list => restored.starts_with(list)),
  }

  val a_write_stored_after_a_later_snap_is_never_restored: bool =
    restored.foldl(true, (holds_so_far, commit) => holds_so_far and commit.landed != AfterALaterSnap)

  val one_commit_per_key: bool =
    KEYS.forall(key => restored.select(commit => commit.key == key).length() <= 1)

  val a_holder_has_loaded_everything_before_it_serves: bool =
    NODES.forall(n => {
      val x = nodes.get(n)
      val extra = restored.length() - x.view.length()
      val own_write_is_in_flight = match x.in_flight {
        | Nothing => false
        | Some(part) => match part.body {
          | Write(_) => true
          | Snap(_) => false
        }
      }
      (x.up and x.role == Holder and x.loaded and x.epoch == state.store_epoch) implies
        (restored.starts_with(x.view) and (extra == 0 or (extra == 1 and own_write_is_in_flight)))
    })

  val a_read_sees_every_earlier_answer: bool = not(state.stale_read)

  /// X-1, which fails by design: a client is never told of a write stored after its epoch moved on.
  val no_client_is_told_of_a_write_stored_after_its_holder_was_replaced: bool = all {
    state.receipts.forall(commit => commit.landed == WhileItsEpochWasCurrent),
    state.read_answers.forall(list => list.foldl(true, (all_early, commit) => all_early and commit.landed == WhileItsEpochWasCurrent)),
  }
}
