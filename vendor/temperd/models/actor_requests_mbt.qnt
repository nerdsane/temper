// Picks schedules of actor_requests.qnt for a real cluster to follow. The model itself is untouched: this module adds which step
// was taken, for crates/testing/src/model/drive.rs to turn into real steps, and leaves out what a real cluster cannot do.
//
// The model has no connections, and a real request, its answer and every other request between two nodes share one. The model
// keeps sets, and two real frames with the same words are one element there. So these are left out:
// - A break of a connection with anything else on it, because a real break ends all of that together.
// - A crash of account 2 with a frame or a reply on its connection. The model keeps both, and a real crash ends both.
// - A crash, a move or a fence with a client's message on its way. Its frame is addressed to the process that dies, and a real
//   refusal ends such a call, where the model keeps it and calls the client unknown.
// - A second credit with the same words as one still on its way, which the model's set would fold into one.
// - A second firing while the first is unsaved, whose saved timer has already come due.
// - A crash with two firings unsaved: both timers come due at once, and Rust picks the earlier.
// - A fence with a firing unsaved, whose saved timer has already come due, so that the node taking the account would run it.
// - A credit's failure or refusal with work ahead of it on account 2: a real answer waits its turn behind that work's check.
// - A firing of another timer while a failed firing waits for its retry, which comes due first.
// - Failure or a refusal for a request whose connection broke, since its answer has nobody to reach.
// - A frame passing an earlier one from the same run. The model's wire is a set, and a real connection keeps its order.
//
// Three things the model does as choices, and Rust does at once, are forced, so a run is compared only when none is due:
// - A reply's check covers every repeat behind it, so the repeats' saves come next.
// - A request whose connection broke and which ran anyway has a reply in the model and none in Rust, so it is dropped next.
// - A firing whose re-arm a crash undid has a saved timer that has already come due, so it fires next.
module actor_requests_mbt {
  import actor_requests.* from "./actor_requests"

  type Driver = { name: str, t: int, origin: int, kind: str, forced: bool }
  var driver: Driver
  // Requests whose connection broke while they still run.
  var gone: Set[Sent]
  // Timers whose failed firing waits for its retry.
  var failing: Set[int]
  // Timers whose saved deadline has passed, because a crash undid their re-arm.
  var overdue: Set[int]
  // The credits on the wire, in the order they left.
  var order: List[Sent]

  pure val quiet: Driver = { name: "", t: 0, origin: 0, kind: "", forced: false }
  action mbtInit = all { init, driver' = { ...quiet, name: "init" }, gone' = Set(), failing' = Set(), overdue' = Set(), order' = [] }
  action same = all { gone' = gone, failing' = failing, overdue' = overdue, order' = order }
  action sameButOrder = all { gone' = gone, failing' = failing, overdue' = overdue }

  val noAttempts = TRANSFERS.forall(t => not(s.attempt.get(t)))
  // What shares the connection from this run to account 2.
  def onLink(o: int): int =
    s.wire.filter(x => x.origin == o).size()
    + s.held2.select(w => w.origin == o).length()
    + s.answers.filter(x => x.origin == o and x.kind != "unknown").size()
  def wiredAnswers(o: int): bool = s.answers.exists(x => x.origin == o and x.kind != "unknown")
  val heldGone = s.held2.select(w => gone.contains({ t: w.t, origin: w.origin })).length() > 0
  // A save of this account's oldest work would add a frame the model cannot tell from one already on its way.
  val saveWouldFold = s.held1.length() > 0 and s.held1[0].kind != "clear" and {
    val x = { t: s.held1[0].t, origin: s.run1 }
    s.wire.contains(x) or gone.contains(x)
  }
  def resendHeld(t: int): bool = s.held1.select(w => w.kind == "resend" and w.t == t).length() > 0
  val resendsHeld = TRANSFERS.filter(t => resendHeld(t))
  def clockFree(t: int): bool = failing.forall(f => f == t)
  // This credit is the next to leave its connection.
  def nextOut(x: Sent): bool = {
    val mine = order.select(o => o.origin == x.origin)
    mine.length() > 0 and mine[0] == x
  }
  def without(x: Sent): List[Sent] = order.select(o => o != x)

  // ---- One named step each ----
  action sendOn(t: int): bool = all { send(t), driver' = { ...quiet, name: "send", t: t }, same }
  action refuseOn(t: int): bool = all { refuse(t), driver' = { ...quiet, name: "refuse", t: t }, same }
  action clientBreakOn(t: int): bool = all { clientBreak(t), driver' = { ...quiet, name: "clientBreak", t: t }, same }
  action handleOn(t: int): bool = all { handleTransfer(t), driver' = { ...quiet, name: "handleTransfer", t: t }, same }
  action save1On = all { not(saveWouldFold), save1, driver' = { ...quiet, name: "save1" }, sameButOrder,
    order' = if (s.held1[0].kind == "clear") order else order.append({ t: s.held1[0].t, origin: s.run1 }) }
  action crash1On = all { noAttempts, resendsHeld.size() <= 1, crash1, driver' = { ...quiet, name: "crash1" },
    gone' = gone, failing' = failing, overdue' = resendsHeld.intersect(s.saved1.timers), order' = order }
  action move1On = all { noAttempts, move1, driver' = { ...quiet, name: "move1" }, same }
  action fence1On = all { noAttempts, resendsHeld == Set(), fence1, driver' = { ...quiet, name: "fence1" }, same }
  action fireOn(t: int): bool = all { clockFree(t), not(resendHeld(t)), fire(t), driver' = { ...quiet, name: "fire", t: t },
    gone' = gone, failing' = failing.exclude(Set(t)), overdue' = overdue.exclude(Set(t)), order' = order }
  action fireFailsOn(t: int): bool = all { clockFree(t), overdue == Set(), fireFails(t), driver' = { ...quiet, name: "fireFails", t: t },
    gone' = gone, overdue' = overdue, order' = order,
    failing' = if (s.retriesLeft.get(t) > 0) failing.union(Set(t)) else failing.exclude(Set(t)) }
  action arriveOn(x: Sent): bool = all { nextOut(x), arrive(x), driver' = { ...quiet, name: "arrive", t: x.t, origin: x.origin },
    sameButOrder, order' = without(x) }
  action save2On = all { save2, driver' = { ...quiet, name: "save2" }, same }
  action crash2On = all {
    s.wire == Set(),
    s.answers.forall(x => x.kind == "unknown"),
    not(heldGone),
    crash2, driver' = { ...quiet, name: "crash2" }, same,
  }
  action creditFailsOn(x: Sent): bool = all { nextOut(x), s.held2 == [], not(gone.contains(x)), creditFails(x),
    driver' = { ...quiet, name: "creditFails", t: x.t, origin: x.origin }, sameButOrder, order' = without(x) }
  action creditRefusedOn(x: Sent): bool = all { nextOut(x), s.held2 == [], not(gone.contains(x)), creditRefused(x),
    driver' = { ...quiet, name: "creditRefused", t: x.t, origin: x.origin }, sameButOrder, order' = without(x) }
  action breakLostOn(x: Sent): bool = all { nextOut(x), not(gone.contains(x)), s.dead.contains(x.origin) or onLink(x.origin) == 1, breakLost(x),
    driver' = { ...quiet, name: "breakLost", t: x.t, origin: x.origin }, sameButOrder, order' = without(x) }
  action breakStillRunsOn(x: Sent): bool = all { not(gone.contains(x)), onLink(x.origin) == 1, breakStillRuns(x),
    driver' = { ...quiet, name: "breakStillRuns", t: x.t, origin: x.origin },
    gone' = gone.union(Set(x)), failing' = failing, overdue' = overdue, order' = order }
  action breakReplyOn(y: Answer): bool = all { onLink(y.origin) == 1, breakReply(y),
    driver' = { ...quiet, name: "breakReply", t: y.label, origin: y.origin, kind: y.kind }, same }
  action responseLostOn(y: Answer): bool = all { not(s.dead.contains(y.origin)), responseLost(y),
    driver' = { ...quiet, name: "responseLost", t: y.label, origin: y.origin, kind: y.kind }, same }
  action responseOn(y: Answer): bool = all { response(y),
    driver' = { ...quiet, name: "response", t: y.label, origin: y.origin, kind: y.kind }, same }

  // ---- What Rust does by itself ----
  val ghosts = gone.filter(x => s.answers.contains({ label: x.t, origin: x.origin, kind: "reply" }))
  val repeatDue = Set("save2", "ghostReply").contains(driver.name) and s.held2.length() > 0 and s.held2[0].kind == "repeat"
  action ghostOn(x: Sent): bool = all {
    responseLost({ label: x.t, origin: x.origin, kind: "reply" }),
    driver' = { ...quiet, name: "ghostReply", t: x.t, origin: x.origin, forced: true },
    gone' = gone.exclude(Set(x)), failing' = failing, overdue' = overdue, order' = order,
  }
  action repeatOn = all { save2, driver' = { ...quiet, name: "save2", forced: true }, same }
  action overdueOn(t: int): bool = all { fire(t), driver' = { ...quiet, name: "fire", t: t, forced: true },
    gone' = gone, failing' = failing.exclude(Set(t)), overdue' = overdue.exclude(Set(t)), order' = order }

  action choices(t: int, x: Sent, y: Answer): bool = any {
    sendOn(t), refuseOn(t), clientBreakOn(t), handleOn(t), save1On, crash1On, move1On, fence1On, fireOn(t), fireFailsOn(t),
    arriveOn(x), save2On, crash2On, creditFailsOn(x), creditRefusedOn(x), breakLostOn(x), breakStillRunsOn(x), breakReplyOn(y),
    responseLostOn(y), responseOn(y),
  }

  action mbtStep = {
    nondet t = TRANSFERS.oneOf()
    nondet origin = 1.to(1 + CRASH_LIMIT + MOVE_LIMIT).oneOf()
    nondet kind = Set("reply", "handler", "neverRan", "unknown").oneOf()
    val x = { t: t, origin: origin }
    val y = { label: t, origin: origin, kind: kind }
    if (ghosts.size() > 0) {
      nondet g = ghosts.oneOf()
      ghostOn(g)
    }
    else if (repeatDue) repeatOn
    else if (overdue.size() > 0) {
      nondet o = overdue.oneOf()
      overdueOn(o)
    }
    else choices(t, x, y)
  }
}
