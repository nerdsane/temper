// Whether a due timer's actor gets woken, however nodes come and go. One actor
// with one timer and one wake entry, whose key names no node. One elected scanner scans. Node 1 may
// die and never return. Node 2 always returns. Faults are bounded, so a run eventually has a stable
// set of live nodes.
module timer_scan {
  pure val NODES = Set(1, 2)
  pure val MAX_CRASHES = 3
  pure val DUE_MINUTE = 1
  pure val MAX_MINUTE = 2
  var minute: int
  var up: int -> bool
  var hasEntry: bool
  var cursor: int -> int         // Where a scanner's listing starts. Always 0 in the protocol.
  var scanner: int               // The elected scanner, 0 for none.
  var loadedOn: int              // The node the actor is loaded on, 0 for none.
  var fired: bool
  var crashes: int
  var mutName: str

  // TLC refuses an action used by two initializers, so each starting point is written out.
  action init = all { minute' = 0, up' = NODES.mapBy(_ => true), hasEntry' = true, cursor' = NODES.mapBy(_ => 0),
    scanner' = 0, loadedOn' = 0, fired' = false, crashes' = 0, mutName' = "NONE" }
  action init_SCANNER_NEVER_REPLACED = all { minute' = 0, up' = NODES.mapBy(_ => true), hasEntry' = true, cursor' = NODES.mapBy(_ => 0),
    scanner' = 0, loadedOn' = 0, fired' = false, crashes' = 0, mutName' = "SCANNER_NEVER_REPLACED" }
  action init_SCAN_FROM_NOW = all { minute' = 0, up' = NODES.mapBy(_ => true), hasEntry' = true, cursor' = NODES.mapBy(_ => 0),
    scanner' = 0, loadedOn' = 0, fired' = false, crashes' = 0, mutName' = "SCAN_FROM_NOW" }
  action init_DELETE_ENTRY_ON_WAKE = all { minute' = 0, up' = NODES.mapBy(_ => true), hasEntry' = true, cursor' = NODES.mapBy(_ => 0),
    scanner' = 0, loadedOn' = 0, fired' = false, crashes' = 0, mutName' = "DELETE_ENTRY_ON_WAKE" }

  action tick = all { minute < MAX_MINUTE, minute' = minute + 1,
    up' = up, hasEntry' = hasEntry, cursor' = cursor, scanner' = scanner, loadedOn' = loadedOn,
    fired' = fired, crashes' = crashes, mutName' = mutName }
  // A dead scanner's record expires, so another node can win the election.
  action crash(n) = all { up.get(n), crashes < MAX_CRASHES, crashes' = crashes + 1, minute' = minute,
    up' = up.set(n, false), scanner' = if (scanner == n and mutName != "SCANNER_NEVER_REPLACED") 0 else scanner,
    loadedOn' = if (loadedOn == n) 0 else loadedOn, hasEntry' = hasEntry, cursor' = cursor,
    fired' = fired, mutName' = mutName }
  action restart(n) = all { not(up.get(n)), up' = up.set(n, true), minute' = minute,
    cursor' = cursor,
    hasEntry' = hasEntry, scanner' = scanner, loadedOn' = loadedOn, fired' = fired, crashes' = crashes, mutName' = mutName }
  // SCAN_FROM_NOW: a new scanner starts listing at the current minute and misses older entries.
  action elect(n) = all { up.get(n), scanner == 0, scanner' = n, minute' = minute,
    cursor' = if (mutName == "SCAN_FROM_NOW") cursor.set(n, minute) else cursor,
    up' = up, hasEntry' = hasEntry, loadedOn' = loadedOn, fired' = fired,
    crashes' = crashes, mutName' = mutName }
  // Only the elected scanner scans.
  def mayScan(n) = up.get(n) and scanner == n
  // The scan lists the oldest entries first, so every folder that has come due is seen.
  action scan(n) = all { mayScan(n), hasEntry, not(fired), loadedOn == 0, DUE_MINUTE <= minute, DUE_MINUTE >= cursor.get(n),
    loadedOn' = n, hasEntry' = mutName != "DELETE_ENTRY_ON_WAKE", minute' = minute, up' = up,
    cursor' = cursor, scanner' = scanner, fired' = fired, crashes' = crashes, mutName' = mutName }
  action fire = all { loadedOn != 0, minute >= DUE_MINUTE, not(fired), fired' = true,
    hasEntry' = false, minute' = minute, up' = up, cursor' = cursor, scanner' = scanner,
    loadedOn' = loadedOn, crashes' = crashes, mutName' = mutName }
  action done = all { minute' = minute, up' = up, hasEntry' = hasEntry, cursor' = cursor, scanner' = scanner,
    loadedOn' = loadedOn, fired' = fired, crashes' = crashes, mutName' = mutName }

  action step = any {
    tick, fire, done,
    { nondet n = NODES.oneOf() any { crash(n), restart(n), elect(n), scan(n) } }
  }
  val vars = (minute, up, hasEntry, cursor, scanner, loadedOn, fired, crashes, mutName)
  // Crashes are not fair, and node 1's restart is not fair, so it may stay dead.
  temporal fair = all {
    weakFair(tick, vars), weakFair(fire, vars), weakFair(restart(2), vars),
    NODES.forall(n => all { weakFair(elect(n), vars), weakFair(scan(n), vars) })
  }
  // G1: the timer fires, whichever nodes crash and whoever is elected.
  temporal timerFires = fair implies eventually(fired)
}
