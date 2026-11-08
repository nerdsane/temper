// Whether a due timer's actor gets woken, however nodes come and go. One actor with one timer and one
// wake entry, whose key names no node, and one owner record, which does. One elected scanner scans, and
// its wake goes where the record says, or stays with the scanner if the record's lease has run out. On
// its way the wake can be lost, meet a dead node, or meet a node that owns the actor no longer, which
// says who does. Node 2 knows a route to the actor, which it uses with no lookup until something takes
// it away, so its wake can meet a node that has stopped with its process up and its connections open.
// Node 1 may die and never return, or stop and stay stopped. Node 2 always returns. Faults are bounded,
// so a run eventually has a stable set of live nodes.
module timer_scan {
  pure val NODES = Set(1, 2)
  pure val MAX_CRASHES = 3
  pure val MAX_LOST = 2
  pure val MAX_MOVES = 2
  pure val DUE_MINUTE = 1
  pure val MAX_MINUTE = 2
  var minute: int
  var up: int -> bool
  var leased: int -> bool        // A dead node's lease stands for a while, and a lookup still names it.
  var hasEntry: bool
  var cursor: int -> int         // Where a scanner's listing starts. Always 0 in the protocol.
  var scanner: int               // The elected scanner, 0 for none.
  var owner: int                 // The node the owner record names, 0 for none.
  var wake: int                  // Where a wake on its way is going, 0 for none.
  var loadedOn: int              // The node the actor is loaded on, 0 for none.
  var fired: bool
  var crashes: int
  var lost: int
  var moves: int
  var stopped: bool              // Node 1 has stopped with its process up. It loads and scans nothing.
  var route: int                 // Where node 2 sends a wake with no lookup, 0 for none.
  var mutName: str

  // TLC refuses an action used by two initializers, so each starting point is written out.
  action init = all { minute' = 0, up' = NODES.mapBy(_ => true), leased' = NODES.mapBy(_ => true),
    hasEntry' = true, cursor' = NODES.mapBy(_ => 0), scanner' = 0, owner' = 1, wake' = 0, loadedOn' = 0,
    fired' = false, crashes' = 0, lost' = 0, moves' = 0, stopped' = false, route' = 1, mutName' = "NONE" }
  action init_SCANNER_NEVER_REPLACED = all { minute' = 0, up' = NODES.mapBy(_ => true), leased' = NODES.mapBy(_ => true),
    hasEntry' = true, cursor' = NODES.mapBy(_ => 0), scanner' = 0, owner' = 1, wake' = 0, loadedOn' = 0,
    fired' = false, crashes' = 0, lost' = 0, moves' = 0, stopped' = false, route' = 1, mutName' = "SCANNER_NEVER_REPLACED" }
  action init_SCAN_FROM_NOW = all { minute' = 0, up' = NODES.mapBy(_ => true), leased' = NODES.mapBy(_ => true),
    hasEntry' = true, cursor' = NODES.mapBy(_ => 0), scanner' = 0, owner' = 1, wake' = 0, loadedOn' = 0,
    fired' = false, crashes' = 0, lost' = 0, moves' = 0, stopped' = false, route' = 1, mutName' = "SCAN_FROM_NOW" }
  action init_DELETE_ENTRY_ON_WAKE = all { minute' = 0, up' = NODES.mapBy(_ => true), leased' = NODES.mapBy(_ => true),
    hasEntry' = true, cursor' = NODES.mapBy(_ => 0), scanner' = 0, owner' = 1, wake' = 0, loadedOn' = 0,
    fired' = false, crashes' = 0, lost' = 0, moves' = 0, stopped' = false, route' = 1, mutName' = "DELETE_ENTRY_ON_WAKE" }
  action init_STOPPED_TAKES_WAKE = all { minute' = 0, up' = NODES.mapBy(_ => true), leased' = NODES.mapBy(_ => true),
    hasEntry' = true, cursor' = NODES.mapBy(_ => 0), scanner' = 0, owner' = 1, wake' = 0, loadedOn' = 0,
    fired' = false, crashes' = 0, lost' = 0, moves' = 0, stopped' = false, route' = 1, mutName' = "STOPPED_TAKES_WAKE" }
  action init_WAKE_STAYS_ON_SCANNER = all { minute' = 0, up' = NODES.mapBy(_ => true), leased' = NODES.mapBy(_ => true),
    hasEntry' = true, cursor' = NODES.mapBy(_ => 0), scanner' = 0, owner' = 1, wake' = 0, loadedOn' = 0,
    fired' = false, crashes' = 0, lost' = 0, moves' = 0, stopped' = false, route' = 1, mutName' = "WAKE_STAYS_ON_SCANNER" }

  // What a lookup says: the record names a node whose lease stands.
  def ownerNamed = owner != 0 and leased.get(owner)
  def isStopped(n) = n == 1 and stopped
  // WAKE_STAYS_ON_SCANNER: every wake goes back to the node whose scan found it.
  def wakeGoesTo(n) =
    if (mutName == "WAKE_STAYS_ON_SCANNER") n
    else if (n == 2 and route != 0) route
    else if (ownerNamed) owner
    else n

  action tick = all { minute < MAX_MINUTE, minute' = minute + 1,
    up' = up, leased' = leased, hasEntry' = hasEntry, cursor' = cursor, scanner' = scanner, owner' = owner,
    wake' = wake, loadedOn' = loadedOn, fired' = fired, crashes' = crashes, lost' = lost, moves' = moves, stopped' = stopped, route' = route, mutName' = mutName }
  // A dead scanner's record expires, so another node can win the election. A dead node's lease goes on
  // standing until `lapse`.
  action crash(n) = all { up.get(n), crashes < MAX_CRASHES, crashes' = crashes + 1, minute' = minute,
    up' = up.set(n, false), leased' = leased, scanner' = if (scanner == n and mutName != "SCANNER_NEVER_REPLACED") 0 else scanner,
    loadedOn' = if (loadedOn == n) 0 else loadedOn, hasEntry' = hasEntry, cursor' = cursor, owner' = owner,
    wake' = wake, fired' = fired, lost' = lost, moves' = moves, stopped' = if (n == 1) false else stopped,
    route' = if (n == 2 or route == n) 0 else route, mutName' = mutName }
  // A node that stops holds nothing and keeps its connections, and nothing here ends its process. A
  // scanner's record is taken over in time, as a dead one's is.
  action stop = all { up.get(1), not(stopped), stopped' = true, minute' = minute, up' = up, leased' = leased,
    scanner' = if (scanner == 1 and mutName != "SCANNER_NEVER_REPLACED") 0 else scanner,
    loadedOn' = if (loadedOn == 1) 0 else loadedOn, hasEntry' = hasEntry, cursor' = cursor, owner' = owner,
    wake' = wake, fired' = fired, crashes' = crashes, lost' = lost, moves' = moves, route' = route, mutName' = mutName }
  // No lease is renewed by a dead node or by one that has stopped.
  action lapse(n) = all { not(up.get(n)) or isStopped(n), leased.get(n), leased' = leased.set(n, false), minute' = minute, up' = up,
    hasEntry' = hasEntry, cursor' = cursor, scanner' = scanner, owner' = owner, wake' = wake, loadedOn' = loadedOn,
    fired' = fired, crashes' = crashes, lost' = lost, moves' = moves, stopped' = stopped, route' = route, mutName' = mutName }
  action restart(n) = all { not(up.get(n)), up' = up.set(n, true), leased' = leased.set(n, true), minute' = minute,
    cursor' = cursor, hasEntry' = hasEntry, scanner' = scanner, owner' = owner, wake' = wake, loadedOn' = loadedOn,
    fired' = fired, crashes' = crashes, lost' = lost, moves' = moves, stopped' = stopped, route' = route, mutName' = mutName }
  // SCAN_FROM_NOW: a new scanner starts listing at the current minute and misses older entries.
  action elect(n) = all { up.get(n), not(isStopped(n)), scanner == 0, scanner' = n, minute' = minute,
    cursor' = if (mutName == "SCAN_FROM_NOW") cursor.set(n, minute) else cursor,
    up' = up, leased' = leased, hasEntry' = hasEntry, owner' = owner, wake' = wake, loadedOn' = loadedOn, fired' = fired,
    crashes' = crashes, lost' = lost, moves' = moves, stopped' = stopped, route' = route, mutName' = mutName }
  // A message or a takeover gives the actor to another node, while no node has it loaded.
  action moved(n) = all { up.get(n), not(isStopped(n)), owner != n, loadedOn == 0, moves < MAX_MOVES, moves' = moves + 1, owner' = n,
    minute' = minute, up' = up, leased' = leased, hasEntry' = hasEntry, cursor' = cursor, scanner' = scanner, wake' = wake,
    loadedOn' = loadedOn, fired' = fired, crashes' = crashes, lost' = lost, stopped' = stopped, route' = route, mutName' = mutName }
  // Only the elected scanner scans.
  def mayScan(n) = up.get(n) and not(isStopped(n)) and scanner == n
  // The scan lists the oldest entries first, so every folder that has come due is seen. A later scan may
  // send another wake while one is out only if it is lost, so this model has one out at a time.
  action scan(n) = all { mayScan(n), hasEntry, not(fired), loadedOn == 0, wake == 0, DUE_MINUTE <= minute, DUE_MINUTE >= cursor.get(n),
    wake' = wakeGoesTo(n), hasEntry' = mutName != "DELETE_ENTRY_ON_WAKE", minute' = minute, up' = up, leased' = leased,
    cursor' = cursor, scanner' = scanner, owner' = owner, loadedOn' = loadedOn, fired' = fired, crashes' = crashes,
    lost' = lost, moves' = moves, stopped' = stopped,
    route' = if (n != 2) route else if (wakeGoesTo(2) == 2) 0 else wakeGoesTo(2), mutName' = mutName }
  // A wake reaches its node. A dead node takes nothing, the entry stays and the broken connection takes
  // the route. A node the record does not name refuses, and the wake goes on to the node it names.
  // WAKE_STAYS_ON_SCANNER: the refusal reaches nobody, and the entry stays. A stopped node the record
  // names, or that may claim the actor, can load nothing, so it refuses and the route goes.
  // STOPPED_TAKES_WAKE: it says the wake got there, and the route stays. Any other node loads the actor
  // and takes the record.
  action arrive = all { wake != 0,
    if (not(up.get(wake))) all { wake' = 0, loadedOn' = loadedOn, owner' = owner, route' = if (route == wake) 0 else route }
    else if (ownerNamed and owner != wake)
      all { wake' = if (mutName == "WAKE_STAYS_ON_SCANNER") 0 else owner, loadedOn' = loadedOn, owner' = owner,
            route' = if (mutName == "WAKE_STAYS_ON_SCANNER") route else if (route == 0) 0 else owner }
    else if (isStopped(wake))
      all { wake' = 0, loadedOn' = loadedOn, owner' = owner, route' = if (mutName == "STOPPED_TAKES_WAKE") route else 0 }
    else all { wake' = 0, loadedOn' = wake, owner' = wake, route' = route },
    minute' = minute, up' = up, leased' = leased, hasEntry' = hasEntry, cursor' = cursor, scanner' = scanner,
    fired' = fired, crashes' = crashes, lost' = lost, moves' = moves, stopped' = stopped, mutName' = mutName }
  action loseWake = all { wake != 0, lost < MAX_LOST, lost' = lost + 1, wake' = 0,
    minute' = minute, up' = up, leased' = leased, hasEntry' = hasEntry, cursor' = cursor, scanner' = scanner, owner' = owner,
    loadedOn' = loadedOn, fired' = fired, crashes' = crashes, moves' = moves, stopped' = stopped, route' = route, mutName' = mutName }
  action fire = all { loadedOn != 0, minute >= DUE_MINUTE, not(fired), fired' = true,
    hasEntry' = false, minute' = minute, up' = up, leased' = leased, cursor' = cursor, scanner' = scanner, owner' = owner,
    wake' = wake, loadedOn' = loadedOn, crashes' = crashes, lost' = lost, moves' = moves, stopped' = stopped, route' = route, mutName' = mutName }
  action done = all { minute' = minute, up' = up, leased' = leased, hasEntry' = hasEntry, cursor' = cursor, scanner' = scanner,
    owner' = owner, wake' = wake, loadedOn' = loadedOn, fired' = fired, crashes' = crashes, lost' = lost, moves' = moves, stopped' = stopped, route' = route, mutName' = mutName }

  action step = any {
    tick, fire, done, arrive, loseWake,
    stop,
    { nondet n = NODES.oneOf() any { crash(n), lapse(n), restart(n), elect(n), scan(n), moved(n) } }
  }
  val vars = (minute, up, leased, hasEntry, cursor, scanner, owner, wake, loadedOn, fired, crashes, lost, moves, stopped, route, mutName)
  // Crashes, stops, lost wakes and moves are not fair, and node 1's restart is not fair, so it may stay
  // dead or stopped.
  temporal fair = all {
    weakFair(tick, vars), weakFair(fire, vars), weakFair(arrive, vars), weakFair(restart(2), vars),
    NODES.forall(n => all { weakFair(elect(n), vars), weakFair(scan(n), vars), weakFair(lapse(n), vars) })
  }
  // G1: the timer fires, whichever nodes crash and whoever is elected.
  temporal timerFires = fair implies eventually(fired)
}
