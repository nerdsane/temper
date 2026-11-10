// Model 1: the send loop of the Messaging layer. One sending node, two messages, one actor on
// three nodes. Ownership moves underneath at any moment.
//
// An attempt is one try at delivering a message, and a message can have several. A send is the
// sender's own record of one message, separate from its attempts, so a send can end while its
// attempt is still alive on another node. See docs/messaging.md.
//
// `s.mut` is fixed at the start. "NONE" is the protocol, and any other value removes one named rule.
//
// Writing for TLC: it evaluates both sides of an `or` in a guard, so anything that reads node 0,
// which means "no node", sits behind an `if`.
module messaging {
  pure val NODES = Set(1, 2, 3)
  pure val SENDER = 3
  pure val MSGS = Set(1, 2)
  // Refusals that name a new owner or a full node.
  pure val REFUSAL_LIMIT = 3
  // Failed opens in a row before a send stops following new lookups.
  pure val OPEN_LIMIT = 2
  // The 20 s budget of a send with no waiter, as a count of waits. The model has no clock, and
  // `budgetEnd` can end a wait at any moment, which is stricter.
  pure val RETRY_LIMIT = 2
  pure val MAX_EPOCH = 6
  // Every attempt that ends in a refusal but the last, the send that takes the wait for room, and
  // the last attempt. The cap is an artifact of a finite model, and the rules never reach it.
  pure val LOOP_CAP = REFUSAL_LIMIT + RETRY_LIMIT + 2
  pure val ATTEMPTS = 1.to(LOOP_CAP)

  // st: none, wire, giving, roomwait, box, run, held, reply, unknown, refused, gone
  // why: moved, fenced (a refusal that has to wait), capacity, full (the mailbox), hook (a failed load)
  // seen: the epoch a node read before it began to give up the record.
  // wrote: this attempt's write of the record had an unknown result.
  type Attempt = { st: str, node: int, epoch: int, started: bool, why: str, to: int,
    mayWait: bool, seen: int, wrote: bool }
  // st: idle, resolve, open, wait, backoff, done
  // outcome: none, ok, unknown (may have run), neverRan
  // refusals: refusals that name a new owner or a full node. waits: refusals that have to wait.
  // retries: waits this send's budget has paid for.
  // changes: how many times the record or a lease changed during this send, capped at the limit.
  // fullAt: the node that last refused this send for lack of room, until the world changes.
  // roomRefused: every node that refused this send for lack of room. Nothing clears it, not even a wait.
  // failedAt: the node whose open just failed, until a lookup decides.
  // endedAt: the attempt count when a send with a caller had to end at once, or -1.
  // helper: a client asked for a budget through the retry helper, so this send has a caller and a budget.
  // heardFull, heardHook: this send heard that the mailbox was full, or that a load failed.
  type Send = { st: str, hasCaller: bool, target: int, attempt: int, refusals: int, waits: int,
    retries: int, opens: int, failedAt: int, mayWait: bool, outcome: str,
    changes: int, capacity: int, fullAt: int, bounced: bool, endedAt: int,
    helper: bool, heardFull: bool, heardHook: bool, roomRefused: Set[int], sawNewAddress: bool }
  // old: this node number's connection reaches a process that a later one replaced, with its port still open.
  type State = { owner: int, epoch: int, leased: int -> bool, up: int -> bool, holds: int -> int,
    room: int -> bool, conn: int -> bool, old: int -> bool, route: int, attempts: (int, int) -> Attempt,
    sends: int -> Send, handled: int -> int, order: List[int], claims: Set[(int, int)], mut: str }
  var s: State

  pure val noAttempt: Attempt = { st: "none", node: 0, epoch: 0, started: false, why: "", to: 0,
    mayWait: false, seen: 0, wrote: false }
  pure val noSend: Send = { st: "idle", hasCaller: true, target: 0, attempt: 0, refusals: 0, waits: 0,
    retries: 0, opens: 0, failedAt: 0, mayWait: false, outcome: "none",
    changes: 0, capacity: 0, fullAt: 0, bounced: false, endedAt: -1,
    helper: false, heardFull: false, heardHook: false, roomRefused: Set(), sawNewAddress: false }
  pure val initial: State = { owner: 0, epoch: 0, leased: NODES.mapBy(_ => true), up: NODES.mapBy(_ => true),
    holds: NODES.mapBy(_ => 0), room: NODES.mapBy(_ => true), conn: NODES.mapBy(_ => false), old: NODES.mapBy(_ => false), route: 0,
    attempts: tuples(MSGS, ATTEMPTS).mapBy(_ => noAttempt), sends: MSGS.mapBy(_ => noSend),
    handled: MSGS.mapBy(_ => 0), order: [], claims: Set(), mut: "NONE" }
  action init = s' = initial
  action init_RESEND_AFTER_BREAK = s' = { ...initial, mut: "RESEND_AFTER_BREAK" }
  action init_RESEND_ON_LIMIT = s' = { ...initial, mut: "RESEND_ON_LIMIT" }
  action init_RESEND_UNKNOWN = s' = { ...initial, mut: "RESEND_UNKNOWN" }
  action init_REFUSE_AFTER_START = s' = { ...initial, mut: "REFUSE_AFTER_START" }
  action init_REUSE_ID = s' = { ...initial, mut: "REUSE_ID" }
  action init_NO_END_ON_BREAK = s' = { ...initial, mut: "NO_END_ON_BREAK" }
  action init_NO_REFUSAL_LIMIT = s' = { ...initial, mut: "NO_REFUSAL_LIMIT" }
  action init_ACCEPT_ANYWHERE = s' = { ...initial, mut: "ACCEPT_ANYWHERE" }
  action init_KEEP_ROUTE = s' = { ...initial, mut: "KEEP_ROUTE" }
  action init_KEEP_RECORD_WHEN_FULL = s' = { ...initial, mut: "KEEP_RECORD_WHEN_FULL" }
  action init_RETRY_WITH_CALLER = s' = { ...initial, mut: "RETRY_WITH_CALLER" }
  action init_NO_BUDGET = s' = { ...initial, mut: "NO_BUDGET" }
  action init_GIVE_UP_BLIND = s' = { ...initial, mut: "GIVE_UP_BLIND" }
  action init_GIVE_UP_RAISES_EPOCH = s' = { ...initial, mut: "GIVE_UP_RAISES_EPOCH" }
  action init_FULL_WAITS_WITHOUT_BUDGET = s' = { ...initial, mut: "FULL_WAITS_WITHOUT_BUDGET" }
  action init_FULL_ENDS_HELPER = s' = { ...initial, mut: "FULL_ENDS_HELPER" }
  action init_HOOK_WAITS = s' = { ...initial, mut: "HOOK_WAITS" }
  action init_KEEP_OLD_CONNECTION = s' = { ...initial, mut: "KEEP_OLD_CONNECTION" }

  def c(m) = s.sends.get(m)
  def k(m, a) = s.attempts.get((m, a))
  pure def live(x: Attempt): bool = Set("wire", "giving", "roomwait", "box", "run", "held").contains(x.st)
  pure def setSend(st: State, m: int, y: Send): State = { ...st, sends: st.sends.set(m, y) }
  pure def setAttempt(st: State, m: int, a: int, y: Attempt): State = { ...st, attempts: st.attempts.set((m, a), y) }
  // Checking only: remember the node that refused this send for lack of room, as it refuses.
  pure def fullHere(st: State, m: int, n: int): State = setSend(st, m, { ...st.sends.get(m), fullAt: n })
  // Checking only: the world moved under every send in progress, which can make a route wrong once.
  pure def noted(st: State): State = MSGS.fold(st, (t, m) => {
    val y = t.sends.get(m)
    if (y.st == "idle" or y.st == "done") t
    else setSend(t, m, { ...y, fullAt: 0, changes: if (y.changes >= REFUSAL_LIMIT) y.changes else y.changes + 1 }) })

  // ---- Ownership, underneath ----
  // The claim table: may node n claim this actor?
  def claimable(n) = if (s.owner == 0) true else s.owner == n or not(s.leased.get(s.owner))
  // Another sender's message, or a timer's load, loads the actor here. A node's own load does not
  // wait for its own write of the record, which is the race `giveUp` has to lose.
  action otherClaim(n) = all { s.up.get(n), s.leased.get(n), s.epoch < MAX_EPOCH, s.holds.get(n) == 0, s.room.get(n),
    claimable(n),
    val e = s.epoch + 1
    s' = noted({ ...s, owner: n, epoch: e, holds: s.holds.set(n, e), claims: s.claims.union(Set((e, n))) }) }
  // An idle actor unloads to make room. The node stays its owner, and the record is unchanged.
  action evict(n) = { val h = s.holds.get(n)
    all { h != 0, s.owner == n, s.epoch == h,
      tuples(MSGS, ATTEMPTS).forall(p => {
        val x = s.attempts.get(p)
        x.node != n or x.epoch != h or not(Set("box", "run", "held").contains(x.st)) }),
      s' = { ...s, holds: s.holds.set(n, 0) } } }
  // A lease runs out, because the node died, stalled or lost the bucket. It may keep running.
  action lapse(n) = all { s.leased.get(n), n != SENDER, s' = noted({ ...s, leased: s.leased.set(n, false) }) }
  action crash(n) = all { s.up.get(n), n != SENDER,
    val st1 = { ...s, up: s.up.set(n, false), leased: s.leased.set(n, false), holds: s.holds.set(n, 0) }
    val st2 = tuples(MSGS, ATTEMPTS).fold(st1, (t, p) =>
      if (t.attempts.get(p).node == n and t.attempts.get(p).st != "none")
        setAttempt(t, p._1, p._2, { ...t.attempts.get(p), st: "gone" }) else t)
    s' = noted(breakWaiters(st2, n)) }
  action restart(n) = all { not(s.up.get(n)), s' = noted({ ...s, up: s.up.set(n, true), leased: s.leased.set(n, true) }) }
  // The node learns it lost the actor. Waiting messages get refused and started ones get Unknown.
  action fence(n) = { val h = s.holds.get(n)
    all { h != 0, s.owner != n or s.epoch != h,
      s' = tuples(MSGS, ATTEMPTS).fold({ ...s, holds: s.holds.set(n, 0) }, (t, p) => {
        val x = t.attempts.get(p)
        if (x.node != n or x.epoch != h) t
        else if (x.st == "box") setAttempt(t, p._1, p._2, { ...x, st: "refused", why: "fenced" })
        else if (x.st == "run" or x.st == "held")
          setAttempt(t, p._1, p._2, if (s.mut == "REFUSE_AFTER_START") { ...x, st: "refused", why: "fenced" } else { ...x, st: "unknown" })
        else t }) } }
  // A node fills up or frees room. A lease shows this a little late, so the sender reads the same flag.
  action setRoom(n) = all { s' = { ...s, room: s.room.setBy(n, r => not(r)) } }

  // ---- The connection ----
  // Every waiter on this connection ends its wait. Frames already read can still run.
  pure def breakWaiters(st: State, n: int): State = {
    // Decision 2: a failed connection ends a route.
    val st1 = { ...st, conn: st.conn.set(n, false), old: st.old.set(n, false), route: if (st.route == n) 0 else st.route }
    val st2 = MSGS.fold(st1, (t, m) => {
      val y = t.sends.get(m)
      val x = t.attempts.get((m, y.attempt))
      if (y.st == "wait" and x.node == n) {
        if (st.mut == "RESEND_AFTER_BREAK") setSend(t, m, { ...y, st: "open" })
        else if (st.mut == "NO_END_ON_BREAK") t
        else setSend(t, m, { ...y, st: "done", outcome: "unknown" })
      } else t })
    tuples(MSGS, ATTEMPTS).fold(st2, (t, p) => {
      val x = t.attempts.get(p)
      if (x.node == n and Set("reply", "unknown", "refused").contains(x.st) and n != SENDER)
        setAttempt(t, p._1, p._2, { ...x, st: "gone" }) else t })
  }
  action breakConn(n) = all { n != SENDER, s.conn.get(n), s' = breakWaiters(s, n) }
  // A new process takes this node number at a new address, and the old one keeps its port open and refuses. Only a race script
  // takes this step, because it is outside `step`: the whole-model searches keep their reach and their limits.
  action replaceProcess(n) = all { n != SENDER, s.conn.get(n), not(s.old.get(n)), MSGS.forall(m => not(c(m).sawNewAddress)),
    s' = { ...s, old: s.old.set(n, true), holds: s.holds.set(n, 0) } }
  // A frame that was on the connection when it broke, and never got read.
  action dropWire(m, a) = { val x = k(m, a)
    all { x.st == "wire", not(s.conn.get(x.node)), x.node != SENDER, s' = setAttempt(s, m, a, { ...x, st: "gone" }) } }

  // ---- The sender ----
  // Code hands a message over. A send with no caller is a handler's message. An actor held here
  // needs no route.
  action send(m, hasCaller) = all { c(m).st == "idle", m == 1 or c(1).st != "idle",
    val here = s.holds.get(SENDER) != 0
    val t = if (here) SENDER else s.route
    s' = setSend(s, m, { ...c(m), hasCaller: hasCaller, target: t, st: if (t != 0) "open" else "resolve" }) }
  // A client asks for a budget through the retry helper. The waiting stays in the core.
  action sendWithBudget(m) = all { c(m).st == "idle", m == 1 or c(1).st != "idle",
    val here = s.holds.get(SENDER) != 0
    val t = if (here) SENDER else s.route
    s' = setSend(s, m, { ...c(m), hasCaller: true, helper: true, target: t, st: if (t != 0) "open" else "resolve" }) }
  // The send has nothing more it may do, and it holds a proof that nothing ran.
  pure def neverRan(y: Send): Send = { ...y, st: "done", outcome: "neverRan" }
  // Whether this send ends at once when it would otherwise have to wait for time to help.
  pure def endsNow(st: State, y: Send): bool = y.hasCaller and not(y.helper) and st.mut != "RETRY_WITH_CALLER"
  // A send with a caller and no budget, which `endsNow` holds to its rule.
  pure def callerOnly(y: Send): bool = y.hasCaller and not(y.helper)
  // A send with a budget draws on it for one more wait, or has spent it.
  pure def waitOrEnd(y: Send, mut: str): Send =
    if (y.retries >= RETRY_LIMIT and mut != "NO_BUDGET") neverRan(y)
    else { ...y, st: "backoff", retries: y.retries + 1, opens: 0, failedAt: 0 }
  // Two bucket reads, as one step. The result can go stale at once.
  action lookup(m) = { val y = c(m)
    val named = if (s.owner != 0 and s.owner != SENDER) { if (s.leased.get(s.owner)) s.owner else SENDER } else SENDER
    // A failed open with the same answer, or a run of failed opens, has run out of places to try.
    val stuck = y.failedAt != 0 and (named == y.failedAt or y.opens >= OPEN_LIMIT)
    val z = { ...y, target: named }
    all { y.st == "resolve",
      if (stuck and endsNow(s, y))
        s' = { ...setSend(s, m, neverRan({ ...z, endedAt: y.attempt })), route: 0 }
      else if (stuck)
        s' = { ...setSend(s, m, waitOrEnd({ ...z, endedAt: if (callerOnly(y)) y.attempt else -1 }, s.mut)), route: named }
      // The lease names another address than this connection reaches. The connection goes, with what waits on it, as in a break.
      else if (s.old.get(named)) {
        val st1 = if (s.mut == "KEEP_OLD_CONNECTION") s else breakWaiters(s, named)
        s' = { ...setSend(st1, m, { ...z, st: "open", failedAt: 0, sawNewAddress: true }), route: named } }
      else
        s' = { ...setSend(s, m, { ...z, st: "open", failedAt: 0 }), route: named } } }
  // The message goes on an open connection, or on one this step opens.
  action transmit(m) = { val y = c(m) val t = y.target
    all { y.st == "open", y.attempt < LOOP_CAP, t == SENDER or s.conn.get(t) or s.up.get(t),
      val a = y.attempt + 1
      s' = { ...setAttempt(setSend(s, m, { ...y, st: "wait", attempt: a, opens: 0 }), m, a,
          // The old process refuses, as a stopped node does.
          if (s.old.get(t)) { ...noAttempt, st: "refused", why: "fenced", node: t }
          else { ...noAttempt, st: "wire", node: t, mayWait: y.mayWait }),
        conn: if (t == SENDER) s.conn else s.conn.set(t, true) } } }
  // The connection could not be opened, so nothing left. This is a proof. The route goes, and one
  // fresh lookup comes before any error.
  action openFail(m) = { val y = c(m)
    all { y.st == "open", y.target != SENDER, not(s.conn.get(y.target)),
      s' = { ...setSend(s, m, { ...y, st: "resolve", opens: y.opens + 1, failedAt: y.target }), route: 0 } } }
  // The caller's own time limit ends the wait. The message may still run.
  action waitLimit(m) = { val y = c(m)
    all { y.st == "wait", y.hasCaller,
      if (s.mut == "RESEND_ON_LIMIT") s' = setSend(s, m, { ...y, st: "open" })
      else s' = setSend(s, m, { ...y, st: "done", outcome: "unknown" }) } }
  // The delay is over. A send that still knows where to go opens, and any other looks up first.
  action backoffEnd(m) = { val y = c(m)
    all { y.st == "backoff", s' = setSend(s, m, { ...y, st: if (y.target != 0) "open" else "resolve" }) } }
  // The budget runs out during the delay.
  action budgetEnd(m) = all { c(m).st == "backoff", s' = setSend(s, m, neverRan(c(m))) }

  // ---- The receiving node ----
  // Later messages for an actor wait while this node writes its record.
  def writing(n, m, a) = tuples(MSGS, ATTEMPTS).exists(p =>
    p != (m, a) and s.attempts.get(p).st == "giving" and s.attempts.get(p).node == n)
  action arrive(m, a) = { val x = k(m, a) val n = x.node
    all { x.st == "wire", s.up.get(n), not(writing(n, m, a)),
      if (s.holds.get(n) != 0) s' = setAttempt(s, m, a, { ...x, st: "box", epoch: s.holds.get(n) })
      else if (not(s.leased.get(n))) s' = setAttempt(s, m, a, { ...x, st: "refused", why: "fenced" })
      else if (claimable(n)) {
        if (s.room.get(n) and s.epoch < MAX_EPOCH) {
          val e = s.epoch + 1
          s' = noted({ ...setAttempt(s, m, a, { ...x, st: "box", epoch: e }), owner: n, epoch: e,
            holds: s.holds.set(n, e), claims: s.claims.union(Set((e, n))) })
        // No node showed room, so this message takes Execution's wait.
        } else if (x.mayWait) s' = setAttempt(s, m, a, { ...x, st: "roomwait" })
        // A full node still named by the record starts to give it up, in the next step.
        else if (s.owner == n and s.mut != "KEEP_RECORD_WHEN_FULL") s' = setAttempt(s, m, a, { ...x, st: "giving", seen: s.epoch })
        else s' = fullHere(setAttempt(s, m, a, { ...x, st: "refused", why: "capacity" }), m, n)
      }
      else if (s.mut == "ACCEPT_ANYWHERE") s' = setAttempt(s, m, a, { ...x, st: "box", epoch: 0 })
      else s' = setAttempt(s, m, a, { ...x, st: "refused", why: "moved", to: s.owner }) } }
  // The node holds the actor and its mailbox is full, so the message goes no further.
  action arriveFull(m, a) = { val x = k(m, a) val n = x.node
    all { x.st == "wire", s.up.get(n), s.holds.get(n) != 0, not(writing(n, m, a)),
      s' = setAttempt(s, m, a, { ...x, st: "refused", why: "full" }) } }
  // The node may load the actor and its hook fails. No handler ran, and the record stays as it was.
  action arriveHook(m, a) = { val x = k(m, a) val n = x.node
    all { x.st == "wire", s.up.get(n), s.holds.get(n) == 0, s.leased.get(n), claimable(n), not(writing(n, m, a)),
      s' = setAttempt(s, m, a, { ...x, st: "refused", why: "hook" }) } }
  // Execution's wait for room ends with room, and the node applies the table again.
  action roomFreed(m, a) = { val x = k(m, a)
    all { x.st == "roomwait", s.room.get(x.node), s' = setAttempt(s, m, a, { ...x, st: "wire" }) } }
  // Or it runs out, and the message never reached a handler.
  action roomOut(m, a) = { val x = k(m, a)
    all { x.st == "roomwait", s' = setAttempt(s, m, a, { ...x, st: "refused", why: "capacity" }) } }
  // The conditional write of the record, then the refusal. If the record changed, or the node now
  // holds the actor, or its lease has gone, the write does not apply and the node starts over.
  action giveUp(m, a) = { val x = k(m, a) val n = x.node
    val applies = s.mut == "GIVE_UP_BLIND" or
      (s.leased.get(n) and s.owner == n and s.epoch == x.seen and s.holds.get(n) == 0)
    val e = if (s.mut == "GIVE_UP_RAISES_EPOCH") s.epoch + 1 else s.epoch
    all { x.st == "giving", s.up.get(n),
      if (applies)
        s' = fullHere(noted({ ...setAttempt(s, m, a, { ...x, st: "refused", why: "capacity" }), owner: 0, epoch: e }), m, n)
      else s' = setAttempt(s, m, a, { ...x, st: "wire" }) } }
  // The write's result is unknown, and a read could not tell either. It may have landed, and the
  // node refuses as fenced, which stays true because no handler ran.
  action giveUpUnknown(m, a, landed) = { val x = k(m, a) val n = x.node
    all { x.st == "giving", s.up.get(n),
      val could = s.owner == n and s.epoch == x.seen and s.holds.get(n) == 0
      val st1 = setAttempt(s, m, a, { ...x, st: "refused", why: "fenced", wrote: true })
      s' = if (landed and could) noted({ ...st1, owner: 0 }) else st1 } }
  action start(m, a) = { val x = k(m, a)
    all { x.st == "box", s.holds.get(x.node) == x.epoch,
      s' = { ...setAttempt(s, m, a, { ...x, st: "run", started: true }),
        handled: s.handled.setBy(m, h => h + 1), order: s.order.append(m) } } }
  action finish(m, a) = all { k(m, a).st == "run", s' = setAttempt(s, m, a, { ...k(m, a), st: "held" }) }
  // The ownership check passes.
  action release(m, a) = { val x = k(m, a)
    all { x.st == "held", s.holds.get(x.node) == x.epoch, s.owner == x.node, s.epoch == x.epoch,
      s' = setAttempt(s, m, a, { ...x, st: "reply" }) } }

  // ---- What comes back ----
  pure def otherOf(m: int): int = if (m == 1) 2 else 1
  action replyArrive(m, a) = { val y = c(m)
    val other = otherOf(m)
    val stolen = s.mut == "REUSE_ID" and c(other).st == "wait"
    all { k(m, a).st == "reply",
      val st1 = setAttempt(s, m, a, { ...k(m, a), st: "gone" })
      if (stolen) s' = setSend(st1, other, { ...c(other), st: "done", outcome: "ok" })
      else if (y.st == "wait" and y.attempt == a) s' = setSend(st1, m, { ...y, st: "done", outcome: "ok" })
      else s' = st1 } }
  action unknownArrive(m, a) = { val y = c(m)
    all { k(m, a).st == "unknown",
      val st1 = setAttempt(s, m, a, { ...k(m, a), st: "gone" })
      if (y.st == "wait" and y.attempt == a) {
        if (s.mut == "RESEND_UNKNOWN") s' = setSend(st1, m, { ...y, st: "open" })
        else s' = setSend(st1, m, { ...y, st: "done", outcome: "unknown" })
      } else s' = st1 } }
  // Nothing ran, so the sender may go again, as far as this reason and its limits allow.
  // `p` is the node the sender picks if it has to pick one.
  action refusalArriveAt(m, a, p) = { val y = c(m) val x = k(m, a)
    all { x.st == "refused",
      val st1 = setAttempt(s, m, a, { ...x, st: "gone" })
      val n = y.refusals + 1
      val cap = if (x.why == "capacity") y.capacity + 1 else y.capacity
      // Sent back to a node that just refused for lack of room, with nothing changed since.
      val full = if (x.why == "capacity") y.roomRefused.union(Set(x.node)) else y.roomRefused
      val z = { ...y, bounced: y.bounced or (x.why == "moved" and y.fullAt != 0 and x.to == y.fullAt), roomRefused: full }
      if (y.st != "wait" or y.attempt != a) s' = st1
      // A refusal that has to wait: the actor may be free moments later.
      else if (x.why == "fenced") {
        val w = { ...z, waits: y.waits + 1, target: if (s.mut == "KEEP_ROUTE") y.target else 0 }
        val route = if (s.mut == "KEEP_ROUTE") s.route else 0
        if (endsNow(s, y)) s' = { ...setSend(st1, m, neverRan({ ...w, endedAt: a })), route: route }
        else s' = { ...setSend(st1, m, waitOrEnd({ ...w, endedAt: if (callerOnly(y)) a else -1 }, s.mut)), route: route }
      }
      // A full mailbox can clear up, so a send with a budget from the helper waits and goes to the
      // same node again. Any other send ends at once. The route stands, because the actor did not move.
      else if (x.why == "full") {
        val w = { ...z, heardFull: true }
        val waits = if (y.helper) s.mut != "FULL_ENDS_HELPER" else s.mut == "FULL_WAITS_WITHOUT_BUDGET"
        s' = setSend(st1, m, if (waits) waitOrEnd(w, s.mut) else neverRan(w))
      }
      // A hook that always fails would only fail again, whoever asked.
      else if (x.why == "hook") {
        val w = { ...z, heardHook: true }
        s' = setSend(st1, m, if (s.mut == "HOOK_WAITS") waitOrEnd(w, s.mut) else neverRan(w))
      }
      else if (n >= REFUSAL_LIMIT and s.mut != "NO_REFUSAL_LIMIT")
        s' = setSend(st1, m, neverRan({ ...z, refusals: n, capacity: cap }))
      else if (s.mut == "KEEP_ROUTE") s' = setSend(st1, m, { ...z, st: "open", refusals: n, capacity: cap })
      else if (x.why == "moved")
        s' = { ...setSend(st1, m, { ...z, st: "open", target: x.to, refusals: n }), route: x.to }
      // The wait for room was the last resort.
      else if (x.mayWait) s' = setSend(st1, m, neverRan({ ...z, refusals: n, capacity: cap }))
      // The sender picks a node whose lease shows room and that has not refused it for room. The lease can be stale.
      else if (NODES.exists(q => not(full.contains(q)) and s.room.get(q)))
        all { not(full.contains(p)), s.room.get(p),
          s' = { ...setSend(st1, m, { ...z, st: "open", target: p, refusals: n, capacity: cap }), route: 0 } }
      // No such node, so the sender sends once more to the node that refused last and lets the message wait.
      else all { p == x.node,
        s' = { ...setSend(st1, m, { ...z, st: "open", target: p, refusals: n, capacity: cap, mayWait: true }), route: 0 } } } }
  // The pick written runs use: the lowest node showing room that has not refused for room, or else the node that refused last.
  def pick(a0: int, m: int): int = {
    val n = k(m, a0).node
    val shown = NODES.filter(q => q != n and not(c(m).roomRefused.contains(q)) and s.room.get(q))
    if (shown.size() == 0) n else shown.fold(99, (b, q) => if (q < b) q else b)
  }
  action refusalArrive(m, a) = refusalArriveAt(m, a, pick(a, m))

  // Each group chooses only what its actions need. TLC tries every combination of the choices for
  // every action in a group, so one flat list of choices costs it several times the time.
  action sendStep = { nondet m = MSGS.oneOf() nondet w = Bool.oneOf() any { send(m, w), sendWithBudget(m) } }
  action senderStep = { nondet m = MSGS.oneOf()
    any { lookup(m), transmit(m), openFail(m), waitLimit(m), backoffEnd(m), budgetEnd(m) } }
  action attemptStep = { nondet m = MSGS.oneOf() nondet a = ATTEMPTS.oneOf()
    any { arrive(m, a), arriveFull(m, a), arriveHook(m, a), giveUp(m, a), roomFreed(m, a), roomOut(m, a), start(m, a), finish(m, a), release(m, a),
      replyArrive(m, a), unknownArrive(m, a), dropWire(m, a) } }
  action unknownWriteStep = { nondet m = MSGS.oneOf() nondet a = ATTEMPTS.oneOf() nondet w = Bool.oneOf() giveUpUnknown(m, a, w) }
  action refusalStep = { nondet m = MSGS.oneOf() nondet a = ATTEMPTS.oneOf() nondet p = NODES.oneOf() refusalArriveAt(m, a, p) }
  action worldStep = { nondet n = NODES.oneOf()
    any { otherClaim(n), evict(n), lapse(n), crash(n), restart(n), fence(n), breakConn(n), setRoom(n) } }
  action step = any { sendStep, senderStep, attemptStep, unknownWriteStep, refusalStep, worldStep }

  // For random search. `step` picks a message and attempt before it knows what is enabled, so most
  // picks do nothing and a plain run stops early. This picks only attempts that exist and can always
  // take a step. Every action of `step` is in one of three lists. A fault that ends a send gets a
  // small share, because a send has to live for four refusals or three waits before those limits can
  // break. A fault that moves the world under a send gets more, and a failed open competes evenly with a
  // successful one, or a run of them would almost never reach a budget. A write of the record sits
  // with the faults, or it would land before anything could race it. See docs/messaging.md for the rates.
  action simStep = {
    nondet n = NODES.oneOf()
    nondet m = MSGS.oneOf()
    val made = ATTEMPTS.filter(a => not(Set("none", "gone").contains(k(m, a).st)))
    nondet a = (if (made.size() == 0) Set(1) else made).oneOf()
    nondet w = Bool.oneOf()
    nondet p = NODES.oneOf()
    nondet choice = 0.to(19).oneOf()
    if (choice == 0) any { breakConn(n), crash(n), waitLimit(m), budgetEnd(m), dropWire(m, a), s' = s }
    else if (choice <= 5) any { otherClaim(n), evict(n), lapse(n), restart(n), fence(n), setRoom(n),
      openFail(m), roomOut(m, a), giveUp(m, a), giveUpUnknown(m, a, w), arriveFull(m, a), arriveHook(m, a), s' = s }
    else any { send(m, w), sendWithBudget(m), lookup(m), transmit(m), openFail(m), backoffEnd(m), arrive(m, a), roomFreed(m, a), start(m, a), finish(m, a), release(m, a),
      replyArrive(m, a), unknownArrive(m, a), refusalArriveAt(m, a, p), s' = s }
  }

  // ---- Properties ----
  val atMostOnce = MSGS.forall(m => s.handled.get(m) <= 1)
  // One live attempt per message, so a resend never overlaps the attempt before it.
  val oneLiveCopy = MSGS.forall(m => ATTEMPTS.filter(a => live(k(m, a))).size() <= 1)
  val refusedNeverRan = tuples(MSGS, ATTEMPTS).forall(p => s.attempts.get(p).st != "refused" or not(s.attempts.get(p).started))
  // An error that says the message never ran means no handler ran.
  val retryMeansNotRun = MSGS.forall(m => c(m).outcome != "neverRan" or s.handled.get(m) == 0)
  // A sender that got a reply got its own message's reply.
  val okMeansHandled = MSGS.forall(m => c(m).outcome != "ok" or s.handled.get(m) == 1)
  // A wait always has something that can end it: its attempt's connection is up, or it stays inside the node.
  val waitHasLifeline = MSGS.forall(m => c(m).st != "wait" or {
    val x = k(m, c(m).attempt)
    x.node == SENDER or (s.conn.get(x.node)) })
  val attemptsBounded = MSGS.forall(m => c(m).refusals <= REFUSAL_LIMIT)
  val ranOnOwner = tuples(MSGS, ATTEMPTS).forall(p => not(s.attempts.get(p).started)
    or s.claims.contains((s.attempts.get(p).epoch, s.attempts.get(p).node)))
  // A refusal that names a new owner needs a reason: the first can come from a stale route, and each
  // later one from a change to the record or a lease.
  val refusalsNeedAMove = MSGS.forall(m => c(m).st == "idle" or
    c(m).refusals - c(m).capacity <= c(m).changes + 1)
  // No node sends a message back to a node that has just refused it for lack of room, while
  // nothing about the record or the leases has changed. That is what a bounce looks like to a sender.
  val noBounce = MSGS.forall(m => not(c(m).bounced))
  // A send with a caller makes no further attempt once it has had to end at once.
  val callerEndsAtOnce = MSGS.forall(m => c(m).endedAt == -1 or c(m).attempt == c(m).endedAt)
  // A send stops at its budget.
  val budgetBounded = MSGS.forall(m => c(m).retries <= RETRY_LIMIT)
  // Only a budget from the helper waits out a full mailbox.
  val fullEndsWithoutBudget = MSGS.forall(m => not(c(m).heardFull) or c(m).helper or c(m).st == "done")
  // A budget from the helper does wait it out, for as long as there is any budget.
  val helperWaitsOutFull = MSGS.forall(m => not(c(m).helper and c(m).heardFull) or c(m).retries >= 1 or RETRY_LIMIT == 0)
  // A failed load ends every send, with a budget or without one.
  val hookEndsAtOnce = MSGS.forall(m => not(c(m).heardHook) or c(m).st == "done")
  // A record stops naming a node that holds the actor only because of a later claim.
  val recordOutlivesHolder = NODES.forall(n => s.holds.get(n) == 0 or s.epoch > s.holds.get(n) or s.owner == n)
  // Only a claim raises the epoch, which storage's reuse check counts on.
  val everyEpochClaimed = s.epoch == 0 or NODES.exists(n => s.claims.contains((s.epoch, n)))
  // A send that has read the new address does not go out on the connection to the old one.
  val newAddressNewConnection = MSGS.forall(m => not(c(m).sawNewAddress and c(m).st == "open" and s.old.get(c(m).target)))
  val safety = atMostOnce and oneLiveCopy and refusedNeverRan and retryMeansNotRun and okMeansHandled
    and waitHasLifeline and attemptsBounded and ranOnOwner and refusalsNeedAMove and noBounce
    and callerEndsAtOnce and budgetBounded and recordOutlivesHolder and everyEpochClaimed
    and fullEndsWithoutBudget and helperWaitsOutFull and hookEndsAtOnce and newAddressNewConnection

  // ---- Witnesses, each false in some reachable state ----
  val witnessErrorAndRan = not(MSGS.exists(m => c(m).outcome == "unknown" and s.handled.get(m) == 1))
  val witnessErrorNotRun = not(MSGS.exists(m => c(m).outcome == "unknown" and s.handled.get(m) == 0))
  val witnessResentAndOk = not(MSGS.exists(m => c(m).outcome == "ok" and c(m).attempt >= 2))
  val witnessRetry = not(MSGS.exists(m => c(m).outcome == "neverRan"))
  val witnessReordered = s.order != [2, 1]
  val witnessPlaced = not(MSGS.exists(m => c(m).outcome == "ok" and c(m).capacity >= 1))
  val witnessFenceThenOk = not(MSGS.exists(m => c(m).outcome == "ok" and c(m).refusals + c(m).waits >= 1 and s.epoch >= 2))
  // A handler's message got through after a refusal that had to wait.
  val witnessHandlerRetry = not(MSGS.exists(m => not(c(m).hasCaller) and c(m).outcome == "ok" and c(m).waits >= 1))
  val witnessCallerEnded = not(MSGS.exists(m => callerOnly(c(m)) and c(m).outcome == "neverRan" and c(m).waits >= 1))
  val witnessBudgetUsed = not(MSGS.exists(m => not(c(m).hasCaller) and c(m).outcome == "neverRan" and c(m).retries >= 1))
  val witnessNoRoomAnywhere = not(tuples(MSGS, ATTEMPTS).exists(p => s.attempts.get(p).st == "roomwait"))
  val witnessWaitedThenOk = not(MSGS.exists(m => c(m).mayWait and c(m).outcome == "ok"))
  val witnessGaveUp = not(s.owner == 0 and s.epoch >= 1)
  // A send with a budget from the helper heard a full mailbox and got through later.
  val witnessFullThenOk = not(MSGS.exists(m => c(m).helper and c(m).heardFull and c(m).outcome == "ok"))
  // A handler's message heard a full mailbox and ended there.
  val witnessFullEnded = not(MSGS.exists(m => not(c(m).helper) and c(m).heardFull and c(m).outcome == "neverRan"))
  // A send with a budget from the helper heard a failed load and ended with budget left.
  val witnessHookEnded = not(MSGS.exists(m => c(m).helper and c(m).heardHook and c(m).outcome == "neverRan" and c(m).retries < RETRY_LIMIT))
  val witnessWriteUnknown = not(tuples(MSGS, ATTEMPTS).exists(p => s.attempts.get(p).wrote) and s.owner == 0)
}
