// -*- mode: Bluespec; -*-
/// One actor's log on the host: the cut-down kernel the log and timers models share.
///
/// quint-held: ../quint/kernel.qnt with two changes from the second plant round (Q-1, Q-3 in
/// ../stateright/plant-round-2/RESULTS-2.md): a failed delivery and a give-up carry the holder's
/// clock, as a fire does, and the reply's fence past epoch 3 is a rule of its own that can be
/// taken out, C-11's planted variant. README.md says why.
///
/// The host runs one handler at a time, makes a handler's writes and sends atomic, keeps
/// replies durable and checks ownership at the reply. The store has no fence of its own.
/// That is FENCE = RecheckOwnerBeforeReply with NEW_OWNER_SNAPSHOT = BeforeFirstReply
/// (protocol 2.2), whose steps are in protocol 4.9.
///
/// Actors share nothing here, so one actor stands for all of them (the LOG slice, 4.10).
/// Left out, each with its reason in README.md: clocks, leases, control positions, compaction.
module kernel {
  const NODES: Set[str]
  const MAX_CRASHES: int
  const MAX_STEALS: int
  /// The last true time at which a request or a fault may happen (protocol 2.1).
  const MAX_TIME: int
  /// The name of one rule to remove, or "none" for the protocol as written.
  const REMOVED: str

  pure def removed(rule: str): bool = REMOVED == rule

  type Option[a] = Some(a) | Nothing
  type Role = Follower | Recovering | Holder

  /// What a commit does (protocol 3.2, `op`). The log model uses `Move`, the timers model the rest.
  /// Each delivery of a timer is journaled with the holder's clock when it was made: a fire, a
  /// failed delivery (`FireRetry`) and the give-up after the last (S-WORK-02: "never before T on
  /// the log holder's clock"; S-WORK-03: "fires once T has passed or ends in a journaled give-up").
  type Effect =
    | Move(str)
    | Arm({ timer: str, due: int })
    | Cancel(str)
    | Replace({ old: str, timer: str, due: int })
    | Fire({ timer: str, at: int })
    | FireRetry({ timer: str, at: int })
    | GiveUp({ timer: str, at: int })

  /// One commit of the actor (protocol 3.2). Kernel moves carry NO_KEY: G-LIVE guards them.
  type Commit = { epoch: int, key: str, effect: Effect }
  pure val NO_KEY = ""

  /// One entry of an epoch's area: the new owner's `Snap(restore)`, then its commits.
  type Entry = Snap(List[Commit]) | Stored(Commit)

  /// One part of an append (protocol 3.5). It asks to fill `position` of its epoch's area.
  type Part = { epoch: int, position: int, entry: Entry }

  /// A node's memory of the actor (protocol 3.4). A crash loses all of it.
  type NodeMemory = {
    role: Role,
    epoch: int,
    view: List[Commit],
    in_flight: Option[Part],
    loaded: bool,
    next_due: Option[int],
  }

  /// An answer to a client, or the release of a kernel move's follow-ons: the commit it names,
  /// and what the request asked for, which differs from the commit only without G-FP.
  type Answer = { asked: Effect, commit: Commit }

  /// Ghost, kept by the log model: commits that landed in a replaced epoch's area, and how late.
  type LateWrites = { after_replacement: Set[Commit], after_takeover: Set[Commit] }

  /// The whole state: the store (protocol 3.3, 3.10), the nodes (3.4), the wire (3.5), true time
  /// (3.7), and the ghost state (3.8). The wire keeps every part: one copy models loss, delay,
  /// reordering and duplication. The log model never moves time.
  var state: {
    store_epoch: int,
    areas: int -> List[Entry],
    nodes: str -> NodeMemory,
    wire: Set[Part],
    now: int,
    answers: Set[Answer],
    late_writes: LateWrites,
    crashes: int,
    steals: int,
  }

  val store_epoch = state.store_epoch
  val areas = state.areas
  val nodes = state.nodes
  val wire = state.wire
  val now = state.now
  val answers = state.answers
  val late_writes = state.late_writes

  pure def commits_of(area: List[Entry]): List[Commit] =
    area.foldl([], (commits, entry) => match entry {
      | Stored(commit) => commits.append(commit)
      | Snap(_) => commits
    })

  pure def starts_with_snap(area: List[Entry]): bool =
    area.length() > 0 and match area[0] {
      | Snap(_) => true
      | Stored(_) => false
    }

  pure def snap_list(area: List[Entry]): List[Commit] =
    match area[0] {
      | Snap(list) => list
      | Stored(_) => []
    }

  /// `restore(a)` (protocol 4.9): the list in the `Snap` that starts the highest epoch's area
  /// that starts with one, followed by the rest of that area.
  pure def restore(all_areas: int -> List[Entry]): List[Commit] = {
    val snapped = all_areas.keys().filter(e => starts_with_snap(all_areas.get(e)))
    if (snapped == Set()) []
    else if (removed("RESTORE-NEWEST"))
      // Removed rule: every area counts, the replaced holders' too.
      snapped.fold([], (commits, e) => commits.concat(commits_of(all_areas.get(e))))
    else {
      val newest_area = all_areas.get(snapped.fold(0, (a, b) => if (a > b) a else b))
      snap_list(newest_area).concat(commits_of(newest_area))
    }
  }

  val restored: List[Commit] = restore(areas)

  pure def contains_commit(log: List[Commit], commit: Commit): bool =
    log.foldl(false, (found, each) => found or each == commit)

  pure def with_key(log: List[Commit], key: str): List[Commit] =
    log.select(commit => commit.key == key)

  def holds_current_epoch(n: str): bool =
    nodes.get(n).role != Follower and nodes.get(n).epoch == store_epoch

  /// Serving (protocol 4, without G-CP and G-LEASE): a loaded holder with nothing in flight.
  /// A replaced holder still serves until it next takes over or crashes: only its replies stop.
  def serving(n: str): bool = all {
    nodes.get(n).role == Holder,
    nodes.get(n).loaded,
    nodes.get(n).in_flight == Nothing,
  }

  /// `stage` (protocol 4): send one part and wait for its fate. A holder knows its own area's
  /// length, since it is the only writer of its epoch; here it reads the length from the store.
  action stage(n: str, memory: NodeMemory, entry: Entry): bool = {
    val part = { epoch: memory.epoch, position: areas.get(memory.epoch).length(), entry: entry }
    state' = { ...state, nodes: nodes.set(n, { ...memory, in_flight: Some(part) }), wire: wire.union(Set(part)) }
  }

  pure val NEW_NODE: NodeMemory =
    { role: Follower, epoch: 0, view: [], in_flight: Nothing, loaded: false, next_due: Nothing }

  /// Acquire (protocol 4.1), one conditional write on the epoch record. G-BUMP moves the epoch on.
  action take_the_next_epoch(n: str, steals_after: int): bool = {
    val new_epoch = if (removed("G-BUMP")) store_epoch else store_epoch + 1
    all {
      not(holds_current_epoch(n)),
      state' = {
        ...state,
        store_epoch: new_epoch,
        nodes: nodes.set(n, { ...NEW_NODE, role: Recovering, epoch: new_epoch }),
        steals: steals_after,
      },
    }
  }

  /// A takeover of an actor no node holds. It needs no one to ask (the host's promise).
  action acquire_lost_actor(n: str): bool = all {
    not(NODES.exists(other => holds_current_epoch(other))),
    take_the_next_epoch(n, state.steals),
  }

  /// A takeover while another node still holds the current epoch: a stall past a lease, as
  /// protocol 4.8 reads it. Nothing tells the stalled holder, which goes on as before.
  action steal(n: str): bool = all {
    now <= MAX_TIME,
    NODES.exists(other => holds_current_epoch(other)),
    state.steals < MAX_STEALS,
    take_the_next_epoch(n, state.steals + 1),
  }

  /// Recover (protocol 4.1, 4.9). G-LOAD: the view comes from the store, never from memory.
  /// The new owner stages `Snap(restore)` as its area's first entry and serves only once it is
  /// stored and rechecked (NEW_OWNER_SNAPSHOT = BeforeFirstReply).
  action recover(n: str): bool = {
    val me = nodes.get(n)
    val view = if (removed("G-LOAD")) me.view else restored
    all {
      me.role == Recovering,
      me.in_flight == Nothing,
      me.epoch == store_epoch,
      if (removed("SNAP-FIRST"))
        state' = { ...state, nodes: nodes.set(n, { ...me, role: Holder, view: view, loaded: true }) }
      else
        stage(n, { ...me, view: view }, Snap(view)),
    }
  }

  /// StoreReceive (protocol 4.9). G-POS: a part fills the next position of its own epoch's area.
  /// There is no epoch check, so a replaced holder's part still lands. It stays in the wire.
  action store_receive(part: Part, late_writes_after: LateWrites): bool = {
    val area = areas.get(part.epoch)
    all {
      removed("G-POS") or part.position == area.length(),
      state' = { ...state, areas: areas.set(part.epoch, area.append(part.entry)), late_writes: late_writes_after },
    }
  }

  /// Recheck (protocol 4.9): the fence at the reply. G-ACK: the part is stored. G-RECHECK: the
  /// node's epoch is still current. Only then is the commit answered: `confirmed` (4.1).
  /// G-RECHECK-PAST-3: the same fence for a holder at epoch 3 or later. Taken out, it is C-11's
  /// planted variant, "a fencing bug that shows only past a small bound, such as one in the reply
  /// fence that shows only past epoch 3", which a size whose epoch stops at 3 must miss and a
  /// size that reaches epoch 4 must catch (S-CLUSTER-05).
  action recheck(n: str): bool = {
    val me = nodes.get(n)
    match me.in_flight {
      | Nothing => all { false, state' = state }
      | Some(part) => {
        val area = areas.get(part.epoch)
        all {
          removed("G-ACK") or (part.position < area.length() and area[part.position] == part.entry),
          removed("G-RECHECK") or me.epoch == store_epoch or (removed("G-RECHECK-PAST-3") and me.epoch >= 3),
          state' = match part.entry {
            | Snap(_) => { ...state, nodes: nodes.set(n, { ...me, role: Holder, in_flight: Nothing, loaded: true }) }
            | Stored(commit) => {
              ...state,
              nodes: nodes.set(n, { ...me, view: me.view.append(commit), in_flight: Nothing }),
              answers: answers.union(Set({ asked: commit.effect, commit: commit })),
            }
          },
        }
      }
    }
  }

  /// Crash (protocol 4.8), with the restart folded in: only the node's memory is lost. A crash
  /// of a node that holds nothing changes nothing, so it is not taken.
  action crash(n: str): bool = all {
    now <= MAX_TIME,
    nodes.get(n).role != Follower,
    state.crashes < MAX_CRASHES,
    state' = { ...state, nodes: nodes.set(n, NEW_NODE), crashes: state.crashes + 1 },
  }

  /// The initial state (protocol 3.9). Only the first takeover, a crash's and a steal raise the
  /// epoch, so it never passes 1 + MAX_CRASHES + MAX_STEALS, and the areas exist from the start.
  action init: bool = state' = {
    store_epoch: 0,
    areas: 0.to(1 + MAX_CRASHES + MAX_STEALS).mapBy(_ => []),
    nodes: NODES.mapBy(_ => NEW_NODE),
    wire: Set(),
    now: 0,
    answers: Set(),
    late_writes: { after_replacement: Set(), after_takeover: Set() },
    crashes: 0,
    steals: 0,
  }

  /// Every kernel step but `store_receive`, which each model calls itself.
  action kernel_step: bool =
    nondet n = NODES.oneOf() any { acquire_lost_actor(n), steal(n), recover(n), recheck(n), crash(n) }
}
