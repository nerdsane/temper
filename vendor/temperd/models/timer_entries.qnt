// One actor's timers and wake entries across owners. Any node may claim at
// any moment, as in storage.qnt, so an old owner can keep running after a newer claim.
// A file is one saved table, because storage.qnt covers how pages become files.
module timer_entries {
  pure val NODES = Set(1, 2, 3)
  pure val NAMES = Set(1, 2)
  pure val DEADLINES = Set(1, 2, 3)
  pure val MAX_EPOCH = 4
  pure val MAX_CLOCK = 3
  pure val MAX_OPS = 6
  pure val MAX_IDS = 6
  pure val EPOCHS = 0.to(MAX_EPOCH)
  // A deadline's folder. Two ticks make one minute, so one minute holds several deadlines.
  pure def minute(t: int): int = t / 2

  // An entry names no node. epoch is the epoch that wrote it, kept for the witnesses.
  type Entry = { minute: int, epoch: int }
  // current names the entry this state relies on. hist lists the changes in this state.
  type Table = { timers: int -> int, current: int, hist: List[int] }
  type Open = { live: bool, table: Table, entry: int, deletes: Set[int], op: int }
  type Ticket = { ver: int, op: int, entry: int, deletes: Set[int] }
  type Inst = { phase: str, epoch: int, local: List[Table], snap: bool, shipped: int, durable: int,
    open: Open, gate: List[Ticket], batch: List[Ticket], checkPhase: int, checkOK: bool }
  type Stored = { snap: bool, table: Table }
  // A snapshot or change file still in the network when its sender stopped.
  type Late = { epoch: int, table: Table }
  type State = {
    clock: int,
    owner: int, epoch: int, claims: Set[(int, int)],
    insts: int -> Inst,
    store: int -> Stored,
    // The wake entries: their contents by name, those stored, and requests still in the network.
    info: int -> Entry, bucket: Set[int], puts: Set[int], dels: Set[int],
    // Uploads that outlived their sender, and whether one ever changed what a restore returns.
    late: Set[Late], lateChanged: bool,
    nextId: int, nextOp: int,
    released: Set[int],
    mut: str
  }
  var s: State

  pure val noEntry: Entry = { minute: 0, epoch: 0 }
  pure val noTimers: int -> int = NAMES.mapBy(_ => 0)
  pure val emptyTable: Table = { timers: noTimers, current: 0, hist: [] }
  pure val noOpen: Open = { live: false, table: emptyTable, entry: 0, deletes: Set(), op: 0 }
  pure val noInst: Inst = { phase: "none", epoch: 0, local: [emptyTable], snap: false, shipped: 0, durable: 0,
    open: noOpen, gate: [], batch: [], checkPhase: 0, checkOK: false }
  pure val initial: State = {
    clock: 0, owner: 0, epoch: 0, claims: Set(),
    insts: NODES.mapBy(_ => noInst),
    store: EPOCHS.mapBy(e => { snap: e == 0, table: emptyTable }),
    info: 1.to(MAX_IDS + 1).mapBy(_ => noEntry), bucket: Set(), puts: Set(), dels: Set(),
    late: Set(), lateChanged: false,
    nextId: 1, nextOp: 1, released: Set(), mut: "NONE"
  }
  action init = s' = initial
  action initMut(name: str): bool = s' = { ...initial, mut: name }
  action init_ENTRY_WITH_FILE = s' = { ...initial, mut: "ENTRY_WITH_FILE" }
  action init_SKIP_ENTRY_ON_EARLIER = s' = { ...initial, mut: "SKIP_ENTRY_ON_EARLIER" }
  action init_ENTRY_ROUNDS_UP = s' = { ...initial, mut: "ENTRY_ROUNDS_UP" }
  action init_DELETE_AT_COMMIT = s' = { ...initial, mut: "DELETE_AT_COMMIT" }
  action init_DELETE_WHEN_SAVED = s' = { ...initial, mut: "DELETE_WHEN_SAVED" }
  action init_WAKE_DELETES_AT_ONCE = s' = { ...initial, mut: "WAKE_DELETES_AT_ONCE" }
  action init_REUSE_NAME_AFTER_ROLLBACK = s' = { ...initial, mut: "REUSE_NAME_AFTER_ROLLBACK" }
  action init_CLEANUP_ON_ARRIVAL = s' = { ...initial, mut: "CLEANUP_ON_ARRIVAL" }
  action init_SKIP_CHECK = s' = { ...initial, mut: "SKIP_CHECK" }

  pure def lastOf(l: List[Table]): Table = l[l.length() - 1]
  pure def earliest(t: int -> int): int =
    NAMES.fold(0, (b, k) => if (t.get(k) != 0 and (b == 0 or t.get(k) < b)) t.get(k) else b)
  pure def has(l: List[int], v: int): bool = l.foldl(false, (acc, x) => acc or x == v)
  def i(n) = s.insts.get(n)
  def latestEpoch: int = EPOCHS.filter(e => s.store.get(e).snap).fold(0, (b, e) => if (e > b) e else b)
  def restorable: Table = s.store.get(latestEpoch).table

  // ---- Owners ----
  action claim(n) = all { i(n).phase == "none", s.epoch < MAX_EPOCH,
    val e = s.epoch + 1
    s' = { ...s, epoch: e, owner: n, claims: s.claims.union(Set((e, n))),
      insts: s.insts.set(n, { ...noInst, phase: "claimed", epoch: e }) } }
  action restore(n) = all { i(n).phase == "claimed",
    s' = { ...s, insts: s.insts.setBy(n, y => { ...y, phase: "active", local: [restorable] }) } }
  action snapshotLand(n) = all { i(n).phase == "active", not(i(n).snap),
    s' = { ...s, insts: s.insts.setBy(n, y => { ...y, snap: true }),
      store: s.store.set(i(n).epoch, { snap: true, table: i(n).local[0] }) } }
  // What an owner had in the network when it stopped: its snapshot, or its newest captured file.
  pure def inFlight(y: Inst): Set[Late] =
    if (y.phase == "active" and not(y.snap)) Set({ epoch: y.epoch, table: y.local[0] })
    else if (y.shipped > y.durable) Set({ epoch: y.epoch, table: y.local[y.shipped] })
    else Set()
  action crash(n) = all { i(n).phase != "none",
    s' = { ...s, late: s.late.union(inFlight(i(n))), insts: s.insts.set(n, noInst) } }
  action unload(n) = { val y = i(n)
    all { y.phase == "active", y.snap, not(y.open.live), y.gate.length() == 0, y.batch.length() == 0,
      y.durable == y.local.length() - 1, s' = { ...s, insts: s.insts.set(n, noInst) } } }
  action tick = all { s.clock < MAX_CLOCK, s' = { ...s, clock: s.clock + 1 } }

  // ---- Changing the table. Handlers and the library both go through here. ----
  // A new entry is needed when no stored entry can wake the actor by its earliest deadline.
  action startChange(n, timers) = {
    val y = i(n)
    val t = lastOf(y.local)
    val e = earliest(timers)
    val cur = t.current
    val uncovered = e != 0 and (cur == 0 or (s.mut != "SKIP_ENTRY_ON_EARLIER" and s.info.get(cur).minute > minute(e)))
    val cleared = e == 0 and cur != 0
    val id = s.nextId
    val m = if (s.mut == "ENTRY_ROUNDS_UP") minute(e) + 1 else minute(e)
    all { y.phase == "active", not(y.open.live), s.nextOp <= MAX_OPS, not(uncovered) or id <= MAX_IDS,
      s' = { ...s, nextOp: s.nextOp + 1,
        nextId: if (uncovered) id + 1 else id,
        info: if (uncovered) s.info.set(id, { minute: m, epoch: y.epoch }) else s.info,
        puts: if (uncovered) s.puts.union(Set(id)) else s.puts,
        insts: s.insts.set(n, { ...y, open: { live: true,
          table: { timers: timers, current: if (uncovered) id else if (cleared) 0 else cur, hist: t.hist.append(s.nextOp) },
          entry: if (uncovered) id else 0,
          deletes: if (cur != 0 and (uncovered or cleared)) Set(cur) else Set(),
          op: s.nextOp } }) } }
  }
  action setTimer(n, k, d) = startChange(n, lastOf(i(n).local).timers.set(k, d))
  action cancelTimer(n, k) = all { lastOf(i(n).local).timers.get(k) != 0,
    startChange(n, lastOf(i(n).local).timers.set(k, 0)) }
  // Deleting the row is part of the timer handler's transaction.
  action fire(n, k) = { val t = lastOf(i(n).local).timers
    all { t.get(k) != 0, t.get(k) <= s.clock, t.get(k) == earliest(t), startChange(n, t.set(k, 0)) } }

  // The library's own change: move an entry that woke the actor early to the real earliest deadline.
  // A new owner keeps the current entry, because the key names no node.
  action reconcile(n) = {
    val y = i(n)
    val t = lastOf(y.local)
    val e = earliest(t.timers)
    val cur = t.current
    val id = s.nextId
    val movable = cur != 0 and e != 0 and s.info.get(cur).minute < minute(e) and s.info.get(cur).minute <= minute(s.clock)
    all { y.phase == "active", not(y.open.live), movable, id <= MAX_IDS, s.nextOp <= MAX_OPS,
      s' = { ...s, nextOp: s.nextOp + 1, nextId: id + 1,
        info: s.info.set(id, { minute: minute(e), epoch: y.epoch }),
        puts: s.puts.union(Set(id)),
        insts: s.insts.set(n, { ...y, open: { live: true,
          table: { timers: t.timers, current: id, hist: t.hist.append(s.nextOp) },
          entry: id, deletes: Set(cur), op: s.nextOp } }) } }
  }

  // The rule: the entry is stored before the commit that relies on it exists.
  action commit(n) = { val y = i(n) val o = y.open
    all { o.live, s.mut == "ENTRY_WITH_FILE" or o.entry == 0 or s.bucket.contains(o.entry),
      s' = { ...s, dels: if (s.mut == "DELETE_AT_COMMIT") s.dels.union(o.deletes) else s.dels,
        insts: s.insts.set(n, { ...y, local: y.local.append(o.table), open: noOpen,
          gate: y.gate.append({ ver: y.local.length(), op: o.op, entry: o.entry, deletes: o.deletes }) }) } } }
  // A handler that fails leaves an entry no saved state names, so it can go at once.
  action rollback(n) = { val y = i(n) val o = y.open
    all { o.live,
      s' = { ...s, dels: if (o.entry != 0) s.dels.union(Set(o.entry)) else s.dels,
        nextId: if (s.mut == "REUSE_NAME_AFTER_ROLLBACK" and o.entry != 0 and s.nextId == o.entry + 1) o.entry else s.nextId,
        insts: s.insts.set(n, { ...y, open: noOpen }) } } }

  // ---- A wake-up from an entry this state no longer names ----
  // The cleanup run takes the handler slot, so it decides after any open change has ended, from the
  // saved current entry. CLEANUP_ON_ARRIVAL decides when the wake arrives, while a change may be open.
  // A second wake while a read-only ticket already retires that entry adds nothing, because tickets
  // pass in order and names do not repeat. Leaving it out keeps the state space finite, which TLC needs.
  action wakeStale(n, id) = { val y = i(n) val t = lastOf(y.local)
    all { y.phase == "active", not(y.open.live) or s.mut == "CLEANUP_ON_ARRIVAL", s.bucket.contains(id), id != t.current,
      not(y.gate.foldl(false, (acc, x) => acc or (x.op == 0 and x.deletes.contains(id)))),
      not(y.batch.foldl(false, (acc, x) => acc or (x.op == 0 and x.deletes.contains(id)))),
      s.info.get(id).minute <= minute(s.clock),
      s' = { ...s, dels: if (s.mut == "WAKE_DELETES_AT_ONCE") s.dels.union(Set(id)) else s.dels,
        insts: if (s.mut == "WAKE_DELETES_AT_ONCE") s.insts else s.insts.set(n, { ...y,
          gate: y.gate.append({ ver: y.local.length() - 1, op: 0, entry: 0, deletes: Set(id) }) }) } } }

  // ---- Files and the ownership check ----
  action capture(n) = { val y = i(n)
    all { y.snap, y.shipped == y.durable, y.local.length() - 1 > y.shipped,
      s' = { ...s, insts: s.insts.set(n, { ...y, shipped: y.local.length() - 1 }) } } }
  action uploadLand(n) = { val y = i(n)
    all { y.shipped > y.durable,
      s' = { ...s, insts: s.insts.set(n, { ...y, durable: y.shipped }),
        dels: if (s.mut == "DELETE_WHEN_SAVED")
            y.gate.foldl(s.dels, (acc, t) => if (t.ver <= y.shipped) acc.union(t.deletes) else acc)
          else s.dels,
        store: s.store.set(y.epoch, { snap: true, table: y.local[y.shipped] }) } } }
  def ready(y: Inst): List[Ticket] =
    y.gate.foldl({ out: [], open: true }, (acc, t) =>
      if (acc.open and t.ver <= y.durable and (t.entry == 0 or s.bucket.contains(t.entry)))
        { out: acc.out.append(t), open: true } else { out: acc.out, open: false }).out
  action checkStart(n) = { val y = i(n) val b = ready(y)
    all { y.phase == "active", y.snap, y.checkPhase == 0, b.length() > 0,
      s' = { ...s, insts: s.insts.set(n, { ...y, batch: b, gate: y.gate.slice(b.length(), y.gate.length()), checkPhase: 1 }) } } }
  action checkRead(n) = { val y = i(n)
    all { y.checkPhase == 1,
      s' = { ...s, insts: s.insts.set(n, { ...y, checkPhase: 2,
        checkOK: s.mut == "SKIP_CHECK" or (s.owner == n and s.epoch == y.epoch) }) } } }
  action checkResponse(n) = { val y = i(n)
    all { y.checkPhase == 2,
      if (y.checkOK) {
        val ops = y.batch.foldl(Set(), (acc, t) => if (t.op != 0) acc.union(Set(t.op)) else acc)
        val gone = y.batch.foldl(Set(), (acc, t) => acc.union(t.deletes))
        s' = { ...s, released: s.released.union(ops), dels: s.dels.union(gone),
          insts: s.insts.set(n, { ...y, batch: [], checkPhase: 0 }) }
      // A fence rolls back a change that has not committed, so its entry can go at once, as at
      // any rollback, because no saved state names it.
      } else s' = { ...s, late: s.late.union(inFlight(y)), insts: s.insts.set(n, noInst),
        dels: if (y.open.entry != 0) s.dels.union(Set(y.open.entry)) else s.dels } } }

  // ---- The network. A request can land long after its sender died. ----
  action lateLand(f) = all { s.late.contains(f),
    val after = s.store.set(f.epoch, { snap: true, table: f.table })
    s' = { ...s, late: s.late.exclude(Set(f)), store: after,
      lateChanged: s.lateChanged or (f.epoch >= latestEpoch and f.table != restorable) } }
  action lateLost(f) = all { s.late.contains(f), s' = { ...s, late: s.late.exclude(Set(f)) } }
  action putLand(id) = all { s.puts.contains(id),
    s' = { ...s, puts: s.puts.exclude(Set(id)), bucket: s.bucket.union(Set(id)) } }
  action putLost(id) = all { s.puts.contains(id), s' = { ...s, puts: s.puts.exclude(Set(id)) } }
  action delLand(id) = all { s.dels.contains(id),
    s' = { ...s, dels: s.dels.exclude(Set(id)), bucket: s.bucket.exclude(Set(id)) } }
  action delLost(id) = all { s.dels.contains(id), s' = { ...s, dels: s.dels.exclude(Set(id)) } }

  // One set of choices per step, so a trace's recorded picks name the action's arguments.
  action stepWith(n, k, d, id) =
    any { claim(n), restore(n), snapshotLand(n), crash(n), unload(n), tick,
      setTimer(n, k, d), cancelTimer(n, k), fire(n, k), reconcile(n), commit(n), rollback(n),
      wakeStale(n, id), capture(n), uploadLand(n), checkStart(n), checkRead(n), checkResponse(n),
      putLand(id), putLost(id), delLand(id), delLost(id),
      all { s.late.size() > 0, { nondet f = s.late.oneOf() any { lateLand(f), lateLost(f) } } } }
  action step = {
    nondet n = NODES.oneOf()
    nondet k = NAMES.oneOf()
    nondet d = DEADLINES.oneOf()
    nondet id = 1.to(MAX_IDS).oneOf()
    stepWith(n, k, d, id)
  }
  // Faults one time in 12, so that searches reach replies and takeovers.
  action simStep = {
    nondet c = 0.to(11).oneOf()
    nondet n = NODES.oneOf()
    nondet k = NAMES.oneOf()
    nondet d = DEADLINES.oneOf()
    nondet id = 1.to(MAX_IDS).oneOf()
    if (c == 0) stepWith(n, k, d, id) else any { restore(n), snapshotLand(n), tick,
      setTimer(n, k, d), cancelTimer(n, k), fire(n, k), reconcile(n), commit(n),
      wakeStale(n, id), capture(n), uploadLand(n), checkStart(n), checkRead(n), checkResponse(n),
      putLand(id), delLand(id), all { NODES.forall(p => i(p).phase == "none"), claim(n) },
      all { s.late.size() > 0, { nondet f = s.late.oneOf() lateLand(f) } } }
  }

  // ---- Properties ----
  // The design's one rule, stated for the state a restore would return now. A timer with no
  // such entry fires only if something else happens to load the actor.
  val entryCoversEveryTimer = {
    val e = earliest(restorable.timers)
    e == 0 or s.bucket.exists(id => s.info.get(id).minute <= minute(e))
  }
  // The entry a saved state names is stored, so the wake-up it relies on can happen.
  val namedEntryStored = restorable.current == 0 or s.bucket.contains(restorable.current)
  // The stronger form: the named entry itself covers the earliest deadline, so an orphan that
  // happens to sit in an early enough minute cannot hide a saved state with no entry of its own.
  val namedEntryCovers = {
    val e = earliest(restorable.timers)
    e == 0 or (restorable.current != 0 and s.info.get(restorable.current).minute <= minute(e))
  }
  // G2: a change whose reply left is in what a restore returns.
  val releasedChangesSurvive = s.released.forall(op => has(restorable.hist, op))
  val uniqueEpochOwner = s.claims.forall(p => s.claims.forall(q => p._1 == q._1 implies p._2 == q._2))
  val safety = entryCoversEveryTimer and namedEntryStored and namedEntryCovers and releasedChangesSurvive and uniqueEpochOwner

  // ---- Witnesses: each claims a path is never taken, so a search that breaks one took it. ----
  val witnessReleasedTimer = not(s.released.size() > 0 and earliest(restorable.timers) != 0)
  val witnessReplaced = not(s.nextId >= 3 and restorable.current >= 2 and s.bucket.size() == 1)
  val witnessTakeover = not(s.epoch >= 2 and s.released.size() > 0 and earliest(restorable.timers) != 0)
  val witnessKeptAcrossOwners = not(earliest(restorable.timers) != 0 and restorable.current != 0
    and s.info.get(restorable.current).epoch < latestEpoch and s.bucket.contains(restorable.current) and s.released.size() > 0)
  val witnessDeleted = not(s.nextId >= 2 and s.bucket.size() == 0 and s.released.size() > 0)
  // An entry no saved or local table names, as a late PUT leaves behind.
  val witnessOrphan = not(s.bucket.exists(id => id != restorable.current
    and NODES.forall(n => not(i(n).open.live) and i(n).local.foldl(true, (acc, t) => acc and t.current != id))))
  // A file that landed after its sender stopped changed what a restore returns.
  val witnessLateFile = not(s.lateChanged)
  // An owner lost its check after saving a change.
  val witnessFencedAfterSave = not(s.epoch >= 2 and s.late.size() > 0 and s.released.size() > 0)
}
