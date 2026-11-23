// One logical append-only actor, two physical nodes, atomic S3 objects.
// Protocol requests and their responses are separate transitions.
module ownership {
  pure val NODES = Set(1, 2)
  pure val MAX_EPOCH = 3
  pure val OPS = Set(1, 2)
  pure val EPOCHS = 0.to(MAX_EPOCH)
  type Node = { mode: int, lease: int, phase: int, seenEpoch: int,
    seenVersion: int, canClaim: bool, epoch: int, local: List[int], absentSeen: bool,
    checkPhase: int, checkEpoch: int, checkView: List[int], checkOps: Set[int], checkOK: bool }
  type Epoch = { snapshot: bool, history: List[int], pending: bool, upload: List[int] }
  type Op = { status: int, node: int, epoch: int, write: bool,
    view: List[int], prior: Set[int], certificate: List[int], certificateEpoch: int, readyAtStart: bool }
  type State = { owner: int, epoch: int, version: int, nodes: int -> Node,
    epochs: int -> Epoch, ops: int -> Op, claims: Set[(int, int)],
    servingOK: bool, recoveryOK: bool, event: str }
  var s: State

  pure val emptyNode: Node = { mode: 0, lease: 0, phase: 0, seenEpoch: 0,
    seenVersion: 0, canClaim: false, epoch: 0, local: [], absentSeen: false,
    checkPhase: 0, checkEpoch: 0, checkView: [], checkOps: Set(), checkOK: false }
  pure val emptyEpoch: Epoch = { snapshot: false, history: [], pending: false, upload: [] }
  pure val emptyOp: Op = { status: 0, node: 0, epoch: 0, write: false,
    view: [], prior: Set(), certificate: [], certificateEpoch: 0, readyAtStart: false }
  pure def prefix(a: List[int], b: List[int]): bool =
    a.length() <= b.length() and a.indices().forall(i => a[i] == b[i])
  def running(n) = s.nodes.get(n).mode == 1
  def active(n) = running(n) and s.nodes.get(n).phase == 4
  val replies = s.ops.keys().filter(i => s.ops.get(i).status == 3)
  val latest = EPOCHS.filter(e => s.epochs.get(e).snapshot).fold(0, (a, e) => if (e > a) e else a)

  pure val initial: State = { owner: 0, epoch: 0, version: 0,
    nodes: NODES.mapBy(_ => emptyNode),
    epochs: EPOCHS.mapBy(e => { ...emptyEpoch, snapshot: e == 0 }),
    ops: OPS.mapBy(_ => emptyOp), claims: Set(),
    servingOK: true, recoveryOK: true, event: "init" }

  action init = s' = initial
  // Reachable acceleration point, also exercised from init in startupTest.
  pure val readyState: State = { ...initial, owner: 1, epoch: 1, version: 1,
    claims: Set((1, 1)),
    epochs: initial.epochs.set(1, { ...emptyEpoch, snapshot: true }),
    nodes: initial.nodes.set(1, { ...emptyNode, mode: 1, lease: 2, phase: 4, epoch: 1 })
      .set(2, { ...emptyNode, mode: 1, lease: 2 }), event: "readyInit" }
  action readyInit = s' = readyState

  // Lease is a two-tick countdown. No safety assertion assumes a time bound.
  action start(n) = all {
    s.nodes.get(n).mode == 0,
    s' = { ...s, nodes: s.nodes.set(n, { ...emptyNode, mode: 1, lease: 2 }), event: "start" }
  }
  action renew(n) = all {
    running(n), s.nodes.get(n).lease > 0,
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...x, lease: 2 }), event: "renew" }
  }
  action tick = s' = { ...s,
    nodes: NODES.mapBy(n => { ...s.nodes.get(n), lease: if (s.nodes.get(n).lease > 0) s.nodes.get(n).lease - 1 else 0 }),
    event: "tick" }
  action pause(n) = all { running(n),
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...x, mode: 2 }), event: "pause" } }
  // Resume can run before the expired-lease callback; this is intentional.
  action resume(n) = all { s.nodes.get(n).mode == 2,
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...x, mode: 1 }), event: "resume" } }
  action crash(n) = all { s.nodes.get(n).mode != 0,
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...emptyNode, lease: x.lease }), event: "crash" } }
  action noticeExpiry(n) = all { running(n), s.nodes.get(n).lease == 0,
    s' = { ...s, nodes: s.nodes.set(n, emptyNode), event: "noticeExpiry" } }

  // Read owner/lease, then CAS later: another claimant or renewal can interleave.
  action readClaim(n) = all {
    running(n), s.nodes.get(n).lease > 0, s.nodes.get(n).phase == 0,
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...x, phase: 1,
      seenEpoch: s.epoch, seenVersion: s.version,
      canClaim: s.owner == 0 or s.owner == n or
        (if (s.owner == 0) true else s.nodes.get(s.owner).lease == 0) }), event: "readClaim" }
  }
  // Messaging's lookup found no owner record at all (a 404: nothing ever wrote one). The node keeps
  // that read, and a later claim starts from it instead of reading the record again. The read can be
  // stale by the time the claim starts, as readClaim's can by the time of its CAS.
  action lookupAbsent(n) = all { running(n), s.version == 0, not(s.nodes.get(n).absentSeen),
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...x, absentSeen: true }), event: "lookupAbsent" } }
  // A claim from that read: readClaim's outcome for a record that does not exist, with no GET.
  action claimFromLookup(n) = all {
    running(n), s.nodes.get(n).lease > 0, s.nodes.get(n).phase == 0, s.nodes.get(n).absentSeen,
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...x, phase: 1, seenEpoch: 0, seenVersion: 0,
      canClaim: true, absentSeen: false }), event: "claimFromLookup" } }
  // The switch: a claim from the lookup that writes epoch 1 without the condition that the record
  // still does not exist. A stale lookup then gives epoch 1 a second owner.
  action unconditionalClaimFromLookup(n) = all {
    running(n), s.nodes.get(n).lease > 0, s.nodes.get(n).phase == 0, s.nodes.get(n).absentSeen,
    s' = { ...s, owner: n, epoch: 1, version: s.version + 1, claims: s.claims.union(Set((1, n))),
      nodes: s.nodes.setBy(n, x => { ...x, phase: 2, epoch: 1, absentSeen: false }),
      event: "unconditionalClaimFromLookup" } }
  // S3 linearization point. Success does NOT yet establish the local claim.
  action claimCAS(n) = all {
    running(n), s.nodes.get(n).phase == 1, s.nodes.get(n).canClaim,
    s.nodes.get(n).seenVersion == s.version, s.epoch < MAX_EPOCH,
    s' = { ...s, owner: n, epoch: s.epoch + 1, version: s.version + 1,
      claims: s.claims.union(Set((s.epoch + 1, n))),
      nodes: s.nodes.setBy(n, x => { ...x, phase: 2, epoch: s.epoch + 1 }), event: "claimCAS" }
  }
  action retryClaim(n) = all { running(n), s.nodes.get(n).phase == 1,
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...x, phase: 0 }), event: "retryClaim" } }
  // Either a successful response or a resolving GET after an unknown outcome.
  // A delayed successful response may establish a claim already superseded.
  action claimResponse(n) = all { running(n), s.nodes.get(n).phase == 2,
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...x, phase: 3 }), event: "claimResponse" } }
  action resolveClaim(n) = all { running(n), s.nodes.get(n).phase == 2,
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...x,
      phase: if (s.owner == n and s.epoch == x.epoch) 3 else 0 }), event: "resolveClaim" } }
  action restore(n) = all {
    running(n), s.nodes.get(n).phase == 3,
    val history = s.epochs.get(latest).history
    val e = s.nodes.get(n).epoch
    s' = { ...s,
      recoveryOK: s.recoveryOK and replies.forall(i => prefix(s.ops.get(i).view, history)),
      nodes: s.nodes.setBy(n, x => { ...x, phase: 4, local: history }),
      epochs: s.epochs.setBy(e, x => { ...x, pending: true, upload: history }), event: "restore" }
  }
  // Submitted S3 writes can land after the submitting process pauses or dies.
  action uploadComplete(e) = all {
    e > 0, s.epochs.get(e).pending,
    s' = { ...s, epochs: s.epochs.setBy(e, x => { ...x,
      snapshot: true, history: x.upload, pending: false }), event: "uploadComplete" }
  }
  action uploadStart(n) = {
    val e = s.nodes.get(n).epoch
    all { active(n),
    s.epochs.get(e).snapshot, not(s.epochs.get(e).pending),
    s.epochs.get(e).history != s.nodes.get(n).local,
    s' = { ...s, epochs: s.epochs.setBy(e, x => { ...x,
      pending: true, upload: s.nodes.get(n).local }), event: "uploadStart" }
    }
  }

  // Clients append a unique operation ID or read the complete append history.
  // Invocation and handling are distinct; prior records real-time precedence.
  action invoke(n, i, write) = all {
    s.ops.get(i).status == 0,
    s' = { ...s, ops: s.ops.set(i, { ...emptyOp, status: 1,
      node: n, write: write, prior: replies }), event: "invoke" }
  }
  action handle(n, i) = all {
    active(n), s.ops.get(i).status == 1, s.ops.get(i).node == n,
    val x = s.nodes.get(n)
    val view = if (s.ops.get(i).write) x.local.append(i) else x.local
    s' = { ...s,
      servingOK: s.servingOK and s.claims.contains((x.epoch, n)),
      nodes: s.nodes.setBy(n, v => { ...v, local: view }),
      ops: s.ops.setBy(i, o => { ...o, status: 2, epoch: x.epoch, view: view }), event: "handle" }
  }
  action checkStart(n) = {
    val e = s.nodes.get(n).epoch
    all { active(n), s.nodes.get(n).checkPhase == 0,
    s.epochs.get(e).snapshot,
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...x, checkPhase: 1,
      checkEpoch: e, checkView: s.epochs.get(e).history,
      checkOps: s.ops.keys().filter(i => {
        val o = s.ops.get(i)
        o.node == n and o.epoch == e and o.status == 2 and prefix(o.view, s.epochs.get(e).history)
      }), checkOK: false }), event: "checkStart" }
    }
  }
  // Atomic GET takes effect independently from delivery of its response.
  action checkRead(n) = all {
    s.nodes.get(n).checkPhase == 1,
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...x, checkPhase: 2,
      checkOK: s.owner == n and s.epoch == x.checkEpoch }), event: "checkRead" }
  }
  action checkResponse(n) = all {
    running(n), s.nodes.get(n).checkPhase == 2,
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...x,
      checkPhase: if (x.checkOK) 3 else 0,
      phase: if (x.checkOK) x.phase else 0 }), event: "checkResponse" }
  }
  action release(n, i, unsafeReuse) = {
    val x = s.nodes.get(n)
    val o = s.ops.get(i)
    all { active(n), s.nodes.get(n).checkPhase == 3,
    o.status == 2, o.node == n, o.epoch == x.epoch,
    x.checkEpoch == x.epoch,
    // Mutation switch is used only by negative-control tests.
    unsafeReuse or (x.checkOps.contains(i) and prefix(o.view, x.checkView)),
    s' = { ...s, ops: s.ops.setBy(i, v => { ...v, status: 3,
      certificate: x.checkView, certificateEpoch: x.checkEpoch, readyAtStart: x.checkOps.contains(i) }), event: "release" }
    }
  }
  action finishCheck(n) = all { active(n), s.nodes.get(n).checkPhase == 3,
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...x, checkPhase: 0 }), event: "finishCheck" } }
  action handoff(n) = all {
    active(n), s.owner == n, s.epoch == s.nodes.get(n).epoch,
    s.epochs.get(s.epoch).snapshot, not(s.epochs.get(s.epoch).pending),
    s.nodes.get(n).local == s.epochs.get(s.epoch).history,
    s.ops.keys().forall(i => not(s.ops.get(i).node == n and s.ops.get(i).epoch == s.epoch and s.ops.get(i).status == 2)),
    s' = { ...s, owner: 0, version: s.version + 1,
      nodes: s.nodes.setBy(n, x => { ...x, phase: 0, checkPhase: 0 }), event: "handoff" }
  }

  // An idle actor unloads to make room. Its record still names this node, so the node can load it
  // again without a takeover. Messaging's replay and its own check use this, and `step` does not,
  // because the Rust conformance tests map every step of `step` to a Rust event.
  action evict(n) = all {
    active(n), s.owner == n, s.epoch == s.nodes.get(n).epoch,
    s.epochs.get(s.epoch).snapshot, not(s.epochs.get(s.epoch).pending),
    s.nodes.get(n).local == s.epochs.get(s.epoch).history,
    s.ops.keys().forall(i => not(s.ops.get(i).node == n and s.ops.get(i).epoch == s.epoch and s.ops.get(i).status == 2)),
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...x, phase: 0, checkPhase: 0 }), event: "evict" }
  }
  // A full node gives up the record of an actor it does not hold, so the next message can claim
  // the actor elsewhere. The write is conditional, and the epoch stays, because only a claim raises
  // it. Loading it again needs no new step: `readClaim` allows the node a record already names.
  action giveUp(n) = all {
    running(n), s.owner == n, s.nodes.get(n).phase == 0,
    s' = { ...s, owner: 0, version: s.version + 1, event: "giveUp" }
  }
  action stepWithGiveUp = {
    nondet n = NODES.oneOf()
    any { step, evict(n), giveUp(n) }
  }

  action transition(unsafeReuse) = {
    nondet n = NODES.oneOf()
    nondet i = OPS.oneOf()
    nondet e = EPOCHS.oneOf()
    nondet w = Bool.oneOf()
    any { start(n), renew(n), tick, pause(n), resume(n), crash(n), noticeExpiry(n),
      readClaim(n), claimCAS(n), retryClaim(n), claimResponse(n), resolveClaim(n),
      lookupAbsent(n), claimFromLookup(n),
      restore(n), uploadComplete(e), uploadStart(n), invoke(n, i, w), handle(n, i),
      checkStart(n), checkRead(n), checkResponse(n), release(n, i, unsafeReuse),
      finishCheck(n), handoff(n) }
  }
  action step = transition(false)
  // Simulation-only scheduler bias; step remains the unrestricted verifier relation.
  action simulationStep = {
    nondet choice = 0.to(9).oneOf()
    nondet n = NODES.oneOf()
    nondet i = OPS.oneOf()
    nondet e = EPOCHS.oneOf()
    nondet w = Bool.oneOf()
    if (choice == 0) step else any {
      start(n), renew(n), readClaim(n), claimCAS(n), claimResponse(n), resolveClaim(n),
      lookupAbsent(n), claimFromLookup(n), restore(n), uploadComplete(e), uploadStart(n), invoke(n, i, w), handle(n, i),
      checkStart(n), checkRead(n), checkResponse(n), release(n, i, false), finishCheck(n)
    }
  }
  action unsafeStep = transition(true)
  // The claim-from-lookup switch, from init, where no record exists yet.
  action unconditionalLookupStep = {
    nondet n = NODES.oneOf()
    any { step, unconditionalClaimFromLookup(n) }
  }
  // The same bias with the two steps Messaging adds.
  action simulationStepWithGiveUp = {
    nondet n = NODES.oneOf()
    nondet choice = 0.to(9).oneOf()
    if (choice == 0) any { evict(n), giveUp(n), simulationStep } else simulationStep
  }

  val uniqueEpochOwner = s.claims.forall(a => s.claims.forall(b => a._1 == b._1 implies a._2 == b._2))
  val claimBeforeServing = s.servingOK
  val eligibleReplies = replies.forall(i => {
    val o = s.ops.get(i)
    o.readyAtStart and o.certificateEpoch == o.epoch and prefix(o.view, o.certificate)
  })
  val durableReplies = replies.forall(i => {
    val o = s.ops.get(i)
    s.epochs.get(o.epoch).snapshot and prefix(o.view, s.epochs.get(o.epoch).history)
  })
  // Persisted monitor: check every restore against every already delivered reply.
  val acknowledgedHistorySurvives = s.recoveryOK
  // Complete histories must have a common sequential extension. Includes pending
  // appends observed by completed reads, as linearizability permits.
  val linearizable = all {
    replies.forall(i => replies.forall(j =>
      prefix(s.ops.get(i).view, s.ops.get(j).view) or prefix(s.ops.get(j).view, s.ops.get(i).view))),
    replies.forall(i => s.ops.get(i).prior.forall(j =>
      prefix(s.ops.get(j).view, s.ops.get(i).view))),
    replies.forall(i => {
      val o = s.ops.get(i)
      (not(o.write) or (o.view.length() > 0 and o.view[o.view.length() - 1] == i)) and
      o.view.indices().forall(k => {
        val w = s.ops.get(o.view[k])
        w.write and w.status >= 2 and w.view == o.view.slice(0, k + 1) and
        w.prior.forall(j => prefix(s.ops.get(j).view, o.view.slice(0, k)))
      })
    })
  }
  val safety = uniqueEpochOwner and claimBeforeServing and eligibleReplies and
    durableReplies and acknowledgedHistorySurvives and linearizable
  val takeover = s.epoch >= 2
  // A witness, violated when a claim started from Messaging's lookup reaches the store.
  val noClaimFromLookup = not(s.event == "claimFromLookup")
  val replied = replies.size() > 0
  val overlappingInstances = NODES.forall(n => s.nodes.get(n).phase == 4)
}
