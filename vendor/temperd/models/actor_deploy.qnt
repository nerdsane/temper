// Model 2 of the actor API: a cluster moving between two releases, in either direction.
//
// The question is decision 7's option (a) and decision 6's two refusals. A release is also the state
// version it runs, so release 1 is old and release 2 is new. Actor 1 exists in both releases, and actor
// 2 only in the new one. The new release writes a field the old one does not know, and a write by an
// old node erases that field.
//
// What the first draft had as one step is split here, because that hid every race:
//   a lookup reads the record, and the sender knows the version only from that read
//   a claim decides on a read and writes conditionally on it, and can lose to another writer
//   a give-up decides on a read and writes conditionally on it
//   a handler commits on its node, and its upload is a later step that an old owner's epoch can fail
//   a crash leaves the lease live until it runs out, so a dead node can be named or picked
//
// The rules under test:
//   every write of the record keeps its version, and a claim writes the higher of the two
//   a node below the record's version, or with no such type, refuses before it claims
//   a refusing node that the record names gives the record up
//   a sender below the version that the record does not name skips its own node
//   a sender rereads the record before picking after a cached route or a Moved answer
//   the picker keeps nodes whose lease shows the version and the type, and skips every node that refused
//   a node that stays the owner refuses a missing message with WrongRelease, and the sender waits
//   any other refusal for something it cannot run is CannotRun, and the sender goes to the picker
//   a timer with an unknown payload is set again, and a refused wake keeps its entry
//
// `s.mut` is fixed at the start. "NONE" is the rules, and any other value removes one named rule.
// "OPTION_E" is decision 7's option (e), which raises the version at the first upload and not at a claim.
module actor_deploy {
  pure val NODES = Set(1, 2, 3)
  // The node numbers with `.accept_newer_state()`, which only matters under OVERRIDE.
  pure val OVERRIDE_NODES = Set(1)
  pure val ACTORS = Set(1, 2)
  pure val MSGS = Set(1, 2, 3)
  // The message for actor 2, when actor 2 is in the model.
  pure val TYPE_MSG = 3
  pure val OLDR = 1
  pure val NEWR = 2
  pure val REFUSAL_LIMIT = 3
  pure val WAIT_LIMIT = 2
  // Crashes, pauses, planned restarts and full nodes, together.
  pure val CHANGE_LIMIT = 6
  // Sends per message. 0 means no limit and no counter, for the temporal properties.
  pure val SEND_LIMIT = 3
  pure val TIMERS = true
  pure val ROUTE_CACHE = true
  pure val FULLNESS = true
  pure val PAUSES = true
  pure val TIMER_RETRIES = 1
  // Whether the new release raises `state_version`. An author who adds a message, a timer payload or a type and no
  // field need not raise it, and the old release can then still claim an actor the new one has run.
  pure val RAISED = true
  // Whether any message is sent, for runs where a wake alone claims the actor.
  pure val SENDS_ON = true

  // rev is the object's version in the bucket, which an etag stands for. It stays 0 while no record exists.
  type Record = { holder: int, version: int, rev: int }
  // shown is what the senders' one copy of the leases says about this node: its release, or 0 if the copy
  // has no entry for it. act maps an actor to the rev of this node's claim, and 0 means it does not hold it.
  type Node = { up: bool, live: bool, release: int, full: bool, shown: int, shownFull: bool,
    act: int -> int, dirty: Set[int] }
  // st: idle, route, go, claim, giveup, load, place, room, backoff, ran, ended, lost.
  // known is the version from this send's last read of the record, and -1 means none since a cached route
  // or a Moved answer. refused are nodes that refused for a reason other than room.
  type Msg = { st: str, sender: int, target: int, newMsg: bool, budget: bool, known: int,
    refusals: int, moves: int, waits: int, refused: Set[int], roomRefused: Set[int], last: int, mayWait: bool,
    readRev: int, readVersion: int, why: str, sends: int, sawHolder: int,
    everRan: bool, ranAfter: bool, stale: bool, wrongSeen: bool, repeated: bool, startedThenRefused: bool, hops: bool }
  type Timer = { exists: bool, newPayload: bool, retries: int, ran: bool, postponed: bool }
  type Wake = { going: bool, target: int }
  type State = {
    rec: int -> Record, nodes: int -> Node, msgs: int -> Msg,
    newField: int -> bool, highest: int -> int,
    timers: int -> Timer, entry: int -> bool, wakes: int -> Wake, scanner: int,
    changes: int, faults: bool,
    // What the properties read.
    erased: bool, belowVersionCommit: bool, ranUnknown: bool, ranRefused: bool, timerLost: bool, wakeLost: bool,
    endedStuck: bool, endedCapable: bool, endedOwner: bool, skipCost: bool, repeatCost: bool,
    // What the witnesses read.
    gaveUp: bool, waited: bool, budgetEnded: bool, rollbackEnded: bool, staleRefused: bool, newMsgAtLimit: bool,
    movesAtLimit: bool, oldReachedNew: bool, claimLost: bool, giveUpLost: bool, zombieFile: bool, zombieRan: bool,
    roomWaited: bool, wakeRefused: bool, wakeRanLater: bool, onlyNewDownEnded: bool, oldClaimedAfterRead: bool,
    mut: str
  }
  var s: State

  pure val freshAct = ACTORS.mapBy(_ => 0)
  pure val freshNode: Node = { up: true, live: true, release: OLDR, full: false, shown: OLDR, shownFull: false,
    act: freshAct, dirty: Set() }
  pure val noMsg: Msg = { st: "idle", sender: 0, target: 0, newMsg: false, budget: false, known: -1,
    refusals: 0, moves: 0, waits: 0, refused: Set(), roomRefused: Set(), last: 0, mayWait: false,
    readRev: 0, readVersion: 0, why: "", sends: 0, sawHolder: 0,
    everRan: false, ranAfter: false, stale: false, wrongSeen: false, repeated: false, startedThenRefused: false, hops: false }
  // Actor 1 already exists, saved by the old release and handed off. Actor 2 has no record yet.
  pure val firstRecord = ACTORS.mapBy(a => if (a == 1) { holder: 0, version: OLDR, rev: 1 } else { holder: 0, version: 0, rev: 0 })
  pure val initial: State = {
    rec: firstRecord, nodes: NODES.mapBy(_ => freshNode), msgs: MSGS.mapBy(_ => noMsg),
    newField: ACTORS.mapBy(_ => false), highest: ACTORS.mapBy(a => if (a == 1) OLDR else 0),
    timers: ACTORS.mapBy(a => { exists: TIMERS and a == 1, newPayload: false, retries: TIMER_RETRIES, ran: false, postponed: false }),
    entry: ACTORS.mapBy(a => TIMERS and a == 1), wakes: ACTORS.mapBy(_ => { going: false, target: 0 }), scanner: 0,
    changes: 0, faults: true,
    erased: false, belowVersionCommit: false, ranUnknown: false, ranRefused: false, timerLost: false, wakeLost: false,
    endedStuck: false, endedCapable: false, endedOwner: false, skipCost: false, repeatCost: false,
    gaveUp: false, waited: false, budgetEnded: false, rollbackEnded: false, staleRefused: false, newMsgAtLimit: false,
    movesAtLimit: false, oldReachedNew: false, claimLost: false, giveUpLost: false, zombieFile: false, zombieRan: false,
    roomWaited: false, wakeRefused: false, wakeRanLater: false, onlyNewDownEnded: false, oldClaimedAfterRead: false,
    mut: "NONE"
  }
  action init = s' = initial
  action init_NO_VERSION_CHECK = s' = { ...initial, mut: "NO_VERSION_CHECK" }
  action init_HANDOFF_DROPS_VERSION = s' = { ...initial, mut: "HANDOFF_DROPS_VERSION" }
  action init_GIVEUP_DROPS_VERSION = s' = { ...initial, mut: "GIVEUP_DROPS_VERSION" }
  action init_CLAIM_DOES_NOT_RAISE = s' = { ...initial, mut: "CLAIM_DOES_NOT_RAISE" }
  action init_OVERRIDE = s' = { ...initial, mut: "OVERRIDE" }
  action init_CLAIM_NO_CONDITION = s' = { ...initial, mut: "CLAIM_NO_CONDITION" }
  action init_GIVEUP_NO_CONDITION = s' = { ...initial, mut: "GIVEUP_NO_CONDITION" }
  action init_LATE_FILE_COUNTS = s' = { ...initial, mut: "LATE_FILE_COUNTS" }
  action init_KEEP_RECORD_AFTER_REFUSAL = s' = { ...initial, mut: "KEEP_RECORD_AFTER_REFUSAL" }
  action init_SKIP_EVEN_IF_NAMED = s' = { ...initial, mut: "SKIP_EVEN_IF_NAMED" }
  action init_PICK_IGNORES_VERSION = s' = { ...initial, mut: "PICK_IGNORES_VERSION" }
  action init_ONE_REASON_WAIT = s' = { ...initial, mut: "ONE_REASON_WAIT" }
  action init_ONE_REASON_PLACE = s' = { ...initial, mut: "ONE_REASON_PLACE" }
  action init_SENDER_TRIES_OWN_NODE = s' = { ...initial, mut: "SENDER_TRIES_OWN_NODE" }
  action init_PICK_LAST_ONLY = s' = { ...initial, mut: "PICK_LAST_ONLY" }
  action init_PICK_WITHOUT_VERSION = s' = { ...initial, mut: "PICK_WITHOUT_VERSION" }
  action init_CLAIM_UNKNOWN_TYPE = s' = { ...initial, mut: "CLAIM_UNKNOWN_TYPE" }
  action init_DISPATCH_UNKNOWN_MESSAGE = s' = { ...initial, mut: "DISPATCH_UNKNOWN_MESSAGE" }
  action init_REFUSE_AFTER_START = s' = { ...initial, mut: "REFUSE_AFTER_START" }
  action init_TIMER_SPENDS_RETRY = s' = { ...initial, mut: "TIMER_SPENDS_RETRY" }
  action init_DELETE_REFUSED_WAKE = s' = { ...initial, mut: "DELETE_REFUSED_WAKE" }
  action init_WAKE_NO_OTHER_NODE = s' = { ...initial, mut: "WAKE_NO_OTHER_NODE" }
  action init_PICK_NEVER_ABOVE_SENDER = s' = { ...initial, mut: "PICK_NEVER_ABOVE_SENDER" }
  action init_REFUSE_ALL_CLAIMS = s' = { ...initial, mut: "REFUSE_ALL_CLAIMS" }
  action init_COPY_NEVER_REFRESHED = s' = { ...initial, mut: "COPY_NEVER_REFRESHED" }
  action init_OPTION_E = s' = { ...initial, mut: "OPTION_E" }
  action init_E_UPLOAD_FIRST = s' = { ...initial, mut: "E_UPLOAD_FIRST" }

  // ---- What a node can do ----
  // Option (e), and option (e) with its ordering removed: a file may land before the version is raised.
  pure def optionE(st: State): bool = st.mut == "OPTION_E" or st.mut == "E_UPLOAD_FIRST"
  pure def setMsg(st: State, m: int, y: Msg): State = { ...st, msgs: st.msgs.set(m, y) }
  pure def setNode(st: State, n: int, x: Node): State = { ...st, nodes: st.nodes.set(n, x) }
  pure def setRec(st: State, a: int, r: Record): State = { ...st, rec: st.rec.set(a, r) }
  pure def bigger(x: int, y: int): int = if (x > y) x else y
  pure def actorOf(m: int): int = if (m == TYPE_MSG and ACTORS.contains(2)) 2 else 1
  pure def typeKnown(release: int, a: int): bool = a == 1 or release == NEWR
  // The state version a release runs.
  pure def ver(release: int): int = if (RAISED) release else if (release == 0) 0 else OLDR
  pure def overrides(st: State, n: int): bool = st.mut == "OVERRIDE" and OVERRIDE_NODES.contains(n)
  // Below the version in the record, as a node's claim check reads it.
  pure def versionOk(st: State, n: int, version: int): bool =
    ver(st.nodes.get(n).release) >= version or overrides(st, n) or st.mut == "NO_VERSION_CHECK"
  pure def claimOk(st: State, n: int, a: int, version: int): bool =
    st.mut != "REFUSE_ALL_CLAIMS"
    and (typeKnown(st.nodes.get(n).release, a) or st.mut == "CLAIM_UNKNOWN_TYPE")
    and versionOk(st, n, version)
  pure def knowsMessage(st: State, n: int, y: Msg): bool = not(y.newMsg) or st.nodes.get(n).release == NEWR
  // A lease counts until it runs out, whether or not its node is running.
  pure def leaseLive(st: State, n: int): bool = n != 0 and st.nodes.get(n).live
  // The truth about who could run this actor now, which no real node can read in one step.
  pure def capableNow(st: State, n: int, a: int): bool = {
    val x = st.nodes.get(n)
    x.up and x.live and typeKnown(x.release, a) and ver(x.release) >= st.rec.get(a).version
  }
  pure def anyCapable(st: State, a: int): bool = NODES.exists(n => capableNow(st, n, a))
  pure def holderCannotRun(st: State, a: int): bool = {
    val h = st.rec.get(a).holder
    h != 0 and st.nodes.get(h).up and st.nodes.get(h).live and not(capableNow(st, h, a)) and not(overrides(st, h))
  }
  // A capable node this send has not used up, which its copy of the leases shows with room.
  pure def capableVisible(st: State, y: Msg, a: int): bool = NODES.exists(n => {
    val x = st.nodes.get(n)
    capableNow(st, n, a) and ver(x.shown) >= st.rec.get(a).version and typeKnown(x.shown, a) and not(x.full) and not(x.shownFull)
      and not(y.refused.contains(n)) and not(y.roomRefused.contains(n))
  })

  // ---- How a send ends, with what the properties read taken as it ends ----
  pure def endSend(st: State, m: int, y: Msg, how: str): State = {
    val a = actorOf(m)
    val r = st.rec.get(a)
    val free = r.holder == 0 or not(leaseLive(st, r.holder))
    val atLimit = how == "limit"
    val visible = capableVisible(st, y, a)
    val plain = not(y.newMsg) and y.moves == 0
    val st1 = setMsg(st, m, { ...y, st: "ended" })
    { ...st1,
      // A send ends knowing the record names a live node that cannot run the actor, while one can. A send that
      // read the actor as free, because that lease had run out, has not seen the node come back and has not had its chance to clear it.
      endedStuck: st.endedStuck or ((atLimit or how == "none") and y.sawHolder == r.holder and holderCannotRun(st, a) and anyCapable(st, a)),
      // A send for a free actor ends with a capable node it can see. New messages, Moved answers, stale copies and nodes that refused for lack of room, whose room can free up later, are the stated limits.
      endedCapable: st.endedCapable or (how != "open" and how != "room" and free and visible and plain and not(y.stale) and y.roomRefused.size() == 0),
      // A send with a budget, refused by a live owner lacking its message, ended before it spent the budget.
      endedOwner: st.endedOwner or (y.budget and y.wrongSeen and y.waits < WAIT_LIMIT and r.holder == y.target
        and leaseLive(st, r.holder) and st.nodes.get(r.holder).up and not(knowsMessage(st, r.holder, y))),
      skipCost: st.skipCost or (atLimit and free and visible and plain and y.refused.contains(y.sender) and ver(st.nodes.get(y.sender).release) < r.version),
      repeatCost: st.repeatCost or (atLimit and free and visible and plain and y.repeated),
      budgetEnded: st.budgetEnded or how == "budget",
      rollbackEnded: st.rollbackEnded or (NODES.forall(n => st.nodes.get(n).release == OLDR) and r.version == NEWR),
      newMsgAtLimit: st.newMsgAtLimit or (atLimit and free and visible and y.newMsg),
      movesAtLimit: st.movesAtLimit or (atLimit and y.moves > 0),
      onlyNewDownEnded: st.onlyNewDownEnded or (how == "none" and r.version == NEWR
        and NODES.exists(n => st.nodes.get(n).release == NEWR) and not(anyCapable(st, a))) }
  }
  // A refusal that waits, or ends a send that has no budget.
  pure def waitArm(st: State, m: int, y: Msg): State =
    if (not(y.budget)) endSend(st, m, y, "wait")
    else if (y.waits + 1 >= WAIT_LIMIT) endSend({ ...st, waited: true }, m, { ...y, waits: y.waits + 1 }, "budget")
    else setMsg({ ...st, waited: true }, m, { ...y, st: "backoff", waits: y.waits + 1 })
  // A refusal that goes to the picker, up to the limit of three.
  pure def noteStale(st: State, y: Msg, t: int, a: int): (bool, bool) = {
    val x = st.nodes.get(t)
    val r = st.rec.get(a)
    val isStale = ver(x.shown) >= r.version and typeKnown(x.shown, a) and not(capableNow(st, t, a))
    (y.stale or isStale, st.staleRefused or isStale)
  }
  pure def refuseCannot(st: State, m: int, y: Msg, t: int): State = {
    val a = actorOf(m)
    if (st.mut == "ONE_REASON_WAIT") waitArm(st, m, { ...y, refused: y.refused.union(Set(t)) })
    else {
      val n = y.refusals + 1
      val z = { ...y, refusals: n, refused: y.refused.union(Set(t)), last: t, repeated: y.repeated or y.refused.contains(t),
        stale: noteStale(st, y, t, a)._1 }
      val st1 = { ...st, staleRefused: noteStale(st, y, t, a)._2 }
      if (n >= REFUSAL_LIMIT) endSend(st1, m, z, "limit") else setMsg(st1, m, { ...z, st: "place" })
    }
  }
  pure def refuseRoom(st: State, m: int, y: Msg, t: int): State = {
    val n = y.refusals + 1
    val z = { ...y, refusals: n, roomRefused: y.roomRefused.union(Set(t)), last: t }
    if (n >= REFUSAL_LIMIT) endSend(st, m, z, "limit")
    else if (y.mayWait) endSend(st, m, z, "room")
    else setMsg(st, m, { ...z, st: "place" })
  }
  pure def wrongRelease(st: State, m: int, y: Msg, t: int): State = {
    val z = { ...y, wrongSeen: true, startedThenRefused: y.startedThenRefused or st.mut == "REFUSE_AFTER_START" }
    val st1 = { ...st, ranRefused: st.ranRefused or st.mut == "REFUSE_AFTER_START" }
    if (st.mut == "ONE_REASON_PLACE") refuseCannot(st1, m, z, t) else waitArm(st1, m, z)
  }

  // ---- The sender ----
  action startSend(m: int, n: int, newMsg: bool, budget: bool): bool = {
    val y = s.msgs.get(m)
    val a = actorOf(m)
    val x = s.nodes.get(n)
    all {
      SENDS_ON,
      y.st == "idle" or (SEND_LIMIT > 0 and Set("ran", "ended", "lost").contains(y.st)),
      x.up,
      SEND_LIMIT == 0 or y.sends < SEND_LIMIT,
      // Sending to a type this node did not register is an error at the send, and a new message needs a new sender.
      typeKnown(x.release, a),
      not(newMsg) or x.release == NEWR,
      s' = setMsg(s, m, { ...noMsg, st: "route", sender: n, newMsg: newMsg, budget: budget,
        sends: if (SEND_LIMIT == 0) 0 else y.sends + 1, everRan: y.everRan, ranAfter: y.ranAfter }),
    }
  }
  // A sender that keeps retrying, for the temporal properties, on its own node while that runs. It keeps sending after a
  // success too, because a record that names a node nobody sends to is never cleared.
  action retry(m: int, n: int): bool = {
    val y = s.msgs.get(m)
    val a = actorOf(m)
    val x = s.nodes.get(n)
    all {
      SEND_LIMIT == 0,
      Set("ended", "lost", "ran").contains(y.st),
      x.up,
      y.sender == n or not(s.nodes.get(y.sender).up),
      typeKnown(x.release, a),
      s' = setMsg(s, m, { ...noMsg, st: "route", sender: n, newMsg: y.newMsg and x.release == NEWR, budget: y.budget, everRan: y.everRan, ranAfter: y.ranAfter }),
    }
  }
  action lookup(m: int): bool = {
    val y = s.msgs.get(m)
    val a = actorOf(m)
    val r = s.rec.get(a)
    val named = r.holder == y.sender
    val canHere = typeKnown(s.nodes.get(y.sender).release, a) and versionOk(s, y.sender, r.version)
    val seen = { ...y, sawHolder: if (leaseLive(s, r.holder)) r.holder else 0, known: r.version }
    all {
      y.st == "route",
      if (r.holder != 0 and not(named) and leaseLive(s, r.holder))
        s' = setMsg(s, m, { ...seen, st: "go", target: r.holder })
      else if (y.refused.contains(y.sender) or y.roomRefused.contains(y.sender))
        s' = setMsg(s, m, { ...seen, st: "place" })
      // Below the version and not named, so the sender does not try itself.
      else if (not(canHere) and s.mut != "SENDER_TRIES_OWN_NODE" and (not(named) or s.mut == "SKIP_EVEN_IF_NAMED"))
        s' = setMsg(s, m, { ...seen, st: "place" })
      else
        s' = setMsg(s, m, { ...seen, st: "go", target: y.sender }),
    }
  }
  // A route kept from an earlier send, which may be out of date. The sender has read nothing.
  action useRoute(m: int, t: int): bool = {
    val y = s.msgs.get(m)
    all { ROUTE_CACHE, y.st == "route", y.refusals == 0, y.waits == 0, y.known == -1,
      s' = setMsg(s, m, { ...y, st: "go", target: t }) }
  }
  action backoffEnd(m: int): bool = all { s.msgs.get(m).st == "backoff", s' = setMsg(s, m, { ...s.msgs.get(m), st: "route" }) }

  // ---- The picker ----
  // Reading the record before picking, because a cached route or a Moved answer read nothing.
  action reread(m: int): bool = {
    val y = s.msgs.get(m)
    all { y.st == "place", y.known == -1, s.mut != "PICK_WITHOUT_VERSION",
      s' = setMsg(s, m, { ...y, known: s.rec.get(actorOf(m)).version }) }
  }
  // Nodes this send's copy of the leases says could run the actor, and it has not been refused by.
  pure def canPick(st: State, y: Msg, a: int, n: int): bool = {
    val x = st.nodes.get(n)
    val sender = st.nodes.get(y.sender)
    val shownOk = st.mut == "PICK_IGNORES_VERSION" or (ver(x.shown) >= y.known and typeKnown(x.shown, a))
    val skipped = if (st.mut == "PICK_LAST_ONLY") y.last == n else y.refused.contains(n)
    val ownSkipped = n == y.sender and ver(sender.release) < y.known and st.mut != "SENDER_TRIES_OWN_NODE"
    x.shown > 0 and shownOk and not(skipped) and not(ownSkipped)
      and not(st.mut == "PICK_NEVER_ABOVE_SENDER" and x.shown > sender.release)
  }
  pure def capableSet(st: State, y: Msg, a: int): Set[int] = NODES.filter(n => canPick(st, y, a, n))
  pure def roomSet(st: State, y: Msg, a: int): Set[int] =
    capableSet(st, y, a).filter(n => not(st.nodes.get(n).shownFull) and not(y.roomRefused.contains(n)))
  action pick(m: int, p: int): bool = {
    val y = s.msgs.get(m)
    val a = actorOf(m)
    val room = roomSet(s, y, a)
    all {
      y.st == "place",
      y.known != -1 or s.mut == "PICK_WITHOUT_VERSION",
      if (room.size() > 0) all { room.contains(p), s' = setMsg(s, m, { ...y, st: "go", target: p, hops: true }) }
      // Capable nodes exist, and none shows room or all have refused for lack of room. The message may wait on one.
      else all { capableSet(s, y, a).contains(p), s' = setMsg(s, m, { ...y, st: "go", target: p, mayWait: true, hops: true }) },
    }
  }
  // No node can run it, as far as this copy shows. A send with a budget waits and reads again.
  action pickNone(m: int): bool = {
    val y = s.msgs.get(m)
    val a = actorOf(m)
    all {
      y.st == "place",
      y.known != -1 or s.mut == "PICK_WITHOUT_VERSION",
      capableSet(s, y, a).size() == 0,
      if (y.budget and y.waits + 1 < WAIT_LIMIT) s' = setMsg({ ...s, waited: true }, m, { ...y, st: "backoff", waits: y.waits + 1 })
      else s' = endSend(s, m, { ...y, waits: y.waits + 1 }, "none"),
    }
  }

  // ---- The receiving node ----
  action arrive(m: int): bool = {
    val y = s.msgs.get(m)
    val t = y.target
    val a = actorOf(m)
    val r = s.rec.get(a)
    val x = s.nodes.get(t)
    val knows = knowsMessage(s, t, y)
    val named = r.holder == t
    all {
      y.st == "go",
      if (not(x.up))
        // The connection cannot open. A send with no budget may end here, which is a stated limit.
        waitOrLost(m, y)
      else if (x.act.get(a) > 0)
        if (knows or s.mut == "DISPATCH_UNKNOWN_MESSAGE") s' = setMsg(s, m, { ...y, st: "load" })
        else s' = wrongRelease(s, m, y, t)
      else if (r.holder != 0 and not(named) and leaseLive(s, r.holder)) {
        // Moved. It counts toward the limit, and it reads nothing for this sender.
        val n = y.refusals + 1
        val z = { ...y, refusals: n, moves: y.moves + 1, known: -1, sawHolder: r.holder }
        if (n >= REFUSAL_LIMIT) s' = endSend(s, m, z, "limit")
        else if (r.holder == y.sender) s' = setMsg(s, m, { ...z, st: "route" })
        else s' = setMsg(s, m, { ...z, st: "go", target: r.holder })
      }
      else if (not(claimOk(s, t, a, r.version)))
        if (named and s.mut != "KEEP_RECORD_AFTER_REFUSAL")
          s' = setMsg(s, m, { ...y, st: "giveup", readRev: r.rev, readVersion: r.version, why: "cannot" })
        else s' = refuseCannot(s, m, y, t)
      else if (not(knows) and s.mut != "DISPATCH_UNKNOWN_MESSAGE")
        if (named) s' = wrongRelease(s, m, y, t) else s' = refuseCannot(s, m, y, t)
      else if (x.full and y.mayWait) s' = setMsg({ ...s, roomWaited: true }, m, { ...y, st: "room" })
      else if (x.full)
        if (named) s' = setMsg(s, m, { ...y, st: "giveup", readRev: r.rev, readVersion: r.version, why: "room" })
        else s' = refuseRoom(s, m, y, t)
      else s' = setMsg(s, m, { ...y, st: "claim", readRev: r.rev, readVersion: r.version }),
    }
  }
  action waitOrLost(m: int, y: Msg): bool =
    if (y.budget and y.waits + 1 < WAIT_LIMIT) s' = setMsg(s, m, { ...y, st: "backoff", waits: y.waits + 1 })
    else s' = endSend(s, m, { ...y, waits: y.waits + 1 }, "open")

  // The write of a claim, conditional on the read that decided it. A conflict goes back to the record.
  action claimWrite(m: int): bool = {
    val y = s.msgs.get(m)
    val t = y.target
    val a = actorOf(m)
    val r = s.rec.get(a)
    val x = s.nodes.get(t)
    val raised = if (s.mut == "CLAIM_DOES_NOT_RAISE" or optionE(s)) y.readVersion else bigger(y.readVersion, ver(x.release))
    all {
      y.st == "claim",
      x.up,
      if (r.rev == y.readRev or s.mut == "CLAIM_NO_CONDITION") {
        val rev = r.rev + 1
        val st1 = setRec(s, a, { holder: t, version: raised, rev: rev })
        val st2 = setNode(st1, t, { ...x, act: x.act.set(a, rev) })
        s' = setMsg({ ...st2, highest: st2.highest.set(a, bigger(st2.highest.get(a), raised)),
          oldClaimedAfterRead: st2.oldClaimedAfterRead or (r.rev != y.readRev) }, m, { ...y, st: "load" })
      }
      else s' = setMsg({ ...s, claimLost: true }, m, { ...y, st: "go" }),
    }
  }
  // The write of a give-up, conditional on its read, with the version from that same read.
  action giveUpWrite(m: int): bool = {
    val y = s.msgs.get(m)
    val t = y.target
    val a = actorOf(m)
    val r = s.rec.get(a)
    val x = s.nodes.get(t)
    all {
      y.st == "giveup",
      x.up,
      if (r.rev == y.readRev or s.mut == "GIVEUP_NO_CONDITION") {
        val kept = if (s.mut == "GIVEUP_DROPS_VERSION") OLDR else y.readVersion
        val st1 = { ...setRec(s, a, { holder: 0, version: kept, rev: r.rev + 1 }), gaveUp: true }
        s' = if (y.why == "room") refuseRoom(st1, m, y, t) else refuseCannot(st1, m, y, t)
      }
      else s' = setMsg({ ...s, giveUpLost: true }, m, { ...y, st: "go" }),
    }
  }
  // The handler runs on the node that claimed. This may be a node that has lost the actor and not noticed.
  action handler(m: int, writes: bool): bool = {
    val y = s.msgs.get(m)
    val t = y.target
    val a = actorOf(m)
    val x = s.nodes.get(t)
    all {
      y.st == "load",
      x.up,
      x.act.get(a) > 0,
      val st1 = setMsg(s, m, { ...y, st: "ran", everRan: true, ranAfter: y.ranAfter or not(s.faults) })
      s' = { ...setNode(st1, t, { ...x, dirty: if (writes) x.dirty.union(Set(a)) else x.dirty }),
        ranUnknown: s.ranUnknown or not(knowsMessage(s, t, y)) or not(typeKnown(x.release, a)),
        oldReachedNew: s.oldReachedNew or (s.nodes.get(y.sender).release == OLDR and x.release == NEWR and y.sender != t),
        zombieRan: s.zombieRan or x.act.get(a) != s.rec.get(a).rev },
    }
  }
  action roomFreed(m: int): bool = {
    val y = s.msgs.get(m)
    all { y.st == "room", not(s.nodes.get(y.target).full), s' = setMsg(s, m, { ...y, st: "go" }) }
  }
  action roomOut(m: int): bool = {
    val y = s.msgs.get(m)
    all { y.st == "room", s' = refuseRoom(s, m, y, y.target) }
  }

  // ---- Saving ----
  // Option (e): before its first file, a node on a newer release raises the record's version, conditional on still holding it.
  action raiseVersion(n: int, a: int): bool = {
    val x = s.nodes.get(n)
    val r = s.rec.get(a)
    all {
      optionE(s), x.up, x.dirty.contains(a), x.act.get(a) == r.rev, ver(x.release) > r.version,
      val r1 = { ...r, version: ver(x.release), rev: r.rev + 1 }
      val st1 = setNode(setRec(s, a, r1), n, { ...x, act: x.act.set(a, r1.rev) })
      s' = { ...st1, highest: st1.highest.set(a, bigger(st1.highest.get(a), r1.version)) },
    }
  }
  // A commit's file reaches the bucket. A file under an old epoch does not count, and its node learns it has lost the actor.
  action upload(n: int, a: int): bool = {
    val x = s.nodes.get(n)
    val r = s.rec.get(a)
    val counts = x.act.get(a) == r.rev or s.mut == "LATE_FILE_COUNTS"
    all {
      x.up,
      x.dirty.contains(a),
      // Under option (e) a holder's file waits for the raise.
      s.mut != "OPTION_E" or x.act.get(a) != r.rev or ver(x.release) <= r.version,
      if (counts) {
        val x1 = { ...x, dirty: x.dirty.exclude(Set(a)) }
        val st1 = setNode(s, n, x1)
        s' = { ...st1, newField: st1.newField.set(a, RAISED and x.release == NEWR),
          erased: s.erased or (x.release == OLDR and s.newField.get(a)),
          belowVersionCommit: s.belowVersionCommit or (s.mut != "E_UPLOAD_FIRST" and ver(x.release) < r.version),
          zombieFile: s.zombieFile or x.act.get(a) != r.rev }
      }
      else s' = { ...setNode(s, n, { ...x, dirty: x.dirty.exclude(Set(a)), act: x.act.set(a, 0) }), zombieFile: true },
    }
  }

  // ---- Faults ----
  // Messages this node was working on end, and those it sent are lost with their waiter.
  pure def dropWork(st: State, n: int): State = { ...st, msgs: MSGS.mapBy(m => {
    val y = st.msgs.get(m)
    if (Set("idle", "ran", "ended", "lost").contains(y.st)) y
    else if (y.sender == n) { ...y, st: "lost" }
    else if (y.target == n and Set("claim", "giveup", "load", "room").contains(y.st)) { ...y, st: "lost" }
    else y }) }
  // A node restarts on either release, handing off what it holds, with its last changes uploaded.
  action restartPlanned(n: int, release: int): bool = {
    val x = s.nodes.get(n)
    val held = ACTORS.filter(a => x.act.get(a) > 0 and x.act.get(a) == s.rec.get(a).rev)
    all {
      s.faults,
      x.up,
      s.changes < CHANGE_LIMIT,
      // Under option (e) a handoff's final file is a file like any other, so it waits for the raise too.
      s.mut != "OPTION_E" or held.forall(a => not(x.dirty.contains(a)) or ver(x.release) <= s.rec.get(a).version),
      val st1 = dropWork(s, n)
      val st2 = { ...st1,
        newField: ACTORS.mapBy(a => if (held.contains(a) and x.dirty.contains(a)) RAISED and x.release == NEWR else st1.newField.get(a)),
        erased: st1.erased or ACTORS.exists(a => held.contains(a) and x.dirty.contains(a) and x.release == OLDR and st1.newField.get(a)),
        rec: ACTORS.mapBy(a => {
          val r = st1.rec.get(a)
          if (held.contains(a)) { holder: 0, version: if (s.mut == "HANDOFF_DROPS_VERSION") OLDR else r.version, rev: r.rev + 1 } else r }) }
      s' = setNode({ ...st2, changes: s.changes + 1 }, n, { ...freshNode, release: release, shown: x.shown, shownFull: x.shownFull }),
    }
  }
  action crash(n: int): bool = {
    val x = s.nodes.get(n)
    all {
      s.faults,
      x.up,
      s.changes < CHANGE_LIMIT,
      s' = setNode({ ...dropWork(s, n), changes: s.changes + 1 }, n, { ...x, up: false, act: freshAct, dirty: Set(), full: false }),
    }
  }
  // A dead node's lease runs out, with no help from anyone.
  action expire(n: int): bool = {
    val x = s.nodes.get(n)
    all { not(x.up), x.live, s' = setNode(s, n, { ...x, live: false }) }
  }
  // A crashed node returns on either release, and takes over its own lease at once. The record still names it.
  action restartAfterCrash(n: int, release: int): bool = {
    val x = s.nodes.get(n)
    all { s.faults, not(x.up), s' = setNode(s, n, { ...freshNode, release: release, shown: x.shown, shownFull: x.shownFull }) }
  }
  // A running node misses its renewals, so its lease runs out while it still thinks it holds its actors.
  action pause(n: int): bool = {
    val x = s.nodes.get(n)
    all { s.faults, PAUSES, x.up, x.live, s.changes < CHANGE_LIMIT,
      s' = setNode({ ...s, changes: s.changes + 1 }, n, { ...x, live: false }) }
  }
  // It notices, and stops. A supervisor restarts it later.
  action stopAfterLapse(n: int): bool = {
    val x = s.nodes.get(n)
    all { x.up, not(x.live), s' = setNode(dropWork(s, n), n, { ...x, up: false, act: freshAct, dirty: Set() }) }
  }
  action fill(n: int): bool = {
    val x = s.nodes.get(n)
    all { s.faults, FULLNESS, x.up, not(x.full), s.changes < CHANGE_LIMIT,
      s' = setNode({ ...s, changes: s.changes + 1 }, n, { ...x, full: true }) }
  }
  action roomFrees(n: int): bool = {
    val x = s.nodes.get(n)
    all { x.full, s' = setNode(s, n, { ...x, full: false }) }
  }
  // The senders' copy of the leases catches up. The real copy is at most a second old.
  action refreshLeases = all {
    s.mut != "COPY_NEVER_REFRESHED",
    NODES.exists(n => { val x = s.nodes.get(n) x.shown != x.release or x.shownFull != x.full }),
    s' = { ...s, nodes: NODES.mapBy(n => { val x = s.nodes.get(n) { ...x, shown: x.release, shownFull: x.full } }) },
  }
  action stopFaults = all { s.faults, s' = { ...s, faults: false } }

  // ---- Timers and wakes ----
  // A new node's handler sets a timer with a payload the old release does not know.
  action setNewTimer(n: int, a: int): bool = {
    val x = s.nodes.get(n)
    val y = s.timers.get(a)
    all { TIMERS, x.up, x.release == NEWR, x.act.get(a) > 0, x.act.get(a) == s.rec.get(a).rev, not(y.newPayload),
      not(y.ran),
      s' = { ...setNode(s, n, { ...x, dirty: x.dirty.union(Set(a)) }),
        timers: s.timers.set(a, { ...y, exists: true, newPayload: true }), entry: s.entry.set(a, true) } }
  }
  action elect(n: int): bool = all { TIMERS, s.nodes.get(n).up, if (s.scanner == 0) true else not(s.nodes.get(s.scanner).up),
    s' = { ...s, scanner: n } }
  // The elected scanner finds a due entry, and sends a wake to the named owner or loads the actor itself.
  action scan(a: int): bool = {
    val r = s.rec.get(a)
    all { TIMERS, s.scanner != 0, s.nodes.get(s.scanner).up, s.entry.get(a), not(s.wakes.get(a).going),
      s' = { ...s, wakes: s.wakes.set(a, { going: true, target: if (r.holder != 0 and leaseLive(s, r.holder)) r.holder else s.scanner }) } }
  }
  // `p` is where a refused wake goes next. Wake routing does not exist yet, and this is what the plan asks of it.
  action wakeArrive(a: int, p: int): bool = {
    val w = s.wakes.get(a)
    val t = w.target
    val r = s.rec.get(a)
    val x = s.nodes.get(t)
    val noWake = { going: false, target: 0 }
    val others = NODES.filter(n => {
      val o = s.nodes.get(n)
      n != t and o.shown > 0 and ver(o.shown) >= r.version and typeKnown(o.shown, a) })
    all {
      w.going,
      if (not(x.up)) s' = { ...s, wakes: s.wakes.set(a, noWake) }
      else if (x.act.get(a) > 0) s' = { ...s, wakes: s.wakes.set(a, noWake) }
      else if (r.holder != 0 and r.holder != t and leaseLive(s, r.holder))
        s' = { ...s, wakes: s.wakes.set(a, { going: true, target: r.holder }) }
      else if (claimOk(s, t, a, r.version) and not(x.full)) {
        val rev = r.rev + 1
        val raised = if (optionE(s) or s.mut == "CLAIM_DOES_NOT_RAISE") r.version else bigger(r.version, ver(x.release))
        val st1 = setNode(setRec(s, a, { holder: t, version: raised, rev: rev }), t, { ...x, act: x.act.set(a, rev) })
        s' = { ...st1, wakes: st1.wakes.set(a, noWake), highest: st1.highest.set(a, bigger(st1.highest.get(a), raised)) }
      }
      else {
        // Refused. A named node gives the record up, and the entry stays for a later scan.
        val st1 = if (r.holder == t and s.mut != "KEEP_RECORD_AFTER_REFUSAL")
            { ...setRec(s, a, { ...r, holder: 0, rev: r.rev + 1 }), gaveUp: true } else s
        val st2 = { ...st1, wakeRefused: true,
          entry: if (s.mut == "DELETE_REFUSED_WAKE") st1.entry.set(a, false) else st1.entry,
          wakeLost: st1.wakeLost or (s.mut == "DELETE_REFUSED_WAKE" and s.timers.get(a).exists) }
        if (s.mut != "WAKE_NO_OTHER_NODE" and others.size() > 0)
          all { others.contains(p), s' = { ...st2, wakes: st2.wakes.set(a, { going: true, target: p }) } }
        else s' = { ...st2, wakes: st2.wakes.set(a, noWake) }
      },
    }
  }
  // The timer runs on the owner. A payload this release does not know is set again, with its retries unspent.
  action fire(n: int, a: int): bool = {
    val x = s.nodes.get(n)
    val y = s.timers.get(a)
    val known = not(y.newPayload) or x.release == NEWR
    all {
      TIMERS, x.up, y.exists,
      x.act.get(a) > 0, x.act.get(a) == s.rec.get(a).rev,
      val st1 = setNode(s, n, { ...x, dirty: x.dirty.union(Set(a)) })
      if (known) s' = { ...st1, timers: st1.timers.set(a, { ...y, exists: false, ran: true }), entry: st1.entry.set(a, false),
          wakeRanLater: st1.wakeRanLater or st1.wakeRefused }
      else if (s.mut == "TIMER_SPENDS_RETRY") {
        if (y.retries > 0) s' = { ...st1, timers: st1.timers.set(a, { ...y, retries: y.retries - 1 }) }
        else s' = { ...st1, timers: st1.timers.set(a, { ...y, exists: false }), entry: st1.entry.set(a, false), timerLost: true }
      }
      else if (y.postponed) s' = s
      else s' = { ...st1, timers: st1.timers.set(a, { ...y, postponed: true }) },
    }
  }

  action stutter = s' = s

  action messageStep = {
    nondet m = MSGS.oneOf()
    nondet n = NODES.oneOf()
    nondet w = Bool.oneOf()
    nondet b = Bool.oneOf()
    any {
      startSend(m, n, w, b), retry(m, n), lookup(m), useRoute(m, n), backoffEnd(m), reread(m), pick(m, n), pickNone(m),
      arrive(m), claimWrite(m), giveUpWrite(m), handler(m, w), roomFreed(m), roomOut(m),
    }
  }
  action faultStep = {
    nondet n = NODES.oneOf()
    nondet r = Set(OLDR, NEWR).oneOf()
    any { restartPlanned(n, r), crash(n), expire(n), restartAfterCrash(n, r), pause(n), stopAfterLapse(n), fill(n), roomFrees(n), refreshLeases, stopFaults }
  }
  action saveStep = {
    nondet n = NODES.oneOf()
    nondet a = ACTORS.oneOf()
    nondet p = NODES.oneOf()
    any { upload(n, a), raiseVersion(n, a), setNewTimer(n, a), elect(n), scan(a), wakeArrive(a, p), fire(n, a) }
  }
  action step = any { messageStep, faultStep, saveStep, stutter }
  // Random search needs more messages than faults, or few sends get far.
  action simStep = {
    nondet choice = 0.to(9).oneOf()
    if (choice <= 5) messageStep
    else if (choice <= 7) faultStep
    else any { saveStep, messageStep }
  }

  // ---- Properties ----
  // A write by an older release never drops what a newer one saved.
  val nothingErased = not(s.erased)
  // No file from a release older than the record's version counts.
  val noCommitBelowVersion = not(s.belowVersionCommit)
  val versionNeverFalls = ACTORS.forall(a => s.rec.get(a).version == s.highest.get(a))
  val noStuckRecord = not(s.endedStuck)
  val endsOnlyWithNoCapableNode = not(s.endedCapable)
  val ownerRefusalWaits = not(s.endedOwner)
  val ranOnCapableNode = not(s.ranUnknown)
  val refusedNeverRan = not(s.ranRefused)
  val timerSurvivesRelease = not(s.timerLost)
  val wakeSurvivesRelease = not(s.wakeLost)
  // Both hold only below the bound where stale copies alone can use up the limit, and the runs say which.
  val senderSkipMatters = not(s.skipCost)
  val refusedNodesSkipped = not(s.repeatCost)
  val dataSafety = nothingErased and noCommitBelowVersion and versionNeverFalls
  val routeSafety = noStuckRecord and endsOnlyWithNoCapableNode and ownerRefusalWaits and senderSkipMatters and refusedNodesSkipped
  val releaseSafety = ranOnCapableNode and refusedNeverRan and timerSurvivesRelease and wakeSurvivesRelease
  val safety = dataSafety and routeSafety and releaseSafety

  // ---- Temporal properties ----
  // Each step gets its own fairness, or a sender that keeps retrying could starve a lease refresh.
  temporal fair = all {
    MSGS.forall(m => all {
      weakFair(lookup(m), s), weakFair(backoffEnd(m), s), weakFair(reread(m), s), weakFair(pickNone(m), s),
      weakFair(arrive(m), s), weakFair(claimWrite(m), s), weakFair(giveUpWrite(m), s),
      weakFair(handler(m, true), s), weakFair(roomFreed(m), s), weakFair(roomOut(m), s),
      NODES.forall(n => all { weakFair(retry(m, n), s), weakFair(pick(m, n), s) }),
    }),
    NODES.forall(n => all {
      weakFair(expire(n), s), weakFair(stopAfterLapse(n), s), weakFair(roomFrees(n), s), weakFair(elect(n), s),
      ACTORS.forall(a => all { weakFair(upload(n, a), s), weakFair(raiseVersion(n, a), s), weakFair(fire(n, a), s) }),
    }),
    ACTORS.forall(a => all { weakFair(scan(a), s), NODES.forall(p => weakFair(wakeArrive(a, p), s)) }),
    weakFair(refreshLeases, s),
  }
  // Faults have stopped, and every running node is on the new release.
  val deployed = not(s.faults) and NODES.exists(n => s.nodes.get(n).up)
    and NODES.forall(n => not(s.nodes.get(n).up) or s.nodes.get(n).release == NEWR)
  // A run before the faults stopped does not count, or a message that ran once would satisfy this for good.
  val everyMessageRan = MSGS.forall(m => s.msgs.get(m).st == "idle" or s.msgs.get(m).ranAfter)
  val everyKnownTimerRan = ACTORS.forall(a => not(s.timers.get(a).exists))
  // Once deployed, each message whose sender keeps retrying reaches a handler, and each timer still runs.
  temporal settlesAfterDeploy = fair implies always(deployed implies eventually(everyMessageRan and everyKnownTimerRan))
  // Faults have stopped, and some node on a high enough release is running.
  val rolledBackWithACapableNode = not(s.faults) and ACTORS.forall(a => anyCapable(s, a))
  // The record comes to name a node that can run the actor, once a sender keeps sending to it.
  val namesCapableNode = ACTORS.forall(a => {
    val h = s.rec.get(a).holder
    h != 0 and capableNow(s, h, a)
  })
  val anyStarted = MSGS.exists(m => s.msgs.get(m).st != "idle")
  temporal claimableAfterRollback = fair implies always((rolledBackWithACapableNode and anyStarted) implies eventually(namesCapableNode))

  // A due timer whose payload some running node knows, on a node high enough, comes to run. This needs wake routing to
  // try another node after a refusal, which does not exist yet.
  val timerCanRunSomewhere = not(s.faults) and ACTORS.forall(a => {
    val y = s.timers.get(a)
    not(y.exists) or NODES.exists(n => capableNow(s, n, a) and (not(y.newPayload) or s.nodes.get(n).release == NEWR))
  })
  temporal timerRunsOnCapableNode = fair implies always(timerCanRunSomewhere implies eventually(everyKnownTimerRan))

  // ---- Witnesses, each false in some reachable state ----
  val witnessRaised = not(s.rec.get(1).version == NEWR)
  val witnessRaisedHandoff = not(s.rec.get(1).version == NEWR and s.rec.get(1).holder == 0 and s.newField.get(1))
  // A claim raised the version and nothing has been saved: the cost decision 7 names.
  val witnessRaisedNothingWritten = not(s.rec.get(1).version == NEWR and not(s.newField.get(1)) and s.rec.get(1).holder == 0)
  val witnessOldSenderReachedNewNode = not(s.oldReachedNew)
  val witnessGaveUp = not(s.gaveUp)
  val witnessWaited = not(s.waited)
  val witnessBudgetEnded = not(s.budgetEnded)
  val witnessRollbackEnds = not(s.rollbackEnded)
  val witnessStaleCopyRefused = not(s.staleRefused)
  val witnessNewMessageAtLimit = not(s.newMsgAtLimit)
  val witnessMovesAtLimit = not(s.movesAtLimit)
  val witnessClaimLost = not(s.claimLost)
  val witnessGiveUpLost = not(s.giveUpLost)
  val witnessLateFile = not(s.zombieFile)
  val witnessZombieRan = not(s.zombieRan)
  val witnessRoomWait = not(s.roomWaited)
  val witnessWakeRefused = not(s.wakeRefused)
  val witnessTimerRanAfterRefusal = not(s.wakeRanLater)
  val witnessPostponed = not(ACTORS.exists(a => s.timers.get(a).postponed))
  // The only new nodes are down, so a raised actor has nowhere to go. This is a forward deploy's early risk.
  val witnessOnlyNewNodeDown = not(s.onlyNewDownEnded)
}
