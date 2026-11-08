// Picks schedules of execution.qnt for the real Rust engine to follow.
//
// Every action here is an execution.qnt action plus a record of what happened, which the
// Rust driver in crates/dst/src/execution_mbt.rs turns into real steps. Rust does several
// things by itself with no scheduler in between: it claims as soon as there is room,
// starts the next handler, starts a capture, starts a check, compacts a full log and
// closes an idle actor to make room. The model lets those wait, so here they are forced:
// while one is due nothing else may happen, and the driver compares states only once none
// is due.
//
// Some choices are left out so a run stays comparable, and docs/execution.md lists them:
// - One actor waits at a time, so the order of waiters does not matter.
// - A commit never fails, because nothing in a schedule can make real SQLite fail one.
// - A failed check does not land on a closing actor, whose close may have nothing in flight.
// - Time jumps wait for uploads and checks, or their retries would add requests.
module execution_mbt {
  import execution.* from "./execution"

  type Driver = { name: str, actor: int, msg: int, write: bool, send: bool, forced: bool }
  var driver: Driver
  pure val quiet: Driver = { name: "", actor: 0, msg: 0, write: false, send: false, forced: false }

  action mbtInit = all { s' = initial, driver' = { ...quiet, name: "init" } }

  // ---- What Rust does by itself ----
  def idleHere(a: int): bool = {
    val y = x(a)
    all { y.stage == "ready", y.phase == "none", y.mailbox == [], y.gate == [], y.batch == [], y.checkPhase == 0 }
  }
  val idleCount = ACTORS.filter(a => idleHere(a)).size()
  val closingCount = ACTORS.filter(a => x(a).stage == "closing").size()
  def loadDue(a: int): bool = all { s.mode == "live", x(a).stage == "waiting", not(x(a).zombie),
    loadingCount < LOADING_LIMIT, loadedCount < LOADED_LIMIT }
  def startDue(a: int): bool = {
    val y = x(a)
    all { s.mode == "live", y.stage == "ready", y.mailbox.length() > 0, y.cur == 0,
      y.log < LOG_LIMIT or y.resettable }
  }
  def captureDue(a: int): bool = {
    val y = x(a)
    all { y.snapshot, not(y.capturing), y.stage != "closing", y.shipped == y.durable, y.saved.length() > y.shipped }
  }
  def checkDue(a: int): bool = {
    val y = x(a)
    all { y.snapshot, y.checkPhase == 0, readyPrefix(y.gate, y.durable).length() > 0, LOADED_STAGES.contains(y.stage) }
  }
  def compactDue(a: int): bool = {
    val y = x(a)
    all { y.stage == "ready", y.phase == "none", not(y.capturing), y.log >= LOG_LIMIT, not(y.resettable),
      y.shipped == y.saved.length() }
  }
  val roomWanted = ACTORS.exists(a => x(a).stage == "waiting" and not(x(a).zombie)) and loadedCount >= LOADED_LIMIT
  def closeDue(a: int): bool = all { idleHere(a), x(a).snapshot, not(x(a).capturing),
    (roomWanted and closingCount == 0 and loadingCount < LOADING_LIMIT) or s.mode == "draining" }

  action forcedOn(a: int): bool =
    if (loadDue(a)) all { beginLoad(a), driver' = { ...quiet, name: "beginLoad", actor: a, forced: true } }
    else if (startDue(a)) all { startHandler(a), driver' = { ...quiet, name: "startHandler", actor: a, msg: x(a).mailbox[0], forced: true } }
    else if (captureDue(a)) all { captureStart(a), driver' = { ...quiet, name: "captureStart", actor: a, forced: true } }
    else if (checkDue(a)) all { checkStart(a), driver' = { ...quiet, name: "checkStart", actor: a, forced: true } }
    else if (compactDue(a)) all { checkpoint(a), driver' = { ...quiet, name: "compact", actor: a, forced: true } }
    else all { closeStart(a), driver' = { ...quiet, name: "closeStart", actor: a, forced: true } }
  val dueActors = ACTORS.filter(a => loadDue(a) or startDue(a) or captureDue(a) or checkDue(a) or compactDue(a) or closeDue(a))

  // ---- Choices the world makes ----
  // Nothing is out that a jump in time would make Rust send again.
  val outsideQuiet = ACTORS.forall(a => {
    val y = x(a)
    all { y.shipped == y.durable, y.checkPhase == 0, y.snapshot or y.stage == "unloaded" or y.stage == "waiting" }
  })
  val nothingRunning = ACTORS.forall(a => x(a).phase == "none")
  def noBuilding: bool = ACTORS.forall(a => not(Set("claiming", "restoring", "building", "rebuilding").contains(x(a).stage)))

  // One load waits at a time, counting a closing actor whose mail will start one.
  def waitsToLoad(a: int): bool = x(a).stage == "waiting" or (x(a).stage == "closing" and x(a).mailbox.length() > 0)
  def acceptable(i: int): bool = {
    val a = actorOf(i)
    val y = x(a)
    val starts = y.stage == "unloaded" or y.stage == "closing"
    all {
      not(starts) or ACTORS.forall(b => b == a or not(waitsToLoad(b))),
      y.stage != "unloaded" or loadedCount < LOADED_LIMIT or idleCount <= 1,
    }
  }
  action acceptOn(i: int, w: bool, d: bool): bool = all {
    acceptable(i), accept(i, w, d),
    driver' = { ...quiet, name: "accept", actor: actorOf(i), msg: i, write: w, send: d }
  }
  action resendOn(i: int): bool = all { resend(i), driver' = { ...quiet, name: "resend", msg: i } }
  action actorStep(a: int): bool = any {
    all { claimWon(a), driver' = { ...quiet, name: "claimWon", actor: a } },
    all { restored(a), driver' = { ...quiet, name: "restored", actor: a } },
    all { snapshotLand(a), driver' = { ...quiet, name: "snapshotLand", actor: a } },
    all { built(a), driver' = { ...quiet, name: "built", actor: a } },
    all { handlerWrite(a), driver' = { ...quiet, name: "handlerWrite", actor: a, msg: x(a).cur } },
    all { handlerSend(a), driver' = { ...quiet, name: "handlerSend", actor: a, msg: x(a).cur } },
    all { awaitEnd(a), driver' = { ...quiet, name: "awaitEnd", actor: a, msg: x(a).cur } },
    all { blockEnd(a), driver' = { ...quiet, name: "blockEnd", actor: a, msg: x(a).cur } },
    all { cancelTaken(a), driver' = { ...quiet, name: "cancelTaken", actor: a, msg: x(a).cur } },
    all { returnOk(a), driver' = { ...quiet, name: "returnOk", actor: a, msg: x(a).cur } },
    all { commit(a), driver' = { ...quiet, name: "commit", actor: a, msg: x(a).cur } },
    // A handler that returned OK past its limit rolls back. A commit that fails is left out.
    all { x(a).phase == "returnedFail" or x(a).cancelled, rollback(a),
      driver' = { ...quiet, name: "rollback", actor: a, msg: x(a).cur } },
    all { rebuilt(a), driver' = { ...quiet, name: "rebuilt", actor: a } },
    all { captureDone(a), driver' = { ...quiet, name: "captureDone", actor: a } },
    all { uploadLand(a), driver' = { ...quiet, name: "uploadLand", actor: a } },
    all { checkRead(a), driver' = { ...quiet, name: "checkRead", actor: a } },
    all { x(a).checkOK or x(a).stage != "closing", checkResponse(a),
      driver' = { ...quiet, name: "checkResponse", actor: a } },
    all { closeFinish(a), driver' = { ...quiet, name: "closeFinish", actor: a } },
  }
  action failStep(a: int): bool = any {
    all { returnFail(a), driver' = { ...quiet, name: "returnFail", actor: a, msg: x(a).cur } },
    all { awaitStart(a), driver' = { ...quiet, name: "awaitStart", actor: a, msg: x(a).cur } },
    all { blockStart(a), driver' = { ...quiet, name: "blockStart", actor: a, msg: x(a).cur } },
    all { deadline(a), driver' = { ...quiet, name: "deadline", actor: a, msg: x(a).cur } },
    all { buildFailed(a), driver' = { ...quiet, name: "buildFailed", actor: a } },
    all { zombieGone(a), driver' = { ...quiet, name: "zombieGone", actor: a } },
    all { steal(a), driver' = { ...quiet, name: "steal", actor: a } },
    // The idle timer. Only this actor may be ready to close when time jumps.
    all { idleHere(a), idleCount == 1, s.mode == "live", x(a).snapshot, outsideQuiet, nothingRunning, noBuilding,
      not(ACTORS.exists(b => x(b).stage == "waiting")), closeStart(a),
      driver' = { ...quiet, name: "idleClose", actor: a } },
    all { x(a).stage == "waiting", loadedCount >= LOADED_LIMIT or x(a).zombie, loadingCount < LOADING_LIMIT,
      outsideQuiet, noBuilding, noRoom(a), driver' = { ...quiet, name: "noRoom", actor: a } },
  }
  action nodeStep: bool = any {
    all { leaseStop, driver' = { ...quiet, name: "leaseStop" } },
    all { ACTORS.forall(a => not(x(a).zombie)), rejoin, driver' = { ...quiet, name: "rejoin" } },
    all { crash, driver' = { ...quiet, name: "crash" } },
    all { shutdown, driver' = { ...quiet, name: "shutdown" } },
  }

  action progressOn(a: int, i: int, w: bool, d: bool): bool = any { acceptOn(i, w, d), resendOn(i), actorStep(a) }

  action mbtStep = {
    nondet choice = 0.to(59).oneOf()
    nondet a = ACTORS.oneOf()
    nondet i = MSGS.oneOf()
    nondet w = Bool.oneOf()
    nondet d = Bool.oneOf()
    if (dueActors.size() > 0) {
      nondet b = dueActors.oneOf()
      forcedOn(b)
    }
    else if (choice == 0) any { nodeStep, progressOn(a, i, w, d) }
    else if (choice <= 12) any { failStep(a), progressOn(a, i, w, d) }
    else progressOn(a, i, w, d)
  }
}
