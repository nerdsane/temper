// Picks schedules of messaging.qnt for three real Messaging cores to follow.
//
// Every action here is a messaging.qnt action plus a record of what happened, which the Rust driver
// in crates/dst/src/messaging_mbt.rs turns into events. Rust does some things in one step where the
// model takes several: it transmits at once on an open connection, and a message for this node meets
// Execution's answer in the same step. Those steps are forced here: while one is due nothing else may
// happen, and the driver compares states only once none is due.
//
// Some choices are left out so a run stays comparable, and docs/messaging.md lists them:
// - One send at a time looks up, opens or waits out a delay. Rust shares a lookup and a connection
//   between sends, and the model gives each send its own. Two sends refused in one step can both
//   come to open on one node. Such an open can only succeed here, and both sends go on being compared.
//   A unit test covers one failing under two sends.
// - One send with a budget at a time, because a budget in Rust is time and in the model a count.
// - `budgetEnd` is out, because Rust ends a budget only when the next delay would pass it.
// - A caller's time limit ends a wait only when the other send has ended, because it moves the clock.
// - A node with a route to it and no connection does not crash. The model forgets that route, and
//   Rust cannot know.
// - The model can send straight to this node on an old route to itself. Rust keeps no such route and
//   looks up, so a send starts only when that lookup would agree.
// - A failed load needs room or a wait for room, because Rust hands a message over only then.
// - A write of the record with an unknown result does not end while this node's own message waits
//   behind it. Rust refuses that message as fenced, as the plan says, and a unit test holds it to
//   that. The model's frame has not arrived yet, so it meets the table instead.
module messaging_mbt {
  import messaging.* from "./messaging"

  type Driver = { name: str, m: int, a: int, n: int, w: bool, forced: bool }
  var driver: Driver
  pure val quiet: Driver = { name: "", m: 0, a: 0, n: 0, w: false, forced: false }

  action mbtInit = all { s' = initial, driver' = { ...quiet, name: "init" } }

  // ---- What keeps a run comparable ----
  pure val BUSY = Set("resolve", "open", "backoff")
  pure val ENDED = Set("idle", "done")
  def otherBusy(m: int): bool = BUSY.contains(c(otherOf(m)).st)
  val anyBusy = MSGS.exists(m => BUSY.contains(c(m).st))
  // Rust has one open for both of these sends, so it cannot fail for only one of them.
  def sharesAnOpen(m: int): bool = c(otherOf(m)).st == "open" and c(otherOf(m)).target == c(m).target
  def otherEnded(m: int): bool = ENDED.contains(c(otherOf(m)).st)
  def otherBudgeted(m: int): bool = {
    val y = c(otherOf(m))
    not(ENDED.contains(y.st)) and (y.helper or not(y.hasCaller))
  }
  // What a lookup would say now.
  val namedNow = if (s.owner != 0 and s.owner != SENDER) { if (s.leased.get(s.owner)) s.owner else SENDER } else SENDER
  val sendable = s.holds.get(SENDER) != 0 or s.route != SENDER or namedNow == SENDER
  def here(m: int, a: int): bool = k(m, a).node == SENDER
  def roomy(m: int, a: int): bool = k(m, a).mayWait or (if (k(m, a).node == 0) false else s.room.get(k(m, a).node) and s.epoch < MAX_EPOCH)

  // ---- What Rust does by itself ----
  def transmitDue(m: int): bool = {
    val y = c(m)
    y.st == "open" and y.attempt < LOOP_CAP and (if (y.target == SENDER) true else if (y.target == 0) false else s.conn.get(y.target))
  }
  val dueSends = MSGS.filter(m => transmitDue(m))
  def hereDue(p: (int, int)): bool = {
    val x = s.attempts.get(p)
    x.node == SENDER and (Set("reply", "unknown", "refused").contains(x.st)
      or (x.st == "wire" and not(writing(SENDER, p._1, p._2))))
  }
  val dueHere = tuples(MSGS, ATTEMPTS).filter(p => hereDue(p))

  def d(name: str, m: int, a: int): Driver = { ...quiet, name: name, m: m, a: a }
  def f(name: str, m: int, a: int): Driver = { ...quiet, name: name, m: m, a: a, forced: true }

  action forcedTransmit(m: int): bool = all { transmit(m), driver' = f("transmit", m, c(m).attempt + 1) }
  action forcedHere(m: int, a: int): bool = {
    val st = k(m, a).st
    if (st == "reply") all { replyArrive(m, a), driver' = f("replyArrive", m, a) }
    else if (st == "unknown") all { unknownArrive(m, a), driver' = f("unknownArrive", m, a) }
    else if (st == "refused") all { refusalArrive(m, a), driver' = f("refusalArrive", m, a) }
    else any {
      all { arrive(m, a), driver' = f("arrive", m, a) },
      all { arriveFull(m, a), driver' = f("arriveFull", m, a) },
      all { roomy(m, a), arriveHook(m, a), driver' = f("arriveHook", m, a) },
    }
  }

  // ---- Choices the world makes ----
  action sends(m: int, w: bool): bool = all { sendable, not(otherBusy(m)), w or not(otherBudgeted(m)),
    send(m, w), driver' = { ...d("send", m, 0), w: w } }
  action sendsWithBudget(m: int): bool = all { sendable, not(otherBusy(m)), not(otherBudgeted(m)),
    sendWithBudget(m), driver' = d("sendWithBudget", m, 0) }
  action lookups(m: int): bool = all { lookup(m), driver' = d("lookup", m, 0) }
  action opens(m: int): bool = all { transmit(m), driver' = d("transmit", m, c(m).attempt + 1) }
  action openFails(m: int): bool = all { not(sharesAnOpen(m)), openFail(m), driver' = d("openFail", m, 0) }
  action limitEnds(m: int): bool = all { otherEnded(m), waitLimit(m), driver' = d("waitLimit", m, 0) }
  action delayEnds(m: int): bool = all { backoffEnd(m), driver' = d("backoffEnd", m, 0) }
  action arrives(m: int, a: int): bool = all { not(here(m, a)), arrive(m, a), driver' = d("arrive", m, a) }
  action arrivesFull(m: int, a: int): bool = all { not(here(m, a)), arriveFull(m, a), driver' = d("arriveFull", m, a) }
  action arrivesHook(m: int, a: int): bool = all { not(here(m, a)), roomy(m, a), arriveHook(m, a), driver' = d("arriveHook", m, a) }
  action givesUp(m: int, a: int): bool = all { not(here(m, a)) or not(otherBusy(m)), giveUp(m, a), driver' = d("giveUp", m, a) }
  def ownWaitsBehind(m: int, a: int): bool = here(m, a) and ATTEMPTS.exists(b => {
    val x = k(otherOf(m), b)
    x.st == "wire" and x.node == SENDER
  })
  action givesUpUnknown(m: int, a: int, w: bool): bool = all { not(here(m, a)) or not(otherBusy(m)), not(ownWaitsBehind(m, a)), giveUpUnknown(m, a, w),
    driver' = { ...d("giveUpUnknown", m, a), w: w } }
  action roomFrees(m: int, a: int): bool = all { roomFreed(m, a), driver' = d("roomFreed", m, a) }
  action roomEnds(m: int, a: int): bool = all { not(here(m, a)) or not(otherBusy(m)), roomOut(m, a), driver' = d("roomOut", m, a) }
  action starts(m: int, a: int): bool = all { start(m, a), driver' = d("start", m, a) }
  action finishes(m: int, a: int): bool = all { finish(m, a), driver' = d("finish", m, a) }
  action releases(m: int, a: int): bool = all { release(m, a), driver' = d("release", m, a) }
  action replies(m: int, a: int): bool = all { not(here(m, a)), replyArrive(m, a), driver' = d("replyArrive", m, a) }
  action unknowns(m: int, a: int): bool = all { not(here(m, a)), unknownArrive(m, a), driver' = d("unknownArrive", m, a) }
  action refusals(m: int, a: int): bool = all { not(here(m, a)), not(otherBusy(m)), refusalArrive(m, a), driver' = d("refusalArrive", m, a) }
  action drops(m: int, a: int): bool = all { dropWire(m, a), driver' = d("dropWire", m, a) }
  def w(name: str, n: int): Driver = { ...quiet, name: name, n: n }
  action claims(n: int): bool = all { otherClaim(n), driver' = w("otherClaim", n) }
  action evicts(n: int): bool = all { evict(n), driver' = w("evict", n) }
  action lapses(n: int): bool = all { lapse(n), driver' = w("lapse", n) }
  action crashes(n: int): bool = all { s.conn.get(n) or s.route != n, crash(n), driver' = w("crash", n) }
  action restarts(n: int): bool = all { restart(n), driver' = w("restart", n) }
  action fences(n: int): bool = all { n != SENDER or not(anyBusy), fence(n), driver' = w("fence", n) }
  action breaks(n: int): bool = all { breakConn(n), driver' = w("breakConn", n) }
  action roomChanges(n: int): bool = all { setRoom(n), driver' = w("setRoom", n) }
  action idle: bool = all { s' = s, driver' = { ...quiet, name: "idle" } }

  // Weighted as `simStep` is, so a send lives long enough to reach its limits.
  action freeStep: bool = {
    nondet n = NODES.oneOf()
    // Mostly a send that can still do something, or most choices come to nothing.
    val going = MSGS.filter(q => c(q).st != "done" and (q == 1 or c(1).st != "idle"))
    nondet m = (if (going.size() == 0) MSGS else going).oneOf()
    val made = ATTEMPTS.filter(a => not(Set("none", "gone").contains(k(m, a).st)))
    nondet a = (if (made.size() == 0) Set(1) else made).oneOf()
    nondet choice = 0.to(29).oneOf()
    nondet b = Bool.oneOf()
    // A frame left behind by a broken connection, whose send may have ended, so `going` would skip it.
    val lost = tuples(MSGS, ATTEMPTS).filter(p => s.attempts.get(p).st == "wire" and not(here(p._1, p._2))
      and (if (s.attempts.get(p).node == 0) false else not(s.conn.get(s.attempts.get(p).node))))
    nondet l = (if (lost.size() == 0) Set((1, 1)) else lost).oneOf()
    // Rare steps get choices of their own: `setRoom` and `idle` can always happen, so in one group
    // they would take nearly every pick.
    if (lost.size() > 0 and choice <= 5) drops(l._1, l._2)
    else if (choice == 0) any { crashes(n), limitEnds(m), idle }
    else if (choice == 1) any { breaks(n), idle }
    else if (choice == 2) any { breaks(n), idle }
    else if (choice <= 5) any { claims(n), evicts(n), lapses(n), restarts(n), idle }
    else if (choice <= 9) any { roomChanges(n), idle }
    else if (choice <= 11) any { fences(n), idle }
    else if (choice == 12) any { openFails(m), roomEnds(m, a), unknowns(m, a), idle }
    else if (choice <= 15) any { givesUp(m, a), givesUpUnknown(m, a, b), idle }
    else if (choice <= 17) any { arrivesFull(m, a), arrivesHook(m, a), roomFrees(m, a), idle }
    else any { sends(m, b), sendsWithBudget(m), lookups(m), opens(m), openFails(m), delayEnds(m), arrives(m, a), roomFrees(m, a),
      starts(m, a), finishes(m, a), releases(m, a), replies(m, a), unknowns(m, a), refusals(m, a), idle }
  }

  action mbtStep: bool =
    if (dueSends.size() > 0) { nondet m = dueSends.oneOf() forcedTransmit(m) }
    else if (dueHere.size() > 0) { nondet p = dueHere.oneOf() forcedHere(p._1, p._2) }
    else freeStep
}
