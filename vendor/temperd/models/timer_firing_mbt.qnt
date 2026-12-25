// Picks schedules of timer_firing.qnt for the real Rust engine to follow.
//
// Every action here is a timer_firing.qnt action plus a record of what happened, which the driver
// in crates/dst/src/timers_mbt.rs turns into real steps. Rust does some things by itself with no
// scheduler in between: it learns the earliest deadline at each commit, and it starts the next
// run as soon as one can start. The model lets those wait, so here they are forced: while one is
// due nothing else may happen, and the driver compares states only once none is due.
//
// Some choices are left out so a run stays comparable, and docs/timers.md lists them:
// - The hint is never stale, because Rust's is updated in the step that commits.
// - With both waiting and nothing run yet, the timer goes first, as Rust chooses.
// - A timer handler does no writes of its own, and each setting's firings are fixed when it is set.
// - A give-up run succeeds, as the test actor's on_give_up does.
module timer_firing_mbt {
  import timer_firing.* from "./timer_firing"

  type Driver = { name: str, k: int, d: int, n: int, m: int, fail: int, forced: bool }
  var driver: Driver
  // How many firings of each setting fail before one succeeds.
  var fates: int -> int
  pure val quiet: Driver = { name: "", k: 0, d: 0, n: 0, m: 0, fail: 0, forced: false }

  action mbtInit = all { s' = initial, driver' = { ...quiet, name: "init" }, fates' = Map() }

  def hintStale = s.hint != earliestOf(s.saved)
  def timerReady = idle and dueNow != 0
  def messageReady = idle and s.mailbox.length() > 0
  val retryName = s.awaitingRetry.fold(0, (b, k) => if (b == 0 or k < b) k else b)
  def startsTimer = timerReady and (not(messageReady) or s.last != "timer")
  def startsMessage = messageReady and (not(timerReady) or s.last == "timer")
  def fate(g: int): int = if (fates.keys().contains(g)) fates.get(g) else 0

  action keep = fates' = fates
  action forced: bool =
    if (hintStale) all { learn, driver' = { ...quiet, name: "learn", forced: true }, keep }
    else if (idle and s.awaitingRetry.size() > 0) all { retryRun(retryName),
      driver' = { ...quiet, name: "retryRun", k: retryName, forced: true }, keep }
    else if (startsTimer) all { startTimer(dueNow),
      driver' = { ...quiet, name: "startTimer", k: dueNow, forced: true }, keep }
    else all { startMessage, driver' = { ...quiet, name: "startMessage", m: s.mailbox[0], forced: true }, keep }

  // ---- Choices the world makes ----
  action choose(k: int, d: int, n: int, m: int, f: int): bool = any {
    all { tick, driver' = { ...quiet, name: "tick" }, keep },
    all { send(m), driver' = { ...quiet, name: "send", m: m }, keep },
    all { store, driver' = { ...quiet, name: "store" }, keep },
    all { s.cur.kind == "message", handlerSet(k, d, n), f <= n + 1,
      driver' = { ...quiet, name: "handlerSet", k: k, d: d, n: n, fail: f }, fates' = fates.put(s.nextGen, f) },
    all { s.cur.kind == "message", handlerCancel(k), driver' = { ...quiet, name: "handlerCancel", k: k }, keep },
    all { s.cur.kind == "message" or (s.cur.kind == "timer" and (s.cur.giveUp or s.cur.attempt >= fate(s.cur.gen))), succeed,
      driver' = { ...quiet, name: "succeed", k: s.cur.name, m: if (s.cur.kind == "message") s.cur.name else 0 }, keep },
    all { s.cur.kind == "message" or (s.cur.kind == "timer" and not(s.cur.giveUp) and s.cur.attempt < fate(s.cur.gen)), failRun,
      driver' = { ...quiet, name: "failRun", k: s.cur.name, m: if (s.cur.kind == "message") s.cur.name else 0 }, keep },
  }

  action mbtStep = {
    nondet c = 0.to(29).oneOf()
    nondet k = NAMES.oneOf()
    nondet d = DEADLINES.oneOf()
    nondet n = RETRIES.oneOf()
    nondet m = MESSAGES.oneOf()
    nondet f = 0.to(2).oneOf()
    if (hintStale or (idle and (s.awaitingRetry.size() > 0 or timerReady or messageReady))) forced
    else if (c == 0) all { crash, driver' = { ...quiet, name: "crash" }, keep }
    else choose(k, d, n, m, f)
  }
}
