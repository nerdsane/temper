// Messages between actors across owners. Two actors, two nodes, a handler is one step.
// Any node may claim at any moment, as in the storage model.
// A client calls actor 1 with message 1 and actor 2 with message 2. Each handler also
// sends: 1 sends 3 to actor 2, and 2 sends 4 to actor 1.
module execution_flow {
  pure val NODES = Set(1, 2)
  pure val ACTORS = Set(1, 2)
  pure val MSGS = Set(1, 2, 3, 4)
  pure val MAX_EPOCH = 4
  pure val EPOCHS = 0.to(MAX_EPOCH)
  pure def target(i: int): int = if (i == 1 or i == 4) 1 else 2
  pure def source(i: int): int = if (i == 3) 1 else if (i == 4) 2 else 0
  pure def follow(i: int): int = if (i == 1) 3 else if (i == 2) 4 else 0

  type Ticket = { msg: int, view: List[int] }
  type Inst = { phase: str, epoch: int, local: List[int], base: List[int], snap: bool,
    shipped: int, durable: int, gate: List[Ticket], batch: List[Ticket], checkPhase: int, checkOK: bool, waiting: int }
  // `sentEpoch` is the sender's epoch when the message left.
  type Msg = { status: str, handled: int, cause: List[int], view: List[int], sentEpoch: int }
  type Store = { snap: bool, hist: List[int] }
  type State = { insts: (int, int) -> Inst, msgs: int -> Msg, owner: int -> int, epoch: int -> int,
    claims: Set[(int, int, int)], store: (int, int) -> Store, mut: str }
  var s: State

  pure val noInst: Inst = { phase: "none", epoch: 0, local: [], base: [], snap: false, shipped: 0, durable: 0,
    gate: [], batch: [], checkPhase: 0, checkOK: false, waiting: 0 }
  pure val noMsg: Msg = { status: "idle", handled: 0, cause: [], view: [], sentEpoch: 0 }
  pure val initial: State = {
    insts: tuples(NODES, ACTORS).mapBy(_ => noInst), msgs: MSGS.mapBy(_ => noMsg),
    owner: ACTORS.mapBy(_ => 0), epoch: ACTORS.mapBy(_ => 0), claims: Set(),
    store: tuples(ACTORS, EPOCHS).mapBy(k => { snap: k._2 == 0, hist: [] }), mut: "NONE" }
  action init = s' = initial
  action initMut(name: str): bool = s' = { ...initial, mut: name }
  action init_SEND_BEFORE_DURABLE = initMut("SEND_BEFORE_DURABLE")
  action init_SEND_WITHOUT_CHECK = initMut("SEND_WITHOUT_CHECK")
  action init_RESEND_UNKNOWN = initMut("RESEND_UNKNOWN")
  action init_WAIT_FOR_ANSWER = initMut("WAIT_FOR_ANSWER")

  pure def prefix(a: List[int], b: List[int]): bool =
    a.length() <= b.length() and a.indices().forall(i => a[i] == b[i])
  pure def count(l: List[int], v: int): int = l.foldl(0, (n, x) => if (x == v) n + 1 else n)
  pure def tids(l: List[Ticket]): Set[int] = l.foldl(Set(), (acc, t) => acc.union(Set(t.msg)))
  def i(n, a) = s.insts.get((n, a))
  def latest(a: int): int = EPOCHS.filter(e => s.store.get((a, e)).snap).fold(0, (b, e) => if (e > b) e else b)
  def restorable(a: int): List[int] = s.store.get((a, latest(a))).hist

  pure def failHeld(st: State, n: int, a: int): State = {
    val y = st.insts.get((n, a))
    val held = tids(y.gate.concat(y.batch))
    { ...st, insts: st.insts.set((n, a), noInst),
      msgs: MSGS.mapBy(k => if (held.contains(k)) { ...st.msgs.get(k), status: "failed" } else st.msgs.get(k)) }
  }

  action invoke(k) = all { k <= 2, s.msgs.get(k).status == "idle",
    s' = { ...s, msgs: s.msgs.setBy(k, o => { ...o, status: "inflight" }) } }
  action claim(n, a) = all { i(n, a).phase == "none", s.epoch.get(a) < MAX_EPOCH,
    val e = s.epoch.get(a) + 1
    s' = { ...s, epoch: s.epoch.set(a, e), owner: s.owner.set(a, n), claims: s.claims.union(Set((a, e, n))),
      insts: s.insts.set((n, a), { ...noInst, phase: "claimed", epoch: e }) } }
  action restore(n, a) = all { i(n, a).phase == "claimed",
    val h = restorable(a)
    s' = { ...s, insts: s.insts.setBy((n, a), y => { ...y, phase: "active", local: h, base: h, shipped: h.length(), durable: h.length() }) } }
  action snapshotLand(n, a) = all { i(n, a).phase == "active", not(i(n, a).snap),
    s' = { ...s, insts: s.insts.setBy((n, a), y => { ...y, snap: true }),
      store: s.store.set((a, i(n, a).epoch), { snap: true, hist: i(n, a).base }) } }
  action handle(n, k) = {
    val a = target(k)
    val y = i(n, a)
    val view = y.local.append(k)
    val out = follow(k)
    val early = s.mut == "SEND_BEFORE_DURABLE" and out != 0
    val waits = s.mut == "WAIT_FOR_ANSWER" and out != 0
    all { y.phase == "active", y.waiting == 0, s.msgs.get(k).status == "inflight",
      s' = { ...s,
        insts: s.insts.set((n, a), { ...y, local: view, gate: y.gate.append({ msg: k, view: view }),
          waiting: if (waits) out else 0 }),
        msgs: MSGS.mapBy(q =>
          if (q == k) { ...s.msgs.get(k), status: "held", handled: s.msgs.get(k).handled + 1, view: view }
          else if ((early or waits) and q == out) { ...s.msgs.get(q), status: "inflight", cause: view, sentEpoch: y.epoch }
          else s.msgs.get(q)) } }
  }
  action capture(n, a) = all { i(n, a).snap, i(n, a).shipped == i(n, a).durable, i(n, a).local.length() > i(n, a).shipped,
    s' = { ...s, insts: s.insts.setBy((n, a), y => { ...y, shipped: y.local.length() }) } }
  // An upload lands in its own epoch's folder, even after a newer claim.
  action uploadLand(n, a) = { val y = i(n, a)
    all { y.shipped > y.durable,
      s' = { ...s, insts: s.insts.set((n, a), { ...y, durable: y.shipped }),
        store: s.store.set((a, y.epoch), { snap: true, hist: y.local.slice(0, y.shipped) }) } } }
  pure def ready(g: List[Ticket], d: int): List[Ticket] =
    g.foldl({ out: [], open: true }, (acc, t) =>
      if (acc.open and t.view.length() <= d) { out: acc.out.append(t), open: true } else { out: acc.out, open: false }).out
  action checkStart(n, a) = { val y = i(n, a)
    val b = ready(y.gate, y.durable)
    all { y.phase == "active", y.snap, y.checkPhase == 0, b.length() > 0,
      s' = { ...s, insts: s.insts.set((n, a), { ...y, batch: b, gate: y.gate.slice(b.length(), y.gate.length()), checkPhase: 1 }) } } }
  action checkRead(n, a) = { val y = i(n, a)
    all { y.checkPhase == 1,
      s' = { ...s, insts: s.insts.set((n, a), { ...y, checkPhase: 2,
        checkOK: s.mut == "SEND_WITHOUT_CHECK" or (s.owner.get(a) == n and s.epoch.get(a) == y.epoch) }) } } }
  // Release replies and the messages their handlers sent. A sent message carries what its sender had seen.
  action checkResponse(n, a) = { val y = i(n, a)
    all { y.checkPhase == 2,
      if (y.checkOK) {
        val rel = tids(y.batch)
        val causes = y.batch.foldl(Map(), (acc, t) => if (follow(t.msg) != 0) acc.put(follow(t.msg), t.view) else acc)
        s' = { ...s, insts: s.insts.set((n, a), { ...y, batch: [], checkPhase: 0, waiting: if (y.waiting != 0 and causes.keys().contains(y.waiting)) 0 else y.waiting }),
          msgs: MSGS.mapBy(q =>
            if (rel.contains(q)) { ...s.msgs.get(q), status: "released" }
            else if (causes.keys().contains(q) and s.msgs.get(q).status == "idle") { ...s.msgs.get(q), status: "inflight", cause: causes.get(q), sentEpoch: y.epoch }
            else s.msgs.get(q)) }
      } else s' = failHeld(s, n, a) } }
  action crash(n) = s' = ACTORS.fold(s, (st, a) => failHeld(st, n, a))
  // Only in a rule removal: the sender resends after an unknown outcome.
  action resendAfterFailure(k) = all { s.mut == "RESEND_UNKNOWN", s.msgs.get(k).status == "failed",
    s' = { ...s, msgs: s.msgs.setBy(k, o => { ...o, status: "inflight" }) } }

  action step = {
    nondet n = NODES.oneOf()
    nondet a = ACTORS.oneOf()
    nondet k = MSGS.oneOf()
    any { invoke(k), claim(n, a), restore(n, a), snapshotLand(n, a), handle(n, k), capture(n, a), uploadLand(n, a),
      checkStart(n, a), checkRead(n, a), checkResponse(n, a), crash(n), resendAfterFailure(k) }
  }
  action simStep = {
    nondet c = 0.to(14).oneOf()
    nondet n = NODES.oneOf()
    nondet a = ACTORS.oneOf()
    nondet k = MSGS.oneOf()
    if (c == 0) step else any { invoke(k), restore(n, a), snapshotLand(n, a), handle(n, k), capture(n, a), uploadLand(n, a),
      checkStart(n, a), checkRead(n, a), checkResponse(n, a), resendAfterFailure(k),
      all { ACTORS.forall(b => s.epoch.get(b) == 0), claim(n, a) } , all { i(n,a).phase == "none", NODES.forall(p => i(p, a).phase == "none"), claim(n, a) } }
  }

  // ---- Properties ----
  // G2 across actors: a message another actor received never shows a change a crash could undo.
  val sentChangesSurvive = MSGS.forall(k => source(k) == 0 or s.msgs.get(k).status == "idle"
    or prefix(s.msgs.get(k).cause, restorable(source(k))))
  // Messaging G2: each message is handled at most once, by any node, in any epoch.
  val atMostOnce = MSGS.forall(k => s.msgs.get(k).handled <= 1)
  // G2 for replies, with the same meaning as the ownership model's durable replies.
  val repliesSurvive = MSGS.forall(k => s.msgs.get(k).status != "released" or prefix(s.msgs.get(k).view, restorable(target(k))))
  val uniqueEpochOwner = s.claims.forall(p => s.claims.forall(q => (p._1 == q._1 and p._2 == q._2) implies p._3 == q._3))
  // G6: no two live handlers wait on each other's actors.
  val noWaitCycle = not(NODES.exists(p => NODES.exists(q =>
    i(p, 1).waiting != 0 and i(q, 2).waiting != 0 and i(p, 1).phase == "active" and i(q, 2).phase == "active")))
  val safety = sentChangesSurvive and atMostOnce and repliesSurvive and uniqueEpochOwner and noWaitCycle

  val witnessDelivered = not(MSGS.exists(k => source(k) != 0 and s.msgs.get(k).handled > 0))
  // A newer claim on the sender after its message left, which proves the order.
  val witnessTakeoverAfterSend = not(MSGS.exists(k => source(k) != 0 and s.msgs.get(k).status != "idle"
    and s.epoch.get(source(k)) > s.msgs.get(k).sentEpoch))
  val witnessBothReceived = not(s.msgs.get(3).handled > 0 and s.msgs.get(4).handled > 0)
}
