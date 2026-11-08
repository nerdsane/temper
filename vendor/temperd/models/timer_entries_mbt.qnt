// Picks schedules of timer_entries.qnt for the real Rust engine to follow.
//
// Every action here is a timer_entries.qnt action plus a record of what happened, which the driver
// in crates/dst/src/timers_mbt.rs turns into real steps. Rust does some things by itself: it starts
// a check as soon as a ticket is ready, moves an entry that woke it early, and fires a due timer.
// The model lets those wait, so here they are forced, and the driver compares states only once
// none is due.
//
// Some choices are left out so a run stays comparable, and docs/timers.md lists them:
// - An actor does not unload, because the idle timer has no place in this model's clock.
// - A rollback happens only to a message's run whose entry was taken, by its time limit. Rust
//   cannot roll back a run that has been told to commit. Rust's error waits in the gate like a
//   reply, which the model has no ticket for, so a rollback here is one whose check is next and passes.
// - A PUT with a live sender is not lost, because Rust would send it again and the model does not.
// - Time moves only with no change open and no request out that a jump would make Rust repeat.
module timer_entries_mbt {
  import timer_entries.* from "./timer_entries"

  type Driver = { name: str, n: int, k: int, d: int, id: int, op: int, e: int, forced: bool }
  var driver: Driver
  // Nodes whose open change came from a message, as a timer's or a library run's cannot roll back.
  var fromMessage: Set[int]
  pure val quiet: Driver = { name: "", n: 0, k: 0, d: 0, id: 0, op: 0, e: 0, forced: false }

  action mbtInit = all { s' = initial, driver' = { ...quiet, name: "init" }, fromMessage' = Set() }

  // ---- What Rust does by itself ----
  def checkDue(n: int): bool = {
    val y = i(n)
    all { y.phase == "active", y.snap, y.checkPhase == 0, ready(y).length() > 0 }
  }
  def tableOf(n: int): Table = lastOf(i(n).local)
  def reconcileDue(n: int): bool = {
    val y = i(n)
    val t = tableOf(n)
    val e = earliest(t.timers)
    all { y.phase == "active", not(y.open.live), t.current != 0, e != 0,
      s.info.get(t.current).minute < minute(e), s.info.get(t.current).minute <= minute(s.clock),
      s.nextId <= MAX_IDS, s.nextOp <= MAX_OPS }
  }
  def fireDue(n: int): bool = {
    val y = i(n)
    val e = earliest(tableOf(n).timers)
    all { y.phase == "active", not(y.open.live), e != 0, e <= s.clock, s.nextOp <= MAX_OPS, not(reconcileDue(n)) }
  }
  def firstDue(n: int): int = {
    val t = tableOf(n).timers
    NAMES.fold(0, (b, k) => if (t.get(k) == earliest(t) and (b == 0 or k < b)) k else b)
  }
  // Rust would run this, and the model's bounds have no room for it, so the trace ends here.
  def outOfRoom(n: int): bool = {
    val y = i(n)
    val t = tableOf(n)
    val e = earliest(t.timers)
    val moves = t.current != 0 and e != 0 and s.info.get(t.current).minute < minute(e)
      and s.info.get(t.current).minute <= minute(s.clock)
    all { y.phase == "active", not(y.open.live), e != 0, e <= s.clock or moves,
      s.nextOp > MAX_OPS or (moves and s.nextId > MAX_IDS) }
  }
  val stuck = NODES.exists(n => outOfRoom(n))
  val checkNodes = NODES.filter(n => checkDue(n))
  val reconcileNodes = NODES.filter(n => reconcileDue(n))
  val fireNodes = NODES.filter(n => fireDue(n))
  action keep = fromMessage' = fromMessage

  action forcedOn: bool =
    if (checkNodes.size() > 0) {
      nondet n = checkNodes.oneOf()
      all { checkStart(n), driver' = { ...quiet, name: "checkStart", n: n, forced: true }, keep }
    }
    else if (reconcileNodes.size() > 0) {
      nondet n = reconcileNodes.oneOf()
      all { reconcile(n), driver' = { ...quiet, name: "reconcile", n: n, id: s.nextId, op: s.nextOp, forced: true },
        fromMessage' = fromMessage.exclude(Set(n)) }
    }
    else {
      nondet n = fireNodes.oneOf()
      val k = firstDue(n)
      all { fire(n, k), driver' = { ...quiet, name: "fire", n: n, k: k, id: s.nextId, op: s.nextOp, forced: true },
        fromMessage' = fromMessage.exclude(Set(n)) }
    }

  // ---- Choices the world makes ----
  // Nothing is out that a jump in time would make Rust send again.
  val timeQuiet = all {
    s.puts.size() == 0,
    NODES.forall(n => {
      val y = i(n)
      all { not(y.open.live), y.checkPhase == 0, y.shipped == y.durable, y.phase == "none" or y.phase == "active", y.phase != "active" or y.snap }
    }),
  }
  def livePut(id: int): bool = NODES.exists(n => i(n).open.live and i(n).open.entry == id)

  action choose(n: int, k: int, d: int, id: int): bool = any {
    all { NODES.forall(p => p == n or i(p).phase != "claimed"), claim(n), driver' = { ...quiet, name: "claim", n: n }, keep },
    all { restore(n), driver' = { ...quiet, name: "restore", n: n }, keep },
    all { snapshotLand(n), driver' = { ...quiet, name: "snapshotLand", n: n }, keep },
    all { timeQuiet, tick, driver' = { ...quiet, name: "tick" }, keep },
    all { setTimer(n, k, d), driver' = { ...quiet, name: "setTimer", n: n, k: k, d: d, id: s.nextId, op: s.nextOp },
      fromMessage' = fromMessage.union(Set(n)) },
    all { cancelTimer(n, k), driver' = { ...quiet, name: "cancelTimer", n: n, k: k, id: s.nextId, op: s.nextOp },
      fromMessage' = fromMessage.union(Set(n)) },
    all { commit(n), driver' = { ...quiet, name: "commit", n: n, op: i(n).open.op, id: i(n).open.entry }, keep },
    all { fromMessage.contains(n), i(n).open.entry != 0, s.owner == n, s.epoch == i(n).epoch,
      i(n).snap, i(n).gate == [], i(n).batch == [], i(n).checkPhase == 0, i(n).durable == i(n).local.length() - 1,
      rollback(n),
      driver' = { ...quiet, name: "rollback", n: n, op: i(n).open.op, id: i(n).open.entry }, keep },
    all { wakeStale(n, id), driver' = { ...quiet, name: "wakeStale", n: n, id: id }, keep },
    all { capture(n), driver' = { ...quiet, name: "capture", n: n }, keep },
    all { uploadLand(n), driver' = { ...quiet, name: "uploadLand", n: n }, keep },
    all { checkRead(n), driver' = { ...quiet, name: "checkRead", n: n }, keep },
    all { checkResponse(n), driver' = { ...quiet, name: "checkResponse", n: n }, keep },
    all { putLand(id), driver' = { ...quiet, name: "putLand", id: id }, keep },
    all { delLand(id), driver' = { ...quiet, name: "delLand", id: id }, keep },
    all { s.late.size() > 0, { nondet f = s.late.oneOf()
      all { lateLand(f), driver' = { ...quiet, name: "lateLand", e: f.epoch }, keep } } },
  }
  action fault(n: int, id: int): bool = any {
    all { crash(n), driver' = { ...quiet, name: "crash", n: n }, fromMessage' = fromMessage.exclude(Set(n)) },
    all { not(livePut(id)), putLost(id), driver' = { ...quiet, name: "putLost", id: id }, keep },
    all { delLost(id), driver' = { ...quiet, name: "delLost", id: id }, keep },
    all { s.late.size() > 0, { nondet f = s.late.oneOf()
      all { lateLost(f), driver' = { ...quiet, name: "lateLost", e: f.epoch }, keep } } },
  }

  action mbtStep = {
    nondet c = 0.to(11).oneOf()
    nondet n = NODES.oneOf()
    nondet k = NAMES.oneOf()
    nondet d = DEADLINES.oneOf()
    nondet id = 1.to(MAX_IDS).oneOf()
    if (stuck) all { s' = s, driver' = { ...quiet, name: "end" }, keep }
    else if (checkNodes.size() > 0 or reconcileNodes.size() > 0 or fireNodes.size() > 0) forcedOn
    else if (c <= 1) any { fault(n, id), choose(n, k, d, id) }
    else choose(n, k, d, id)
  }
}
