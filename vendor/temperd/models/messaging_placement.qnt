// Model 2: placement and draining. Several sending nodes, several actors and a small limit on each
// node, with lease counts that lag behind the truth. It adds what Model 1 leaves out: the sender's
// choice of a node with room, the send that may wait for room, a node that is shutting down, and the
// budget of a send with no waiter as a count. Model 1 has the connection and its failures, so here a
// message is on one node at a time and a crash ends every wait on that node.
//
// `s.mut` is fixed at the start. "NONE" is the protocol, and any other value removes one named rule.
module messaging_placement {
  pure val NODES = Set(1, 2, 3)
  pure val ACTORS = Set(1, 2)
  pure val MSGS = Set(1, 2, 3)
  // Message 4 and actor 3 are only for bounds that need two nodes full at once. Each full node needs a running actor of its own, and
  // the message being refused needs another.
  pure def senderOf(m: int): int = if (m == 2 or m == 4) 2 else 1
  pure def actorOf(m: int): int = if (m == 3) 2 else if (m == 4) 3 else 1
  pure val LOADED_LIMIT = 1
  pure val REFUSAL_LIMIT = 3
  pure val RETRY_LIMIT = 2
  pure val MAX_EPOCH = 6

  // st: idle, resolve, open, wire, roomwait, run, reply, refused, backoff, done
  // why: moved, shutdown, capacity
  // at: the node of the latest attempt. passes: attempts on a node other than the one before.
  // proofs: refusals and failed opens. drained: a refusal from a node shutting down arrived.
  // flaggedWithRoom: this send asked for the wait while a lease showed room.
  // full: the nodes that refused this send for lack of room. backToRefused: it was placed on one of them while another showed room.
  type Msg = { st: str, hasCaller: bool, target: int, at: int, refusals: int, retries: int, mayWait: bool,
    outcome: str, why: str, to: int, ran: int, passes: int, proofs: int, failedAt: int, drained: bool,
    flaggedWithRoom: bool, sawFull: bool, full: Set[int], backToRefused: bool }
  type Node = { up: bool, live: bool, draining: bool, count: int, shown: int, holds: Set[int] }
  type State = { msgs: int -> Msg, nodes: int -> Node, owner: int -> int, epoch: int -> int, faults: bool, mut: str }
  var s: State

  pure val noMsg: Msg = { st: "idle", hasCaller: true, target: 0, at: 0, refusals: 0, retries: 0, mayWait: false,
    outcome: "none", why: "", to: 0, ran: 0, passes: 0, proofs: 0, failedAt: 0, drained: false,
    flaggedWithRoom: false, sawFull: false, full: Set(), backToRefused: false }
  pure val freshNode: Node = { up: true, live: true, draining: false, count: 0, shown: 0, holds: Set() }
  pure val initial: State = { msgs: MSGS.mapBy(_ => noMsg), nodes: NODES.mapBy(_ => freshNode),
    owner: ACTORS.mapBy(_ => 0), epoch: ACTORS.mapBy(_ => 0), faults: true, mut: "NONE" }
  action init = s' = initial
  action init_NO_LOADED_LIMIT = s' = { ...initial, mut: "NO_LOADED_LIMIT" }
  action init_PASS_WITHOUT_PROOF = s' = { ...initial, mut: "PASS_WITHOUT_PROOF" }
  action init_DRAIN_HOLDS_CALLER = s' = { ...initial, mut: "DRAIN_HOLDS_CALLER" }
  action init_DRAIN_NO_BUDGET = s' = { ...initial, mut: "DRAIN_NO_BUDGET" }
  action init_IGNORE_FULL_FLAG = s' = { ...initial, mut: "IGNORE_FULL_FLAG" }
  action init_WAIT_FIRST = s' = { ...initial, mut: "WAIT_FIRST" }
  action init_STOP_KEEPS_SENDS = s' = { ...initial, mut: "STOP_KEEPS_SENDS" }
  action init_PICK_LAST_ONLY = s' = { ...initial, mut: "PICK_LAST_ONLY" }
  action init_DRAIN_STAYS_HERE = s' = { ...initial, mut: "DRAIN_STAYS_HERE" }

  def g(m) = s.msgs.get(m)
  def nd(n) = s.nodes.get(n)
  pure def setMsg(st: State, m: int, y: Msg): State = { ...st, msgs: st.msgs.set(m, y) }
  pure def setNode(st: State, n: int, y: Node): State = { ...st, nodes: st.nodes.set(n, y) }
  // A message is running or waiting to reply on this node, for this actor.
  def busy(n, a) = MSGS.exists(m => g(m).at == n and actorOf(m) == a and Set("run", "reply").contains(g(m).st))
  // What a lease shows. The count can be a few seconds old.
  def showsRoom(n) = nd(n).live and nd(n).shown < LOADED_LIMIT
  def claimable(n, a) = if (s.owner.get(a) == 0) true else s.owner.get(a) == n or not(nd(s.owner.get(a)).live)
  // The node an actor is named on, or nothing, as a lookup finds it.
  def named(m) = {
    val o = s.owner.get(actorOf(m))
    if (o == 0) senderOf(m) else if (nd(o).live) o else senderOf(m)
  }

  // ---- The world ----
  action crash(n) = all { s.faults, nd(n).up,
    s' = { ...setNode(s, n, { ...nd(n), up: false, draining: false, count: 0, holds: Set() }),
      msgs: MSGS.mapBy(m => {
        val y = g(m)
        if (y.st != "idle" and y.st != "done" and senderOf(m) == n) { ...y, st: "done", outcome: "unknown" }
        else if (y.at == n and Set("wire", "roomwait", "run", "reply", "refused").contains(y.st))
          { ...y, st: "done", outcome: "unknown" }
        else y }) } }
  // A dead node's lease runs out, with no help from anyone.
  action expire(n) = all { not(nd(n).up), nd(n).live, s' = setNode(s, n, { ...nd(n), live: false }) }
  action restart(n) = all { s.faults, not(nd(n).up), not(nd(n).live),
    s' = setNode(s, n, { ...freshNode, shown: 0 }) }
  // A planned shutdown starts. New messages get refused, and running ones finish.
  action drain(n) = all { s.faults, nd(n).up, not(nd(n).draining),
    s' = setNode(s, n, { ...nd(n), draining: true }) }
  // Nothing is left running, so the node hands off what it holds and stops.
  action drainFinish(n) = all { nd(n).up, nd(n).draining, ACTORS.forall(a => not(busy(n, a))),
    MSGS.forall(m => not(g(m).at == n and Set("wire", "roomwait").contains(g(m).st))),
    s' = { ...setNode(s, n, { ...nd(n), up: false, draining: false, count: 0, holds: Set() }),
      owner: ACTORS.mapBy(a => if (nd(n).holds.contains(a)) 0 else s.owner.get(a)),
      // A send that started here has lost its waiter, so it ends with what is known about it.
      msgs: MSGS.mapBy(m => {
        val y = g(m)
        if (y.st != "idle" and y.st != "done" and senderOf(m) == n and s.mut != "STOP_KEEPS_SENDS") { ...y, st: "done", outcome: "unknown" } else y }) } }
  // A lease renews with the count as it stands now.
  action publish(n) = all { nd(n).up, nd(n).shown != nd(n).count, s' = setNode(s, n, { ...nd(n), shown: nd(n).count }) }
  // An idle actor unloads. Its node stays the owner.
  action closeIdle(n, a) = all { nd(n).holds.contains(a), not(busy(n, a)), not(nd(n).draining),
    s' = setNode(s, n, { ...nd(n), count: nd(n).count - 1, holds: nd(n).holds.exclude(Set(a)) }) }
  action stopFaults = all { s.faults, s' = { ...s, faults: false } }

  // ---- The sender ----
  action send(m, hasCaller) = all { g(m).st == "idle", nd(senderOf(m)).up, s' = setMsg(s, m, { ...g(m), hasCaller: hasCaller, st: "resolve" }) }
  pure def neverRan(y: Msg): Msg = { ...y, st: "done", outcome: "neverRan" }
  pure def waitOrEnd(y: Msg, mut: str): Msg =
    if (y.retries >= RETRY_LIMIT and mut != "DRAIN_NO_BUDGET") neverRan(y)
    else { ...y, st: "backoff", retries: y.retries + 1, failedAt: 0 }
  // This node refused the send as shutting down, and nothing names this node, so it has no handoff left to wait for.
  def refusedByOwnDrain(m) = g(m).at == senderOf(m) and g(m).why == "shutdown" and s.owner.get(actorOf(m)) != senderOf(m)
    and named(m) == senderOf(m)
  def leavesNow(m) = refusedByOwnDrain(m) and s.mut != "DRAIN_STAYS_HERE"
  action lookup(m) = { val y = g(m) val t = named(m)
    all { y.st == "resolve", not(leavesNow(m)),
      if (y.failedAt != 0 and t == y.failedAt) {
        if (y.hasCaller and s.mut != "DRAIN_HOLDS_CALLER") s' = setMsg(s, m, neverRan(y))
        else s' = setMsg(s, m, waitOrEnd({ ...y, target: t }, s.mut))
      } else s' = setMsg(s, m, { ...y, st: "open", target: t, failedAt: 0 }) } }
  // The lookup found the actor free, so the sender goes to the other node showing the most room, skipping every node that refused
  // this send for lack of room, or lets the message wait on any other live node if none is left. That node may refuse in its turn.
  // With no such node, or after a failed open, the send draws on its budget.
  action lookupLeaves(m, p) = { val y = g(m)
    val others = NODES.filter(q => q != senderOf(m) and nd(q).live)
    val skipped = if (s.mut == "PICK_LAST_ONLY") Set() else y.full
    val shown = others.filter(q => not(skipped.contains(q)) and showsRoom(q))
    val fewest = shown.fold(99, (b, q) => if (nd(q).shown < b) nd(q).shown else b)
    all { y.st == "resolve", leavesNow(m),
      if (others.size() == 0 or y.failedAt != 0) s' = setMsg(s, m, waitOrEnd(y, s.mut))
      else if (shown.size() > 0) all { shown.contains(p), nd(p).shown == fewest,
        s' = setMsg(s, m, { ...y, st: "open", target: p, backToRefused: y.backToRefused or y.full.contains(p) }) }
      else all { others.contains(p), s' = setMsg(s, m, { ...y, st: "open", target: p, mayWait: true }) } } }
  action transmit(m) = { val y = g(m)
    all { y.st == "open", nd(y.target).up,
      s' = setMsg(s, m, { ...y, st: "wire", at: y.target,
        passes: if (y.at != 0 and y.at != y.target) y.passes + 1 else y.passes }) } }
  // The connection could not be opened. A partition lasts only while faults do.
  action openFail(m) = { val y = g(m)
    all { y.st == "open", s.faults or not(nd(y.target).up), y.target != senderOf(m),
      s' = setMsg(s, m, { ...y, st: "resolve", failedAt: y.target, proofs: y.proofs + 1 }) } }
  action backoffEnd(m) = all { g(m).st == "backoff", s' = setMsg(s, m, { ...g(m), st: "resolve" }) }
  // Only with the rule removed: the sender moves on from a message that may still run.
  action passEarly(m, p) = { val y = g(m)
    all { s.mut == "PASS_WITHOUT_PROOF", Set("wire", "roomwait").contains(y.st), p != y.at,
      s' = setMsg(s, m, { ...y, st: "open", target: p }) } }

  // ---- The receiving node ----
  // A claim at this node, which unloads an idle actor if it has to, as Execution does.
  pure def claimed(st: State, m: int, n: int, y: Msg, a: int): State = {
    val x = st.nodes.get(n)
    val e = st.epoch.get(a) + 1
    val holds = x.holds.union(Set(a))
    val st1 = { ...setMsg(st, m, { ...y, st: "run", ran: y.ran + 1 }), owner: st.owner.set(a, n), epoch: st.epoch.set(a, e) }
    setNode(st1, n, { ...x, holds: holds, count: x.count + 1 })
  }
  action arrive(m) = { val y = g(m) val n = y.at val a = actorOf(m)
    val x = nd(n)
    // An idle actor here, which Execution unloads to make room.
    val idle = x.holds.filter(i => not(busy(n, i)))
    all { y.st == "wire", x.up,
      if (x.draining) s' = setMsg(s, m, { ...y, st: "refused", why: "shutdown" })
      else if (x.holds.contains(a)) s' = setMsg(s, m, { ...y, st: "run", ran: y.ran + 1 })
      else if (claimable(n, a) and s.epoch.get(a) < MAX_EPOCH) {
        if (x.count < LOADED_LIMIT or s.mut == "NO_LOADED_LIMIT") s' = claimed(s, m, n, y, a)
        else if (idle.size() > 0) {
          val i = idle.fold(99, (b, q) => if (q < b) q else b)
          s' = claimed(setNode(s, n, { ...x, count: x.count - 1, holds: x.holds.exclude(Set(i)) }), m, n, y, a)
        }
        else if (y.mayWait or s.mut == "IGNORE_FULL_FLAG") s' = setMsg(s, m, { ...y, st: "roomwait" })
        // A full node still named by the record gives it up before it refuses. Model 1 has the races.
        else if (s.owner.get(a) == n)
          s' = { ...setMsg(s, m, { ...y, st: "refused", why: "capacity" }), owner: s.owner.set(a, 0) }
        else s' = setMsg(s, m, { ...y, st: "refused", why: "capacity" })
      }
      else if (claimable(n, a)) s' = setMsg(s, m, { ...y, st: "refused", why: "capacity" })
      else s' = setMsg(s, m, { ...y, st: "refused", why: "moved", to: s.owner.get(a) }) } }
  action roomFreed(m) = { val y = g(m)
    all { y.st == "roomwait", nd(y.at).count < LOADED_LIMIT or nd(y.at).holds.exists(i => not(busy(y.at, i))),
      s' = setMsg(s, m, { ...y, st: "wire" }) } }
  action roomOut(m) = { val y = g(m)
    all { y.st == "roomwait", s' = setMsg(s, m, { ...y, st: "refused", why: "capacity" }) } }
  action finish(m) = all { g(m).st == "run", s' = setMsg(s, m, { ...g(m), st: "reply" }) }
  action replyArrive(m) = all { g(m).st == "reply", s' = setMsg(s, m, { ...g(m), st: "done", outcome: "ok" }) }

  // ---- What comes back ----
  // `p` is the node the sender picks when it has to. It reads every lease, skips every node that has refused this send for lack of
  // room, and takes the most room.
  action refusalArrive(m, p) = { val y = g(m)
    val n = y.refusals + 1
    val full = if (y.why == "capacity") y.full.union(Set(y.at)) else y.full
    val skipped = if (s.mut == "PICK_LAST_ONLY") Set(y.at) else full.union(Set(y.at))
    val shown = NODES.filter(q => not(skipped.contains(q)) and showsRoom(q))
    val fewest = shown.fold(99, (b, q) => if (nd(q).shown < b) nd(q).shown else b)
    val z = { ...y, proofs: y.proofs + 1, full: full }
    all { y.st == "refused",
      if (y.why == "shutdown") {
        val w = { ...z, drained: true }
        if (y.hasCaller and s.mut != "DRAIN_HOLDS_CALLER") s' = setMsg(s, m, neverRan(w))
        else s' = setMsg(s, m, waitOrEnd(w, s.mut))
      }
      else if (n >= REFUSAL_LIMIT) s' = setMsg(s, m, neverRan({ ...z, refusals: n }))
      else if (y.why == "moved") s' = setMsg(s, m, { ...z, st: "open", target: y.to, refusals: n })
      else if (y.mayWait) s' = setMsg(s, m, neverRan({ ...z, refusals: n }))
      else if (shown.size() > 0 and s.mut != "WAIT_FIRST")
        all { shown.contains(p), nd(p).shown == fewest,
          s' = setMsg(s, m, { ...z, st: "open", target: p, refusals: n, sawFull: true,
            backToRefused: y.backToRefused or full.contains(p) }) }
      else all { nd(p).up,
        s' = setMsg(s, m, { ...z, st: "open", target: p, refusals: n, mayWait: true, sawFull: true,
          flaggedWithRoom: y.flaggedWithRoom or shown.size() > 0 }) } } }

  action sendStep = { nondet m = MSGS.oneOf() nondet w = Bool.oneOf() send(m, w) }
  action messageStep = { nondet m = MSGS.oneOf()
    any { lookup(m), transmit(m), openFail(m), backoffEnd(m), arrive(m), roomFreed(m), roomOut(m), finish(m), replyArrive(m) } }
  action choiceStep = { nondet m = MSGS.oneOf() nondet p = NODES.oneOf() any { refusalArrive(m, p), passEarly(m, p), lookupLeaves(m, p) } }
  action nodeStep = { nondet n = NODES.oneOf() any { crash(n), expire(n), restart(n), drain(n), drainFinish(n), publish(n) } }
  action idleStep = { nondet n = NODES.oneOf() nondet a = ACTORS.oneOf() closeIdle(n, a) }
  action step = any { sendStep, messageStep, choiceStep, nodeStep, idleStep, stopFaults }
  // What makes progress once faults have stopped. A lease that renews and an idle actor that unloads
  // are in here too, because without them a full node's message may wait for nothing.
  action progress = any { messageStep, choiceStep, { nondet n = NODES.oneOf() any { expire(n), drainFinish(n) } } }

  // For random search. Every action of `step` is in one of these lists, and faults have a small
  // share, or a send would rarely reach a full node twice.
  action simStep = {
    nondet m = MSGS.oneOf()
    nondet n = NODES.oneOf()
    nondet p = NODES.oneOf()
    nondet a = ACTORS.oneOf()
    nondet w = Bool.oneOf()
    nondet choice = 0.to(19).oneOf()
    if (choice == 0) any { crash(n), drain(n), restart(n), stopFaults, s' = s }
    else if (choice <= 4) any { publish(n), closeIdle(n, a), expire(n), drainFinish(n), roomOut(m), openFail(m), passEarly(m, p), s' = s }
    else any { send(m, w), lookup(m), lookupLeaves(m, p), transmit(m), backoffEnd(m), arrive(m), roomFreed(m), finish(m), replyArrive(m), refusalArrive(m, p), s' = s }
  }

  // ---- Properties ----
  // No node goes over its limit of loaded actors, whatever the lease counts say.
  val loadedBounded = NODES.forall(n => nd(n).count <= LOADED_LIMIT)
  // A message goes to another node only after a refusal or a failed open.
  val noPassWithoutProof = MSGS.forall(m => g(m).passes <= g(m).proofs)
  // A message sent during a shutdown ends: at once with a caller, and within its budget with no waiter.
  val drainEnds = MSGS.forall(m => {
    val y = g(m)
    (not(y.drained and y.hasCaller) or y.st == "done") and y.retries <= RETRY_LIMIT })
  // Only a message whose sender saw no room waits for room.
  val waitOnlyWithFlag = MSGS.forall(m => g(m).st != "roomwait" or g(m).mayWait)
  val waitOnlyWhenAllFull = MSGS.forall(m => not(g(m).flaggedWithRoom))
  val atMostOnce = MSGS.forall(m => g(m).ran <= 1)
  val neverRanMeansNotRun = MSGS.forall(m => g(m).outcome != "neverRan" or g(m).ran == 0)
  // A send that started on a node has ended by the time that node has stopped, because nothing is left to end it.
  val stopEndsSends = MSGS.forall(m => nd(senderOf(m)).up or g(m).st == "idle" or g(m).st == "done")
  // A send is placed only on a node that has not refused it for lack of room, so a refusal is never spent twice on one full node.
  val refusedNodesSkipped = MSGS.forall(m => not(g(m).backToRefused))
  // A send its own stopping node refused does not go back there once nothing names that node. Going back is all it did before,
  // until its budget ended, with other nodes live.
  val drainedSendLeaves = MSGS.forall(m => not(g(m).st == "open" and g(m).target == senderOf(m) and refusedByOwnDrain(m)))
  val safety = loadedBounded and noPassWithoutProof and drainEnds and waitOnlyWithFlag and waitOnlyWhenAllFull
    and atMostOnce and neverRanMeansNotRun and stopEndsSends and refusedNodesSkipped and drainedSendLeaves

  // With faults stopped, every send that has started ends.
  val allEnded = MSGS.forall(m => g(m).st == "idle" or g(m).st == "done")
  temporal everySendEnds = weakFair(progress, s).implies(always(not(s.faults).implies(eventually(allEnded))))

  // ---- Witnesses, each false in some reachable state ----
  val witnessPlaced = not(MSGS.exists(m => g(m).outcome == "ok" and g(m).sawFull))
  val witnessWaited = not(MSGS.exists(m => g(m).st == "roomwait"))
  val witnessDrainedCaller = not(MSGS.exists(m => g(m).drained and g(m).hasCaller and g(m).outcome == "neverRan"))
  val witnessDrainedHandlerOk = not(MSGS.exists(m => g(m).drained and not(g(m).hasCaller) and g(m).outcome == "ok"))
  // A handler's message left its own stopping node and ran on another.
  val witnessLeftOwnDrain = not(MSGS.exists(m => g(m).outcome == "ok" and g(m).drained and g(m).at != senderOf(m) and nd(senderOf(m)).draining))
  val witnessDrainedHandlerOut = not(MSGS.exists(m => g(m).drained and not(g(m).hasCaller) and g(m).outcome == "neverRan"))
  // A sender chose a node from its lease, and that node refused for lack of room.
  val witnessStaleLease = not(MSGS.exists(m => g(m).sawFull and g(m).st == "refused" and g(m).why == "capacity"))
  // Two sending nodes both hold a refusal from a full node.
  val witnessBothSendersFull = not(MSGS.exists(a => MSGS.exists(b => a != b and senderOf(a) != senderOf(b)
    and g(a).sawFull and g(b).sawFull)))
}
