// Written runs of Model 2: placement, the wait for room, draining and each rule removal.
module messaging_placement_scenarios {
  import messaging_placement.* from "./messaging_placement"

  action hold = s' = s
  // Every node is at its limit with actors that are busy and are not among those here.
  action allFull = s' = { ...s, nodes: NODES.mapBy(n => { ...nd(n), count: 1, shown: 1 }) }
  // Runs message m to its reply.
  action ranToEnd(m: int): bool = finish(m).then(replyArrive(m))

  // A message for an unowned actor loads on the sending node.
  run loadsHereTest = init.then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1))
    .then(all { assert(s.owner.get(1) == 1), assert(g(1).st == "run"), hold })

  // A full node refuses, and the sender places the message on the node with the most room.
  run placedOnEmptyNodeTest = init
    .then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1))
    .then(send(3, true)).then(lookup(3)).then(transmit(3)).then(arrive(3))
    .then(all { assert(g(3).why == "capacity"), assert(s.owner.get(2) == 0), hold })
    .then(refusalArrive(3, 2)).then(transmit(3)).then(arrive(3)).then(ranToEnd(3))
    .then(all { assert(g(3).outcome == "ok"), assert(s.owner.get(2) == 2), assert(g(3).refusals == 1), assert(not(g(3).mayWait)), hold })

  // A busy actor on the sender's node stays. An idle one makes room, with no refusal at all.
  run idleActorMakesRoomTest = init
    .then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1)).then(ranToEnd(1))
    .then(send(3, true)).then(lookup(3)).then(transmit(3)).then(arrive(3))
    .then(all { assert(g(3).st == "run"), assert(nd(1).count == 1), assert(nd(1).holds == Set(2)), assert(s.owner.get(1) == 1), hold })

  // A lease is a little old, so a node it showed with room refuses, and the send still ends.
  run staleLeaseRefusedTest = init
    .then(s' = { ...s, nodes: s.nodes.set(1, { ...nd(1), count: 1 }) })
    .then(send(2, true)).then(lookup(2)).then(transmit(2)).then(arrive(2))
    .then(all { assert(g(2).st == "run"), assert(showsRoom(2)), hold })
    .then(send(3, true)).then(lookup(3)).then(transmit(3)).then(arrive(3)).then(refusalArrive(3, 2))
    .then(transmit(3)).then(arrive(3))
    .then(all { assert(g(3).why == "capacity"), assert(g(3).at == 2), assert(g(3).sawFull), hold })
    .then(refusalArrive(3, 3)).then(transmit(3)).then(arrive(3)).then(ranToEnd(3))
    .then(all { assert(g(3).outcome == "ok"), assert(g(3).refusals == 2), hold })
  // Two senders pick one node from one old lease. One gets it, and the other gets a second refusal.
  run twoSendersOneNodeTest = init
    .then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1))
    .then(send(3, true)).then(lookup(3)).then(transmit(3)).then(arrive(3)).then(refusalArrive(3, 2)).then(transmit(3)).then(arrive(3))
    .then(publish(1)).then(publish(2))
    .then(all { assert(not(showsRoom(1))), assert(not(showsRoom(2))), assert(showsRoom(3)), hold })

  // No node shows room: the sender sends once more with the flag, and the message waits there.
  run allFullWaitsTest = init.then(allFull)
    .then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1))
    .then(all { assert(g(1).why == "capacity"), hold })
    .then(refusalArrive(1, 2)).then(all { assert(g(1).mayWait), assert(g(1).target == 2), assert(g(1).refusals == 1), hold })
    .then(transmit(1)).then(arrive(1)).then(all { assert(g(1).st == "roomwait"), hold })
    .then(roomOut(1)).then(refusalArrive(1, 2))
    .then(all { assert(g(1).outcome == "neverRan"), assert(g(1).ran == 0), hold })

  // The wait ends when room appears, and the message runs.
  run allFullWaitsThenRunsTest = init.then(allFull)
    .then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1)).then(refusalArrive(1, 2))
    .then(transmit(1)).then(arrive(1))
    .then(s' = { ...s, nodes: s.nodes.set(2, { ...nd(2), count: 0 }) })
    .then(roomFreed(1)).then(arrive(1)).then(ranToEnd(1))
    .then(all { assert(g(1).outcome == "ok"), assert(g(1).at == 2), assert(g(1).ran == 1), hold })

  // A flagged message that hears no room within the wait does not ask again.
  run flagAsksOnceTest = init.then(allFull)
    .then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1)).then(refusalArrive(1, 2))
    .then(transmit(1)).then(arrive(1)).then(roomOut(1)).then(refusalArrive(1, 3))
    .then(all { assert(g(1).st == "done"), assert(g(1).refusals == 2), hold })

  // A shutdown refuses a send with a caller, which ends at once with the never-ran error.
  run drainCallerEndsTest = init.then(drain(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1))
    .then(all { assert(g(1).why == "shutdown"), hold }).then(refusalArrive(1, 1))
    .then(all { assert(g(1).outcome == "neverRan"), assert(g(1).drained), assert(g(1).ran == 0), hold })

  // A handler's message waits out the shutdown and runs on another node.
  run drainHandlerGetsThroughTest = init.then(send(2, true)).then(lookup(2)).then(transmit(2)).then(arrive(2)).then(drain(2)).then(ranToEnd(2))
    .then(send(1, false)).then(lookup(1)).then(all { assert(g(1).target == 2), hold }).then(transmit(1)).then(arrive(1))
    .then(all { assert(g(1).why == "shutdown"), hold }).then(refusalArrive(1, 2)).then(all { assert(g(1).st == "backoff"), assert(g(1).retries == 1), hold })
    .then(drainFinish(2)).then(backoffEnd(1)).then(lookup(1)).then(transmit(1)).then(arrive(1)).then(ranToEnd(1))
    .then(all { assert(g(1).outcome == "ok"), assert(s.owner.get(1) == 1), assert(g(1).drained), hold })

  // A handler's message its own stopping node refused goes to another node, once, and runs there. A lookup first, in case the record
  // named this node.
  run drainHandlerLeavesTest = init.then(drain(1)).then(send(1, false))
    .then(lookup(1)).then(transmit(1)).then(arrive(1)).then(refusalArrive(1, 1)).then(backoffEnd(1))
    .then(all { assert(leavesNow(1)), hold }).then(lookupLeaves(1, 2)).then(all { assert(g(1).target == 2), assert(drainedSendLeaves), hold })
    .then(transmit(1)).then(arrive(1)).then(ranToEnd(1))
    .then(all { assert(g(1).outcome == "ok"), assert(g(1).at == 2), assert(g(1).ran == 1), assert(s.owner.get(1) == 2), hold })
  // The record still names the stopping node, so its handoff has not ended and the message waits. It cannot leave.
  run drainNamedHereWaitsTest = init.then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1)).then(ranToEnd(1))
    .then(drain(1)).then(send(3, false)).then(s' = { ...s, owner: s.owner.set(2, 1) })
    .then(lookup(3)).then(transmit(3)).then(arrive(3)).then(refusalArrive(3, 1)).then(backoffEnd(3))
    .then(all { assert(not(leavesNow(3))), hold }).then(lookup(3)).then(all { assert(g(3).target == 1), assert(drainedSendLeaves), hold })
  // With the rule removed it goes back to the node that refused it, for as long as its budget lasts.
  run drainStaysHereTest = init_DRAIN_STAYS_HERE.then(drain(1)).then(send(1, false))
    .then(lookup(1)).then(transmit(1)).then(arrive(1)).then(refusalArrive(1, 1)).then(backoffEnd(1))
    .then(lookup(1)).then(all { assert(g(1).target == 1), assert(not(drainedSendLeaves)), hold })
  // With no other live node, a shutdown that outlasts the budget ends a handler's message with the never-ran error.
  action othersGone = init.then(crash(2)).then(expire(2)).then(crash(3)).then(expire(3))
  run drainHandlerRunsOutTest = othersGone.then(drain(1)).then(send(1, false))
    .then(lookup(1)).then(transmit(1)).then(arrive(1)).then(refusalArrive(1, 1)).then(backoffEnd(1))
    .then(lookupLeaves(1, 2)).then(all { assert(g(1).st == "backoff"), hold }).then(backoffEnd(1))
    .then(lookupLeaves(1, 2))
    .then(all { assert(g(1).outcome == "neverRan"), assert(g(1).retries == RETRY_LIMIT), assert(g(1).ran == 0), hold })

  // A node that is stopping holds on until what reached it has an answer.
  action messageOnWay = init.then(drain(1)).then(send(2, true))
    .then(s' = { ...s, msgs: s.msgs.set(2, { ...g(2), st: "open", target: 1 }) }).then(transmit(2))
  run drainWaitsForWhatArrivedTest = messageOnWay.then(drainFinish(1).fail())
  run drainStopsOnceAnsweredTest = messageOnWay.then(arrive(2)).then(drainFinish(1))
    .then(refusalArrive(2, 1)).then(all { assert(g(2).outcome == "neverRan"), hold })
  // A send started on a stopping node ends with it, and with the switch it stays stuck.
  run stopEndsOwnSendsTest = init.then(send(1, true)).then(drain(1)).then(drainFinish(1))
    .then(all { assert(g(1).st == "done" and g(1).outcome == "unknown" and stopEndsSends), hold })
  run stopKeepsSendsTest = init_STOP_KEEPS_SENDS.then(send(1, true)).then(drain(1)).then(drainFinish(1))
    .then(all { assert(g(1).st == "resolve" and not(stopEndsSends)), hold })

  // A sender that crashes takes its sends with it.
  run senderCrashEndsSendsTest = init.then(send(1, false)).then(crash(1))
    .then(all { assert(g(1).outcome == "unknown"), hold })
    .then(send(3, true).fail())

  // A crash ends each wait on that node with the unknown error.
  run crashEndsWaitsTest = init.then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1)).then(crash(1))
    .then(all { assert(g(1).outcome == "unknown"), assert(g(1).ran == 1), hold })

  // Nodes 1 and 2 are full, and the leases say otherwise. Node 1's refusal stays in the send's memory after node 2's, so the third try
  // goes to node 3, and it can't go back to node 1.
  action twoStaleFullNodes = s' = { ...s, nodes: NODES.mapBy(n => { ...nd(n), count: if (n == 3) 0 else 1 }) }
  action refusedByTwo(start: bool): bool = start.then(twoStaleFullNodes)
    .then(send(3, true)).then(lookup(3)).then(transmit(3)).then(arrive(3))
    .then(refusalArrive(3, 2)).then(transmit(3)).then(arrive(3))
    .then(all { assert(g(3).why == "capacity"), assert(g(3).at == 2), hold })
  run noGoingBackToAFullNodeTest = refusedByTwo(init).then(refusalArrive(3, 1).fail())
  run everyFullNodeIsSkippedTest = refusedByTwo(init)
    .then(refusalArrive(3, 3)).then(transmit(3)).then(arrive(3)).then(ranToEnd(3))
    .then(all { assert(g(3).outcome == "ok"), assert(g(3).full == Set(1, 2)), assert(g(3).refusals == 2), assert(refusedNodesSkipped), hold })

  // ---- Each rule removal ----
  run pickLastOnlyTest = refusedByTwo(init_PICK_LAST_ONLY)
    .then(refusalArrive(3, 1)).then(all { assert(not(refusedNodesSkipped)), hold })
    .then(transmit(3)).then(arrive(3)).then(refusalArrive(3, 1))
    .then(all { assert(g(3).outcome == "neverRan"), assert(g(3).ran == 0), assert(showsRoom(3)), hold })
  run noLoadedLimitTest = init_NO_LOADED_LIMIT
    .then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1))
    .then(send(3, true)).then(lookup(3)).then(transmit(3)).then(arrive(3))
    .then(all { assert(not(loadedBounded)), hold })
  run passWithoutProofTest = init_PASS_WITHOUT_PROOF.then(send(1, true)).then(lookup(1)).then(transmit(1))
    .then(passEarly(1, 2)).then(transmit(1)).then(all { assert(not(noPassWithoutProof)), hold })
  run drainHoldsCallerTest = init_DRAIN_HOLDS_CALLER.then(drain(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1)).then(refusalArrive(1, 1))
    .then(all { assert(g(1).st == "backoff"), assert(not(drainEnds)), hold })
  run drainNoBudgetTest = othersGone.then(s' = { ...s, mut: "DRAIN_NO_BUDGET" }).then(drain(1)).then(send(1, false))
    .then(lookup(1)).then(transmit(1)).then(arrive(1)).then(refusalArrive(1, 1)).then(backoffEnd(1))
    .then(lookupLeaves(1, 2)).then(backoffEnd(1))
    .then(lookupLeaves(1, 2))
    .then(all { assert(not(drainEnds)), hold })
  run ignoreFullFlagTest = init_IGNORE_FULL_FLAG
    .then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1))
    .then(send(3, true)).then(lookup(3)).then(transmit(3)).then(arrive(3))
    .then(all { assert(g(3).st == "roomwait"), assert(not(waitOnlyWithFlag)), hold })
  run waitFirstTest = init_WAIT_FIRST
    .then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1))
    .then(send(3, true)).then(lookup(3)).then(transmit(3)).then(arrive(3)).then(refusalArrive(3, 2))
    .then(all { assert(g(3).mayWait), assert(not(waitOnlyWhenAllFull)), hold })
}
