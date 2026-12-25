// One node's execution layer: mailboxes, one handler at a time, failed handlers, the
// reply gate, loading, unloading, capacity and the log limit. Storage and ownership
// are abstracted: `durable` counts confirmed commits, `history` is what a restore
// returns, and `owner` is the newest epoch any node claimed.
//
// `s.mut` is fixed at the start. "NONE" is the protocol, and any other value removes
// one named rule. See docs/execution.md for the list.
module execution {
  pure val ACTORS = Set(1, 2, 3)
  pure val MSGS = Set(1, 2, 3, 4, 5)
  pure def actorOf(m: int): int = if (m <= 3) 1 else m - 2
  pure val MAILBOX_LIMIT = 2
  pure val LOADED_LIMIT = 2
  pure val LOADING_LIMIT = 1
  pure val MAX_EPOCH = 5
  pure val MAX_STEALS = 1
  pure val MAX_RESENDS = 2
  // Log frames at which handlers stop starting, and the most one commit adds.
  pure val LOG_LIMIT = 3
  pure val TXN_FRAMES = 2
  pure val FOREIGN = 99

  type Ticket = { msg: int, ok: bool, view: List[int], sends: bool }
  type Actor = {
    stage: str, epoch: int, mailbox: List[int],
    cur: int, phase: str, cancelled: bool, txn: List[int], outbox: bool,
    memory: List[int], instance: bool, saved: List[int],
    gate: List[Ticket], batch: List[Ticket], checkPhase: int, checkOK: bool,
    snapshot: bool, shipped: int, durable: int, capturing: bool, capMark: int,
    log: int, resettable: bool, zombie: bool,
    produced: List[int], releasedOrder: List[int],
    // This activation's load began with no message: a wake's.
    woke: bool
  }
  type Msg = { status: str, write: bool, send: bool, ran: int, view: List[int], ok: bool, resends: int }
  type State = {
    mode: str, actors: int -> Actor, msgs: int -> Msg,
    owner: int -> int, history: int -> List[int], steals: int,
    sent: Set[int], instanceOK: bool, overlapOK: bool, mut: str
  }
  var s: State

  pure val emptyActor: Actor = {
    stage: "unloaded", epoch: 0, mailbox: [],
    cur: 0, phase: "none", cancelled: false, txn: [], outbox: false,
    memory: [], instance: false, saved: [],
    gate: [], batch: [], checkPhase: 0, checkOK: false,
    snapshot: false, shipped: 0, durable: 0, capturing: false, capMark: 0,
    log: 0, resettable: false, zombie: false,
    produced: [], releasedOrder: [], woke: false
  }
  pure val emptyMsg: Msg = { status: "new", write: false, send: false, ran: 0, view: [], ok: false, resends: 0 }
  pure val initial: State = {
    mode: "live", actors: ACTORS.mapBy(_ => emptyActor), msgs: MSGS.mapBy(_ => emptyMsg),
    owner: ACTORS.mapBy(_ => 0), history: ACTORS.mapBy(_ => []), steals: 0,
    sent: Set(), instanceOK: true, overlapOK: true, mut: "NONE"
  }
  action init = s' = initial
  action initMut(name: str): bool = s' = { ...initial, mut: name }
  action init_REENTRANT = initMut("REENTRANT")
  action init_RELOAD_OVER_ZOMBIE = initMut("RELOAD_OVER_ZOMBIE")
  action init_COMMIT_ON_FAILURE = initMut("COMMIT_ON_FAILURE")
  action init_ERROR_SKIPS_GATE = initMut("ERROR_SKIPS_GATE")
  action init_RELEASE_BEFORE_DURABLE = initMut("RELEASE_BEFORE_DURABLE")
  action init_SKIP_CHECK = initMut("SKIP_CHECK")
  action init_JOIN_RUNNING_CHECK = initMut("JOIN_RUNNING_CHECK")
  action init_SEND_EARLY = initMut("SEND_EARLY")
  action init_GATE_REORDER = initMut("GATE_REORDER")
  action init_SKIP_REBUILD = initMut("SKIP_REBUILD")
  action init_KEEP_FAILED_SENDS = initMut("KEEP_FAILED_SENDS")
  action init_KEEP_INSTANCE = initMut("KEEP_INSTANCE")
  action init_NO_MAILBOX_LIMIT = initMut("NO_MAILBOX_LIMIT")
  action init_NO_LOADED_LIMIT = initMut("NO_LOADED_LIMIT")
  action init_NO_LOADING_LIMIT = initMut("NO_LOADING_LIMIT")
  action init_HOOK_HOLDS_PLACE = initMut("HOOK_HOLDS_PLACE")
  action init_WAKES_TAKE_ALL = initMut("WAKES_TAKE_ALL")
  action init_WAKES_GO_FIRST = initMut("WAKES_GO_FIRST")
  action init_REFUSE_RAN_MESSAGE = initMut("REFUSE_RAN_MESSAGE")
  action init_EVICT_WITH_HELD = initMut("EVICT_WITH_HELD")
  action init_EVICT_WITH_MAILBOX = initMut("EVICT_WITH_MAILBOX")
  action init_ROUTE_DROPS_MAILBOX = initMut("ROUTE_DROPS_MAILBOX")
  action init_NO_LOG_LIMIT = initMut("NO_LOG_LIMIT")

  pure def prefix(a: List[int], b: List[int]): bool =
    a.length() <= b.length() and a.indices().forall(i => a[i] == b[i])
  pure def ids(l: List[int]): Set[int] = l.foldl(Set(), (acc, x) => acc.union(Set(x)))
  pure def ticketIds(l: List[Ticket]): Set[int] = l.foldl(Set(), (acc, t) => acc.union(Set(t.msg)))
  pure def count(l: List[int], v: int): int = l.foldl(0, (n, x) => if (x == v) n + 1 else n)
  pure val LOADED_STAGES = Set("claiming", "restoring", "building", "ready", "rebuilding", "closing")
  // The stages that hold a load place. The activation hook ("building") holds none, as a rebuild holds none: a hook
  // may wait on another actor's load, which a place it held would keep from starting. The model has no "starting"
  // stage: the core's `Starting` (the start hook, with the database ready) holds a place, and here it is part of
  // "restoring".
  pure val LOADING_STAGES = Set("claiming", "restoring")
  def x(a) = s.actors.get(a)
  def m(i) = s.msgs.get(i)
  val loadedCount = ACTORS.filter(a => LOADED_STAGES.contains(s.actors.get(a).stage)).size()
  // HOOK_HOLDS_PLACE removes the rule above: the activation hook holds a place again.
  val loadingCount = ACTORS.filter(a => LOADING_STAGES.contains(s.actors.get(a).stage)
    or (s.mut == "HOOK_HOLDS_PLACE" and s.actors.get(a).stage == "building")).size()

  // ---- A failed ownership check or a lost lease ----
  // Held work fails with an unknown outcome. Waiting messages never reached a
  // handler, so they are refused, which tells the sender a resend is safe.
  pure def fence(st: State, a: int): State = {
    val y = st.actors.get(a)
    val held = ticketIds(y.gate.concat(y.batch))
    val box = ids(y.mailbox)
    val runLabel = if (st.mut == "REFUSE_RAN_MESSAGE") "refused" else "error"
    // Anything still in flight for this activation: a handler, a commit or rollback, an
    // install, an activation hook or a capture. A reload waits until it ends.
    val keeps = y.phase != "none" or y.capturing
      or Set("restoring", "building", "rebuilding", "closing").contains(y.stage)
    { ...st,
      actors: st.actors.set(a, { ...emptyActor, epoch: y.epoch, zombie: y.zombie or keeps,
        produced: y.produced, releasedOrder: y.releasedOrder }),
      msgs: MSGS.mapBy(i => {
        val o = st.msgs.get(i)
        if (held.contains(i)) { ...o, status: "error" }
        else if (box.contains(i)) { ...o, status: "refused" }
        else if (y.cur == i) { ...o, status: runLabel }
        else o
      }) }
  }

  // ---- Environment: other nodes and the node's own life ----
  action steal(a) = all {
    s.steals < MAX_STEALS, s.owner.get(a) < MAX_EPOCH,
    s' = { ...s, steals: s.steals + 1, owner: s.owner.set(a, s.owner.get(a) + 1),
      history: s.history.setBy(a, h => h.append(FOREIGN)) }
  }
  action leaseStop = all {
    s.mode == "live",
    s' = { ...ACTORS.fold(s, (st, a) => fence(st, a)), mode: "stopped" }
  }
  action rejoin = all { s.mode == "stopped", s' = { ...s, mode: "live" } }
  action crash = s' = { ...s, mode: "live",
    actors: ACTORS.mapBy(a => { ...emptyActor, epoch: x(a).epoch, produced: x(a).produced, releasedOrder: x(a).releasedOrder }),
    msgs: MSGS.mapBy(i => if (Set("queued", "running", "held").contains(m(i).status)) { ...m(i), status: "lost" } else m(i)) }
  action shutdown = {
    val box = ACTORS.fold(Set(), (acc, a) => acc.union(ids(x(a).mailbox)))
    all { s.mode == "live",
      s' = { ...s, mode: "draining",
        actors: ACTORS.mapBy(a => {
          val y = x(a)
          { ...y, mailbox: [], stage: if (y.stage == "waiting") "unloaded" else y.stage } }),
        msgs: MSGS.mapBy(i => if (box.contains(i)) { ...m(i), status: "refused" } else m(i)) } }
  }

  // ---- Senders ----
  action accept(i, write, send) = {
    val a = actorOf(i)
    val y = x(a)
    val full = y.mailbox.length() >= MAILBOX_LIMIT and s.mut != "NO_MAILBOX_LIMIT"
    all { m(i).status == "new",
      if (s.mode != "live" or full)
        s' = { ...s, msgs: s.msgs.set(i, { ...m(i), status: "refused", write: write, send: send }) }
      else
        s' = { ...s,
          actors: s.actors.set(a, { ...y, mailbox: y.mailbox.append(i),
            stage: if (y.stage == "unloaded") "waiting" else y.stage }),
          msgs: s.msgs.set(i, { ...m(i), status: "queued", write: write, send: send }) } }
  }
  // A resend after a refusal, which Messaging does only when the first attempt ran no handler.
  action resend(i) = all {
    m(i).status == "refused", m(i).resends < MAX_RESENDS,
    s' = { ...s, msgs: s.msgs.setBy(i, o => { ...o, status: "new", resends: o.resends + 1 }) }
  }

  // ---- Loading ----
  // A wake: a timer or a read asks for an actor with no message, and its load waits like a message's.
  action wake(a) = all {
    s.mode == "live", x(a).stage == "unloaded", x(a).mailbox.length() == 0,
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, stage: "waiting" }) }
  }
  // The places loads with no message may take: all but the last LOADING_LIMIT, and at least one.
  pure val WAKE_PLACES = if (LOADED_LIMIT > LOADING_LIMIT) LOADED_LIMIT - LOADING_LIMIT else 1
  // An actor waits with a message, and leftover work does not hold its load back.
  def askedWaits(a: int): bool = and { x(a).stage == "waiting", x(a).mailbox.length() > 0, not(x(a).zombie) }
  // Whether this actor's load may begin now. A load with no message (a wake's) goes after every load a message
  // asked for (WAKES_GO_FIRST removes that), and takes at most WAKE_PLACES places, so a message's load finds one once
  // the loads before it end (WAKES_TAKE_ALL removes that).
  def mayBegin(a: int): bool = and {
    s.mode == "live", x(a).stage == "waiting",
    not(x(a).zombie) or s.mut == "RELOAD_OVER_ZOMBIE",
    loadingCount < LOADING_LIMIT or s.mut == "NO_LOADING_LIMIT",
    loadedCount < LOADED_LIMIT or s.mut == "NO_LOADED_LIMIT",
    x(a).mailbox.length() > 0 or and {
      loadedCount < WAKE_PLACES or s.mut == "WAKES_TAKE_ALL",
      ACTORS.forall(b => not(askedWaits(b))) or s.mut == "WAKES_GO_FIRST",
    },
  }
  action beginLoad(a) = all {
    mayBegin(a),
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, stage: "claiming", woke: y.mailbox.length() == 0 }) }
  }
  pure def refuseBox(st: State, a: int): State = {
    val box = ids(st.actors.get(a).mailbox)
    { ...st, msgs: MSGS.mapBy(i => if (box.contains(i)) { ...st.msgs.get(i), status: "refused" } else st.msgs.get(i)) }
  }
  // No room for 5 seconds, or the claim table found another owner.
  action noRoom(a) = all {
    x(a).stage == "waiting",
    s' = { ...refuseBox(s, a), actors: s.actors.setBy(a, y => { ...y, stage: "unloaded", mailbox: [] }) }
  }
  action claimRouted(a) = all {
    x(a).stage == "claiming",
    val after = if (s.mut == "ROUTE_DROPS_MAILBOX") s else refuseBox(s, a)
    s' = { ...after, actors: s.actors.setBy(a, y => { ...y, stage: "unloaded", mailbox: [] }) }
  }
  action claimWon(a) = all {
    x(a).stage == "claiming", s.owner.get(a) < MAX_EPOCH,
    s' = { ...s, owner: s.owner.set(a, s.owner.get(a) + 1),
      actors: s.actors.setBy(a, y => { ...y, stage: "restoring", epoch: s.owner.get(a) + 1, produced: [], releasedOrder: [] }) }
  }
  action restored(a) = all {
    x(a).stage == "restoring",
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, stage: "building", saved: s.history.get(a),
      shipped: s.history.get(a).length(), durable: s.history.get(a).length(), snapshot: false, log: 0, resettable: false }) }
  }
  action snapshotLand(a) = all {
    LOADED_STAGES.contains(x(a).stage), x(a).stage != "claiming", x(a).stage != "restoring", not(x(a).snapshot),
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, snapshot: true }) }
  }
  action built(a) = all {
    x(a).stage == "building",
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, stage: "ready", instance: true, memory: y.saved }) }
  }
  // The activation hook failed. Waiting messages never reached a handler.
  action buildFailed(a) = all {
    x(a).stage == "building" or x(a).stage == "rebuilding",
    s' = { ...refuseBox(s, a), actors: s.actors.setBy(a, y => { ...y, stage: "closing", instance: false, memory: [], mailbox: [] }) }
  }

  // ---- One handler ----
  action startHandler(a) = {
    val y = x(a)
    all { s.mode == "live", y.stage == "ready", y.mailbox.length() > 0,
      y.cur == 0 or (s.mut == "REENTRANT" and y.phase == "awaiting"),
      y.log < LOG_LIMIT or y.resettable or s.mut == "NO_LOG_LIMIT",
      val i = y.mailbox[0]
      s' = { ...s,
        instanceOK: s.instanceOK and y.memory == y.saved.concat(y.txn),
        overlapOK: s.overlapOK and not(y.zombie),
        actors: s.actors.set(a, { ...y, mailbox: y.mailbox.slice(1, y.mailbox.length()), cur: i,
          phase: "running", cancelled: false, outbox: if (s.mut == "REENTRANT") y.outbox else false,
          txn: if (s.mut == "REENTRANT") y.txn else [] }),
        msgs: s.msgs.setBy(i, o => { ...o, status: "running", ran: o.ran + 1 }) } }
  }
  // Each writing message makes two writes, so a half-made change is visible.
  action handlerWrite(a) = {
    val y = x(a)
    all { y.phase == "running", m(y.cur).write, count(y.txn, y.cur) < 2,
      s' = { ...s, actors: s.actors.set(a, { ...y, txn: y.txn.append(y.cur), memory: y.memory.append(y.cur) }) } }
  }
  action handlerSend(a) = all {
    x(a).phase == "running", m(x(a).cur).send, not(x(a).outbox),
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, outbox: true }) }
  }
  action awaitStart(a) = all { x(a).phase == "running",
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, phase: "awaiting" }) } }
  action awaitEnd(a) = all { x(a).phase == "awaiting", not(x(a).cancelled),
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, phase: "running" }) } }
  action blockStart(a) = all { x(a).phase == "running",
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, phase: "blocked" }) } }
  action blockEnd(a) = all { x(a).phase == "blocked",
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, phase: "running" }) } }
  action deadline(a) = all { Set("running", "awaiting", "blocked").contains(x(a).phase), not(x(a).cancelled),
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, cancelled: true }) } }
  action cancelTaken(a) = all { x(a).phase == "awaiting", x(a).cancelled,
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, phase: "returnedFail" }) } }
  action returnOk(a) = {
    val y = x(a)
    all { y.phase == "running", count(y.txn, y.cur) == 0 or count(y.txn, y.cur) == 2,
      not(m(y.cur).write) or count(y.txn, y.cur) == 2,
      s' = { ...s, actors: s.actors.set(a, { ...y, phase: "returnedOk" }) } }
  }
  action returnFail(a) = all { x(a).phase == "running",
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, phase: "returnedFail" }) } }

  action commit(a) = {
    val y = x(a)
    val saved = y.saved.concat(y.txn)
    val t = { msg: y.cur, ok: true, view: saved, sends: y.outbox }
    val frames = y.txn.length()
    val joins = s.mut == "JOIN_RUNNING_CHECK" and y.checkPhase > 0
    all { y.phase == "returnedOk", not(y.cancelled),
      s' = { ...s,
        sent: if (s.mut == "SEND_EARLY" and y.outbox) s.sent.union(Set(y.cur)) else s.sent,
        actors: s.actors.set(a, { ...y, saved: saved, txn: [], cur: 0, phase: "none", outbox: false,
          gate: if (joins) y.gate else y.gate.append(t),
          batch: if (joins) y.batch.append(t) else y.batch,
          produced: y.produced.append(y.cur),
          // A commit after a reset starts the log over. One that writes nothing leaves it.
          log: if (frames == 0) y.log else if (y.resettable) frames else y.log + frames,
          resettable: y.resettable and frames == 0 }),
        msgs: s.msgs.setBy(y.cur, o => { ...o, status: "held", view: saved, ok: true }) } }
  }
  // A failed handler, or a commit that failed. Roll back, send the error through the
  // gate, and rebuild the instance before the next message.
  action rollback(a) = {
    val y = x(a)
    val saved = if (s.mut == "COMMIT_ON_FAILURE") y.saved.concat(y.txn) else y.saved
    val t = { msg: y.cur, ok: false, view: saved, sends: y.outbox and s.mut == "KEEP_FAILED_SENDS" }
    val rebuild = s.mut != "SKIP_REBUILD"
    all { y.phase == "returnedFail" or y.phase == "returnedOk",
      s' = { ...s,
        actors: s.actors.set(a, { ...y, saved: saved, txn: [], cur: 0, phase: "none", outbox: false,
          stage: if (rebuild) "rebuilding" else "ready", instance: not(rebuild),
          gate: if (s.mut == "ERROR_SKIPS_GATE") y.gate else y.gate.append(t),
          produced: if (s.mut == "ERROR_SKIPS_GATE") y.produced else y.produced.append(y.cur),
          }),
        msgs: s.msgs.setBy(y.cur, o => { ...o,
          status: if (s.mut == "ERROR_SKIPS_GATE") "released" else "held", view: saved, ok: false }) } }
  }
  action rebuilt(a) = all { x(a).stage == "rebuilding",
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, stage: "ready", instance: true, memory: y.saved }) } }
  // A blocked handler from a fenced activation finally returns.
  action zombieGone(a) = all { x(a).zombie,
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, zombie: false }) } }

  // ---- Upload and the ownership check, as the layers below provide them ----
  // One capture at a time. It sees the commits made when it starts, and a commit may
  // land before it ends.
  action captureStart(a) = all { x(a).snapshot, not(x(a).capturing), x(a).stage != "closing",
    x(a).shipped == x(a).durable, x(a).saved.length() > x(a).shipped,
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, capturing: true, capMark: y.saved.length() }) } }
  action captureDone(a) = all { x(a).capturing,
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, capturing: false, shipped: y.capMark }) } }
  // With no handler running and every commit copied, a checkpoint and a fresh read
  // leave nothing holding the log, so the next commit starts it over.
  action checkpoint(a) = all { x(a).stage == "ready", x(a).phase == "none", not(x(a).capturing),
    x(a).log > 0, not(x(a).resettable), x(a).shipped == x(a).saved.length(),
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, resettable: true }) } }
  action uploadLand(a) = {
    val y = x(a)
    all { y.shipped > y.durable,
      s' = { ...s,
        actors: s.actors.set(a, { ...y, durable: y.shipped }),
        history: if (y.epoch == s.owner.get(a)) s.history.set(a, y.saved.slice(0, y.shipped)) else s.history } }
  }
  pure def readyPrefix(g: List[Ticket], durable: int): List[Ticket] =
    g.foldl({ out: [], open: true }, (acc, t) =>
      if (acc.open and t.view.length() <= durable) { out: acc.out.append(t), open: true }
      else { out: acc.out, open: false }).out
  action checkStart(a) = {
    val y = x(a)
    val limit = if (s.mut == "RELEASE_BEFORE_DURABLE") 1000 else y.durable
    val ready = readyPrefix(y.gate, limit)
    val pick = if (s.mut == "GATE_REORDER" and y.gate.length() >= 2 and y.gate[1].view.length() <= limit)
      [y.gate[1]] else ready
    val rest = if (s.mut == "GATE_REORDER" and y.gate.length() >= 2 and y.gate[1].view.length() <= limit)
      [y.gate[0]].concat(y.gate.slice(2, y.gate.length())) else y.gate.slice(ready.length(), y.gate.length())
    all { y.snapshot, y.checkPhase == 0, pick.length() > 0, LOADED_STAGES.contains(y.stage),
      s' = { ...s, actors: s.actors.set(a, { ...y, batch: pick, gate: rest, checkPhase: 1 }) } }
  }
  action checkRead(a) = all { x(a).checkPhase == 1,
    s' = { ...s, actors: s.actors.setBy(a, y => { ...y, checkPhase: 2,
      checkOK: y.epoch == s.owner.get(a) or s.mut == "SKIP_CHECK" }) } }
  action checkResponse(a) = {
    val y = x(a)
    all { y.checkPhase == 2,
      if (y.checkOK) {
        val rel = ticketIds(y.batch)
        val out = y.batch.foldl(Set(), (acc, t) => if (t.sends) acc.union(Set(t.msg)) else acc)
        s' = { ...s, sent: s.sent.union(out),
          actors: s.actors.set(a, { ...y, batch: [], checkPhase: 0,
            releasedOrder: y.batch.foldl(y.releasedOrder, (l, t) => l.append(t.msg)) }),
          msgs: MSGS.mapBy(i => if (rel.contains(i)) { ...m(i), status: "released" } else m(i)) }
      } else s' = fence(s, a) }
  }

  // ---- Unloading ----
  action closeStart(a) = {
    val y = x(a)
    all { y.stage == "ready", y.phase == "none", y.snapshot, not(y.capturing),
      y.mailbox.length() == 0 or s.mut == "EVICT_WITH_MAILBOX",
      (y.gate.length() == 0 and y.batch.length() == 0 and y.checkPhase == 0) or s.mut == "EVICT_WITH_HELD",
      s' = { ...s, actors: s.actors.set(a, { ...y, stage: "closing" }) } }
  }
  // The final snapshot is stored. A message that arrived during closing stays in the
  // mailbox and starts the next load.
  action closeFinish(a) = {
    val y = x(a)
    val dropBox = s.mut == "EVICT_WITH_MAILBOX"
    val keep = s.mut == "KEEP_INSTANCE"
    all { y.stage == "closing", y.snapshot, not(y.capturing),
      (y.gate.length() == 0 and y.batch.length() == 0 and y.checkPhase == 0) or s.mut == "EVICT_WITH_HELD",
      s' = { ...s,
        history: if (y.epoch == s.owner.get(a)) s.history.set(a, y.saved) else s.history,
        actors: s.actors.set(a, { ...emptyActor, epoch: y.epoch, zombie: y.zombie,
          produced: y.produced, releasedOrder: y.releasedOrder,
          instance: keep, memory: if (keep) y.memory else [],
          mailbox: if (dropBox) [] else y.mailbox,
          stage: if (not(dropBox) and y.mailbox.length() > 0 and s.mode == "live") "waiting" else "unloaded" }) } }
  }

  action step = {
    nondet a = ACTORS.oneOf()
    nondet i = MSGS.oneOf()
    nondet w = Bool.oneOf()
    nondet d = Bool.oneOf()
    any {
      accept(i, w, d), resend(i), wake(a), beginLoad(a), noRoom(a), claimRouted(a), claimWon(a), restored(a),
      snapshotLand(a), built(a), buildFailed(a), startHandler(a), handlerWrite(a), handlerSend(a),
      awaitStart(a), awaitEnd(a), blockStart(a), blockEnd(a), deadline(a), cancelTaken(a),
      returnOk(a), returnFail(a), commit(a), rollback(a), rebuilt(a), zombieGone(a),
      captureStart(a), captureDone(a), checkpoint(a), uploadLand(a), checkStart(a), checkRead(a), checkResponse(a),
      closeStart(a), closeFinish(a), steal(a), leaseStop, rejoin, crash, shutdown
    }
  }

  // Simulation-only bias. `step` stays the unrestricted relation. Faults fire rarely,
  // because any action chosen uniformly would crash most runs before a first reply.
  // Failed returns, awaits, deadlines and the one steal get a share of their own, large
  // enough to meet a reload and small enough that most runs reach a release first.
  // `zombieGone` stays out of the common list, so that leftover work lasts long enough
  // to meet a reload.
  action commonStep(a: int, i: int, w: bool, d: bool): bool = any {
    accept(i, w, d), resend(i), wake(a), beginLoad(a), claimWon(a), restored(a),
    snapshotLand(a), built(a), startHandler(a), handlerWrite(a), handlerSend(a),
    awaitEnd(a), blockEnd(a), cancelTaken(a), returnOk(a),
    commit(a), rollback(a), rebuilt(a),
    captureStart(a), captureDone(a), checkpoint(a), uploadLand(a), checkStart(a), checkRead(a), checkResponse(a),
    closeStart(a), closeFinish(a), rejoin
  }
  action simStep = {
    nondet choice = 0.to(39).oneOf()
    nondet a = ACTORS.oneOf()
    nondet i = MSGS.oneOf()
    nondet w = Bool.oneOf()
    nondet d = Bool.oneOf()
    if (choice == 0) step
    else if (choice <= 8) any { returnFail(a), awaitStart(a), deadline(a), commonStep(a, i, w, d) }
    else if (choice == 9) any { steal(a), commonStep(a, i, w, d) }
    else commonStep(a, i, w, d)
  }

  // ---- Properties ----
  pure def whole(l: List[int]): bool = MSGS.forall(i => {
    val n = count(l, i)
    (n == 0 or n == 2) and l.indices().forall(k => l[k] != i or (k + 1 < l.length() and l[k + 1] == i) or (k > 0 and l[k - 1] == i))
  })
  // G1
  val oneHandlerAtATime = s.overlapOK and ACTORS.forall(a => MSGS.forall(i =>
    m(i).status != "running" or actorOf(i) != a or x(a).cur == i or s.mut == "NEVER"))
  val wholeMessages = ACTORS.forall(a => whole(x(a).saved) and whole(s.history.get(a)))
  // G2
  val releasedIsSaved = MSGS.forall(i => m(i).status != "released" or prefix(m(i).view, s.history.get(actorOf(i))))
  val sendsLeaveWithChange = s.sent.forall(i => m(i).status == "released" and m(i).ok and prefix(m(i).view, s.history.get(actorOf(i))))
  val gateKeepsOrder = ACTORS.forall(a => prefix(x(a).releasedOrder, x(a).produced))
  // G3
  val instanceMatchesSaved = s.instanceOK
  val failedSendsDropped = s.sent.forall(i => m(i).ok)
  // G4
  val idleUsesNothing = ACTORS.forall(a => {
    val y = x(a)
    Set("unloaded", "waiting").contains(y.stage) implies
      (not(y.instance) and y.memory == [] and y.cur == 0 and y.gate == [] and y.batch == [])
  })
  // G5
  val mailboxBounded = ACTORS.forall(a => x(a).mailbox.length() <= MAILBOX_LIMIT)
  val loadedBounded = loadedCount <= LOADED_LIMIT
  val loadingBounded = loadingCount <= LOADING_LIMIT
  // An activation hook holds no load place: an actor a message waits for may begin its load whenever fewer than
  // LOADING_LIMIT actors claim or restore and the node has a place, whatever hooks run. A hook may wait on another
  // actor's load, which a place it held would keep out.
  val claimOrRestoreCount = ACTORS.filter(a => Set("claiming", "restoring").contains(x(a).stage)).size()
  val hookLeavesLoadRoom = ACTORS.forall(a =>
    (s.mode == "live" and askedWaits(a) and claimOrRestoreCount < LOADING_LIMIT and loadedCount < LOADED_LIMIT)
      implies mayBegin(a))
  // A message's load has room: loads with no message hold at most WAKE_PLACES places, so wakes alone never fill a node
  // with more than one place, and none begins once WAKE_PLACES are loaded, whoever holds them.
  val wakeHeldCount = ACTORS.filter(a => LOADED_STAGES.contains(x(a).stage) and x(a).woke).size()
  val askedLoadHasRoom = wakeHeldCount <= WAKE_PLACES and ACTORS.forall(a =>
    (x(a).mailbox.length() == 0 and loadedCount >= WAKE_PLACES) implies not(mayBegin(a)))
  // A message's load goes first: no load with no message may begin while one a message asked for waits.
  val messagesLoadFirst = ACTORS.forall(a => ACTORS.forall(b =>
    (x(a).mailbox.length() == 0 and askedWaits(b)) implies not(mayBegin(a))))
  // Contract with Messaging: refused means no handler ran, so a resend is safe.
  val refusedNeverRan = MSGS.forall(i => m(i).status != "refused" or m(i).ran == 0)
  val atMostOnce = MSGS.forall(i => m(i).ran <= 1)
  // No accepted message disappears.
  val everyMessageAccounted = MSGS.forall(i => {
    val y = x(actorOf(i))
    if (m(i).status == "queued") y.mailbox.indices().exists(k => y.mailbox[k] == i)
    else if (m(i).status == "running") y.cur == i
    else if (m(i).status == "held") ticketIds(y.gate.concat(y.batch)).contains(i)
    else true
  })
  // The log stays under its limit, plus the one commit that may cross it.
  val logBounded = ACTORS.forall(a => x(a).log < LOG_LIMIT + TXN_FRAMES)
  val safety = oneHandlerAtATime and wholeMessages and releasedIsSaved and sendsLeaveWithChange and gateKeepsOrder
    and instanceMatchesSaved and failedSendsDropped and idleUsesNothing and mailboxBounded and loadedBounded
    and loadingBounded and hookLeavesLoadRoom and askedLoadHasRoom and messagesLoadFirst
    and refusedNeverRan and atMostOnce and everyMessageAccounted and logBounded

  // Reachability witnesses. Each claims a path is never taken, so a search that breaks
  // one has taken that path.
  val witnessReleased = not(MSGS.exists(i => m(i).status == "released"))
  val witnessError = not(MSGS.exists(i => m(i).status == "released" and not(m(i).ok)))
  val witnessZombie = not(ACTORS.exists(a => x(a).zombie))
  val witnessSent = s.sent.size() == 0
  val witnessBatch = not(ACTORS.exists(a => x(a).batch.length() >= 2))
  val witnessRebuild = not(ACTORS.exists(a => x(a).stage == "rebuilding"))
  val witnessRefused = not(MSGS.exists(i => m(i).status == "refused"))
  val witnessCloseWithMail = not(ACTORS.exists(a => x(a).stage == "closing" and x(a).mailbox.length() > 0))
  val witnessLogLimit = not(ACTORS.exists(a => x(a).log >= LOG_LIMIT and x(a).mailbox.length() > 0))
  val witnessLogReset = not(ACTORS.exists(a => x(a).resettable))
  val witnessWakeLoaded = not(ACTORS.exists(a => x(a).woke and x(a).stage == "ready"))
  val witnessCommitDuringCapture =not(ACTORS.exists(a => x(a).capturing and x(a).capMark < x(a).saved.length()))
}
