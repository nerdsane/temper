// One written run for each path and failure in the design's Messaging section, and for each rule
// removal. A scenario fails if its path cannot happen or ends wrongly.
module messaging_scenarios {
  import messaging.* from "./messaging"

  action hold = s' = s

  // A message from node 3 to an actor node 1 owns, with no route cached.
  run happyPathTest = init.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(transmit(1))
    .then(arrive(1, 1)).then(start(1, 1)).then(finish(1, 1)).then(release(1, 1)).then(replyArrive(1, 1))
    .then(all { assert(c(1).outcome == "ok"), assert(s.handled.get(1) == 1), hold })

  // A second message skips the lookup, because the route is cached.
  run cachedRouteTest = init.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(transmit(1))
    .then(send(2, true)).then(all { assert(c(2).st == "open"), assert(c(2).target == 1), hold })

  // A broken connection ends the route, so the next message looks up again.
  run breakEndsRouteTest = init.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(breakConn(1))
    .then(send(2, true)).then(all { assert(s.route == 0), assert(c(2).st == "resolve"), hold })

  // An actor nobody owns loads on the sender, and the message stays in the process.
  run localLoadTest = init.then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1))
    .then(all { assert(s.owner == SENDER), assert(not(s.conn.get(1))), hold })

  // An actor this node holds needs no lookup.
  run heldHereTest = init.then(otherClaim(SENDER)).then(send(1, true))
    .then(all { assert(c(1).st == "open"), assert(c(1).target == SENDER), hold })

  // F1: the actor moved after its route was cached, and the old owner still believes it holds it.
  run movedTest = init.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(lapse(1)).then(otherClaim(2))
    .then(transmit(1)).then(arrive(1, 1))
    .then(all { assert(k(1, 1).st == "box"), hold }).then(fence(1)).then(all { assert(k(1, 1).st == "refused"), hold })

  // F1 at a node that holds nothing: refused, resent to the node named, handled once.
  run movedResendTest = init.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(crash(1)).then(otherClaim(2)).then(restart(1))
    .then(transmit(1)).then(arrive(1, 1))
    .then(all { assert(k(1, 1).st == "refused"), assert(k(1, 1).to == 2), hold })
    .then(refusalArrive(1, 1)).then(transmit(1)).then(arrive(1, 2)).then(start(1, 2)).then(finish(1, 2))
    .then(release(1, 2)).then(replyArrive(1, 2))
    .then(all { assert(c(1).outcome == "ok"), assert(c(1).attempt == 2), assert(c(1).refusals == 1),
      assert(s.handled.get(1) == 1), hold })

  // F2: the connection cannot be opened, so the route goes and one fresh lookup names another node.
  run openFailOtherNodeTest = init.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(crash(1)).then(otherClaim(2)).then(openFail(1))
    .then(all { assert(c(1).st == "resolve"), assert(c(1).attempt == 0), assert(s.route == 0), hold })
    .then(lookup(1)).then(transmit(1)).then(all { assert(c(1).attempt == 1), assert(c(1).target == 2), hold })

  // F2: the lookup lets this node claim, so the message stays here.
  run openFailClaimHereTest = init.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(lapse(1)).then(openFail(1))
    .then(lookup(1)).then(all { assert(c(1).target == SENDER), assert(c(1).st == "open"), hold })

  // F2: the lookup names the same node, so a send with a caller ends at once and nothing ran.
  run openFailSameNodeCallerTest = init.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(openFail(1)).then(lookup(1))
    .then(all { assert(c(1).outcome == "neverRan"), assert(c(1).attempt == 0), assert(s.handled.get(1) == 0), assert(callerEndsAtOnce), hold })

  // F2: the same run for a handler's message, which waits and tries again, and gets through.
  run openFailSameNodeHandlerTest = init.then(otherClaim(1)).then(send(1, false)).then(lookup(1)).then(openFail(1)).then(lookup(1))
    .then(all { assert(c(1).st == "backoff"), assert(c(1).retries == 1), assert(c(1).target == 1), hold })
    .then(backoffEnd(1)).then(all { assert(c(1).st == "open"), hold })
    .then(transmit(1)).then(arrive(1, 1)).then(start(1, 1)).then(finish(1, 1)).then(release(1, 1)).then(replyArrive(1, 1))
    .then(all { assert(c(1).outcome == "ok"), assert(s.handled.get(1) == 1), hold })

  // F2 in a partition with a live lease: a handler's message runs out of budget. It ended with a proof.
  run partitionUsesBudgetTest = init.then(otherClaim(1)).then(send(1, false)).then(lookup(1))
    .then(openFail(1)).then(lookup(1)).then(backoffEnd(1))
    .then(openFail(1)).then(lookup(1)).then(backoffEnd(1))
    .then(openFail(1)).then(lookup(1))
    .then(all { assert(c(1).outcome == "neverRan"), assert(c(1).retries == RETRY_LIMIT), assert(s.handled.get(1) == 0), hold })

  // The budget can also run out during a delay.
  run budgetEndsTheDelayTest = init.then(otherClaim(1)).then(send(1, false)).then(lookup(1)).then(openFail(1)).then(lookup(1)).then(budgetEnd(1))
    .then(all { assert(c(1).outcome == "neverRan"), hold })

  // A run of failed opens that each name a new node stops following lookups.
  run openLimitTest = init.then(otherClaim(1)).then(send(1, true)).then(lookup(1))
    .then(crash(1)).then(otherClaim(2)).then(openFail(1)).then(lookup(1))
    .then(crash(2)).then(restart(1)).then(otherClaim(1)).then(openFail(1)).then(lookup(1))
    .then(all { assert(c(1).outcome == "neverRan"), assert(c(1).opens == OPEN_LIMIT), hold })

  // F3: the connection breaks after the message left and the handler still runs.
  run breakRanTest = init.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(breakConn(1))
    .then(all { assert(c(1).outcome == "unknown"), hold }).then(arrive(1, 1)).then(start(1, 1))
    .then(all { assert(s.handled.get(1) == 1), assert(c(1).attempt == 1), hold })

  // F3 again: the same error, and this time the frame never got read.
  run breakLostTest = init.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(breakConn(1)).then(dropWire(1, 1))
    .then(all { assert(c(1).outcome == "unknown"), assert(s.handled.get(1) == 0), hold })

  // F4: the owner crashes during the wait. The next message waits for the lease and claims.
  run crashTest = init.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1)).then(crash(1))
    .then(all { assert(c(1).outcome == "unknown"), assert(s.handled.get(1) == 0), hold })
    .then(send(2, true)).then(lookup(2)).then(all { assert(c(2).target == SENDER), hold })

  // F5: the owner stalls, keepalive pings break the connection, and the handler ran anyway.
  run stallTest = init.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1)).then(start(1, 1))
    .then(breakConn(1)).then(all { assert(c(1).outcome == "unknown"), assert(s.handled.get(1) == 1), hold })

  // The caller's own limit ends its wait, and the message may still run.
  run waitLimitTest = init.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(waitLimit(1))
    .then(all { assert(c(1).outcome == "unknown"), hold }).then(arrive(1, 1)).then(start(1, 1))
    .then(all { assert(s.handled.get(1) == 1), assert(c(1).attempt == 1), hold })

  // A send with no waiter has no limit of its own.
  run noWaiterHasNoLimitTest = init.then(otherClaim(1)).then(send(1, false)).then(lookup(1)).then(transmit(1))
    .then(all { assert(c(1).st == "wait"), hold }).then(waitLimit(1).fail())

  // A fence refuses a waiting message. A send with a caller ends at once with the never-ran error.
  run fenceBoxCallerTest = init.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1)).then(lapse(1)).then(otherClaim(2)).then(fence(1))
    .then(all { assert(k(1, 1).st == "refused"), hold }).then(refusalArrive(1, 1))
    .then(all { assert(c(1).outcome == "neverRan"), assert(c(1).waits == 1), assert(c(1).attempt == 1), assert(s.route == 0), assert(s.handled.get(1) == 0), hold })

  // The same fence on a handler's message: it waits, looks up again and runs once on the new owner.
  run fenceBoxHandlerTest = init.then(otherClaim(1)).then(send(1, false)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1)).then(lapse(1)).then(otherClaim(2)).then(fence(1))
    .then(refusalArrive(1, 1)).then(all { assert(c(1).st == "backoff"), assert(c(1).target == 0), hold })
    .then(backoffEnd(1)).then(lookup(1)).then(transmit(1)).then(arrive(1, 2))
    .then(start(1, 2)).then(finish(1, 2)).then(release(1, 2)).then(replyArrive(1, 2))
    .then(all { assert(c(1).outcome == "ok"), assert(c(1).waits == 1), assert(s.handled.get(1) == 1), hold })

  // A fence gives a started message Unknown, and the sender gets the unknown error with no resend.
  run fenceRunTest = init.then(otherClaim(1)).then(send(1, false)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1)).then(start(1, 1)).then(lapse(1)).then(otherClaim(2)).then(fence(1)).then(unknownArrive(1, 1))
    .then(all { assert(c(1).outcome == "unknown"), assert(s.handled.get(1) == 1), assert(c(1).attempt == 1), hold })

  // A node at its limit refuses, and the sender picks a node with room.
  run placedTest = init.then(setRoom(SENDER)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1))
    .then(all { assert(k(1, 1).why == "capacity"), hold })
    .then(refusalArrive(1, 1)).then(transmit(1))
    .then(all { assert(c(1).attempt == 2), assert(c(1).target == 1), assert(not(c(1).mayWait)), hold })

  // A chosen node can refuse too, because a lease is a little old, and that counts toward the limit.
  run staleLeaseTest = init.then(setRoom(SENDER)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1))
    .then(refusalArrive(1, 1)).then(all { assert(c(1).target == 1), hold })
    .then(setRoom(1)).then(transmit(1)).then(arrive(1, 2))
    .then(all { assert(k(1, 2).why == "capacity"), hold }).then(refusalArrive(1, 2))
    .then(all { assert(c(1).refusals == 2), hold })

  // Every node is full: the sender sends once more, with the flag, and the node's wait runs out.
  run allFullWaitsThenEndsTest = init.then(setRoom(1)).then(setRoom(2)).then(setRoom(SENDER)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1)).then(refusalArrive(1, 1))
    .then(all { assert(c(1).st == "open"), assert(c(1).mayWait), assert(c(1).target == SENDER), hold })
    .then(transmit(1)).then(arrive(1, 2)).then(all { assert(k(1, 2).st == "roomwait"), hold })
    .then(roomOut(1, 2)).then(refusalArrive(1, 2))
    .then(all { assert(c(1).outcome == "neverRan"), assert(c(1).attempt == 2), assert(s.handled.get(1) == 0), hold })

  // Every node is full, and room comes during the wait.
  run allFullWaitsThenRunsTest = init.then(setRoom(1)).then(setRoom(2)).then(setRoom(SENDER)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1)).then(refusalArrive(1, 1))
    .then(setRoom(SENDER)).then(transmit(1)).then(arrive(1, 2)).then(start(1, 2)).then(finish(1, 2)).then(release(1, 2)).then(replyArrive(1, 2))
    .then(all { assert(c(1).outcome == "ok"), assert(c(1).mayWait), hold })

  // An evicted actor stays with its node, which reclaims it at the next epoch.
  run evictReclaimTest = init.then(otherClaim(1)).then(evict(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1))
    .then(all { assert(k(1, 1).st == "box"), assert(s.owner == 1), assert(s.epoch == 2), hold })

  // A full node still named by the record gives it up, so a node with room can claim the actor.
  run fullOwnerGivesUpTest = init.then(otherClaim(1)).then(evict(1)).then(setRoom(1)).then(setRoom(SENDER)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1))
    .then(all { assert(k(1, 1).st == "giving"), assert(s.owner == 1), hold })
    .then(giveUp(1, 1))
    .then(all { assert(k(1, 1).why == "capacity"), assert(s.owner == 0), assert(s.epoch == 1), hold })
    .then(refusalArriveAt(1, 1, 2)).then(transmit(1)).then(arrive(1, 2)).then(start(1, 2)).then(finish(1, 2)).then(release(1, 2)).then(replyArrive(1, 2))
    .then(all { assert(c(1).outcome == "ok"), assert(s.owner == 2), assert(s.epoch == 2), assert(c(1).refusals == 1), hold })

  // Without that rule the message bounces: node 2 has room and must refuse, because the
  // record names node 1, which has a live lease and no room. The send ends with nothing run.
  run fullOwnerBounceTest = init_KEEP_RECORD_WHEN_FULL.then(otherClaim(1)).then(evict(1)).then(setRoom(1)).then(setRoom(SENDER)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1))
    .then(refusalArriveAt(1, 1, 2)).then(transmit(1)).then(arrive(1, 2))
    .then(all { assert(k(1, 2).why == "moved"), assert(k(1, 2).to == 1), hold })
    .then(refusalArrive(1, 2)).then(transmit(1)).then(arrive(1, 3)).then(refusalArrive(1, 3))
    .then(all { assert(c(1).outcome == "neverRan"), assert(s.handled.get(1) == 0), assert(s.room.get(2)), assert(s.owner == 1), assert(not(noBounce)), hold })

  // A full node keeps its record for a message that may wait, because that message is waiting for room there.
  run fullOwnerWithFlagKeepsRecordTest = init.then(otherClaim(1)).then(evict(1)).then(setRoom(1)).then(setRoom(2)).then(setRoom(SENDER))
    .then(s' = { ...s, sends: s.sends.setBy(1, y => { ...y, st: "open", target: 1, mayWait: true }) })
    .then(transmit(1)).then(arrive(1, 1)).then(all { assert(k(1, 1).st == "roomwait"), assert(s.owner == 1), hold })

  // The write loses, because the node claimed the actor while the write was on its way. The node
  // applies the table again, and the message goes in the mailbox.
  run giveUpLostToOwnClaimTest = init.then(otherClaim(1)).then(evict(1)).then(setRoom(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1))
    .then(setRoom(1)).then(otherClaim(1)).then(giveUp(1, 1))
    .then(all { assert(k(1, 1).st == "wire"), assert(s.owner == 1), assert(s.epoch == 2), hold })
    .then(arrive(1, 1)).then(all { assert(k(1, 1).st == "box"), hold })

  // The write loses to a claim that went away again: the record names this node at a newer epoch,
  // and the node holds nothing. The write's condition still fails.
  run giveUpLostToOldEtagTest = init.then(otherClaim(1)).then(evict(1)).then(setRoom(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1))
    .then(setRoom(1)).then(otherClaim(1)).then(evict(1)).then(giveUp(1, 1))
    .then(all { assert(k(1, 1).st == "wire"), assert(s.owner == 1), hold })

  // The write's result is unknown and the record does not settle it, and the node refuses as fenced.
  // A send with a caller gets the never-ran error, and the record may or may not have changed.
  run giveUpUnknownLandedTest = init.then(otherClaim(1)).then(evict(1)).then(setRoom(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1))
    .then(giveUpUnknown(1, 1, true)).then(all { assert(k(1, 1).why == "fenced"), assert(s.owner == 0), hold })
    .then(refusalArrive(1, 1)).then(all { assert(c(1).outcome == "neverRan"), assert(s.handled.get(1) == 0), hold })
  run giveUpUnknownLostTest = init.then(otherClaim(1)).then(evict(1)).then(setRoom(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1))
    .then(giveUpUnknown(1, 1, false)).then(all { assert(k(1, 1).why == "fenced"), assert(s.owner == 1), hold })

  // A crash after the write and before the refusal reaches the sender. Nothing ran, the sender
  // sees a broken connection, so it gets the unknown error, and the record names no owner.
  run giveUpCrashTest = init.then(otherClaim(1)).then(evict(1)).then(setRoom(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1)).then(giveUp(1, 1)).then(crash(1))
    .then(all { assert(c(1).outcome == "unknown"), assert(s.handled.get(1) == 0), assert(s.owner == 0), hold })

  // While the write is out, a later message for that actor waits.
  run laterMessageWaitsForTheWriteTest = init.then(otherClaim(1)).then(evict(1)).then(setRoom(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1))
    .then(send(2, true)).then(transmit(2)).then(all { assert(k(2, 1).st == "wire"), hold })
    .then(arrive(2, 1).fail())
  run laterMessageGoesAfterTheWriteTest = init.then(otherClaim(1)).then(evict(1)).then(setRoom(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1))
    .then(send(2, true)).then(transmit(2)).then(giveUp(1, 1)).then(arrive(2, 1))
    .then(all { assert(k(2, 1).why == "capacity"), hold })

  // Three refusals end the send, with an actor that keeps moving.
  run refusalLimitTest = init.then(otherClaim(1)).then(send(1, true)).then(lookup(1))
    .then(crash(1)).then(otherClaim(2)).then(restart(1)).then(transmit(1)).then(arrive(1, 1)).then(refusalArrive(1, 1))
    .then(crash(2)).then(otherClaim(1)).then(restart(2)).then(transmit(1)).then(arrive(1, 2)).then(refusalArrive(1, 2))
    .then(crash(1)).then(otherClaim(2)).then(restart(1)).then(transmit(1)).then(arrive(1, 3)).then(refusalArrive(1, 3))
    .then(all { assert(c(1).outcome == "neverRan"), assert(s.handled.get(1) == 0), assert(c(1).refusals == 3), hold })

  // G3: a resend lets a later message overtake an earlier one.
  run reorderTest = init.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(send(2, true)).then(crash(1)).then(otherClaim(2)).then(restart(1)).then(transmit(1))
    .then(transmit(2)).then(arrive(2, 1))
    .then(all { assert(k(2, 1).st == "refused"), hold }).then(refusalArrive(2, 1)).then(transmit(2)).then(arrive(2, 2)).then(start(2, 2))
    .then(arrive(1, 1)).then(refusalArrive(1, 1)).then(transmit(1)).then(arrive(1, 2)).then(start(1, 2))
    .then(all { assert(s.order == [2, 1]), hold })

  // ---- Each rule removal, in one written run ----

  // Treating Execution's Unknown as a refusal runs a message twice, through a fence.
  run resendUnknownTest = init_RESEND_UNKNOWN.then(otherClaim(1)).then(send(1, false)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1)).then(start(1, 1))
    .then(lapse(1)).then(otherClaim(2)).then(fence(1)).then(unknownArrive(1, 1)).then(transmit(1)).then(arrive(1, 2)).then(refusalArrive(1, 2))
    .then(backoffEnd(1)).then(lookup(1)).then(transmit(1)).then(arrive(1, 3)).then(start(1, 3))
    .then(all { assert(s.handled.get(1) == 2), assert(not(atMostOnce)), hold })

  // A resend after a break runs the message twice.
  run resendAfterBreakTest = init_RESEND_AFTER_BREAK.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1)).then(start(1, 1))
    .then(breakConn(1)).then(transmit(1)).then(arrive(1, 2)).then(all { assert(k(1, 2).st == "box"), hold }).then(finish(1, 1))
    .then(start(1, 2)).then(all { assert(s.handled.get(1) == 2), assert(not(atMostOnce)), hold })

  // A resend at the caller's time limit overlaps the attempt before it.
  run resendOnLimitTest = init_RESEND_ON_LIMIT.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(waitLimit(1)).then(transmit(1))
    .then(all { assert(not(oneLiveCopy)), hold })

  // A fence that refuses a started message tells the sender a lie.
  run refuseAfterStartTest = init_REFUSE_AFTER_START.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1)).then(start(1, 1))
    .then(lapse(1)).then(otherClaim(2)).then(fence(1))
    .then(all { assert(not(refusedNeverRan)), hold }).then(refusalArrive(1, 1))
    .then(all { assert(not(retryMeansNotRun)), hold })

  // Two messages share one id, so one takes the other's reply.
  run reuseIdTest = init_REUSE_ID.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(send(2, true)).then(transmit(2))
    .then(arrive(2, 1)).then(start(2, 1)).then(finish(2, 1)).then(release(2, 1)).then(replyArrive(2, 1))
    .then(all { assert(c(1).outcome == "ok"), assert(not(okMeansHandled)), hold })

  // A broken connection leaves its waiters waiting.
  run noEndOnBreakTest = init_NO_END_ON_BREAK.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(breakConn(1))
    .then(all { assert(c(1).st == "wait"), assert(not(waitHasLifeline)), hold })

  // A sending node that never gives up on refusals.
  run noRefusalLimitTest = init_NO_REFUSAL_LIMIT.then(otherClaim(1)).then(send(1, true)).then(lookup(1))
    .then(crash(1)).then(otherClaim(2)).then(restart(1)).then(transmit(1)).then(arrive(1, 1)).then(refusalArrive(1, 1))
    .then(crash(2)).then(otherClaim(1)).then(restart(2)).then(transmit(1)).then(arrive(1, 2)).then(refusalArrive(1, 2))
    .then(crash(1)).then(otherClaim(2)).then(restart(1)).then(transmit(1)).then(arrive(1, 3)).then(refusalArrive(1, 3))
    .then(crash(2)).then(otherClaim(1)).then(restart(2)).then(transmit(1)).then(arrive(1, 4)).then(refusalArrive(1, 4))
    .then(all { assert(not(attemptsBounded)), hold })

  // A node accepts a message for an actor another live node owns.
  run acceptAnywhereTest = init_ACCEPT_ANYWHERE.then(otherClaim(1)).then(setRoom(2)).then(s' = { ...s, sends: s.sends.setBy(1, y => { ...y, st: "open", target: 2 }) }).then(transmit(1)).then(arrive(1, 1)).then(start(1, 1))
    .then(all { assert(not(ranOnOwner)), hold })

  // The sending node keeps its route after a refusal.
  run keepRouteTest = init_KEEP_ROUTE.then(otherClaim(1)).then(send(1, true)).then(lookup(1))
    .then(crash(1)).then(otherClaim(2)).then(restart(1)).then(transmit(1)).then(arrive(1, 1)).then(refusalArrive(1, 1))
    .then(transmit(1)).then(arrive(1, 2)).then(refusalArrive(1, 2))
    .then(transmit(1)).then(arrive(1, 3)).then(refusalArrive(1, 3))
    .then(all { assert(c(1).target == 1), assert(c(1).refusals == 3), assert(c(1).outcome == "neverRan"), hold })

  // A send with a caller retries as though it had no waiter.
  run retryWithCallerTest = init_RETRY_WITH_CALLER.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1)).then(lapse(1)).then(otherClaim(2)).then(fence(1))
    .then(refusalArrive(1, 1)).then(all { assert(c(1).st == "backoff"), hold })
    .then(backoffEnd(1)).then(lookup(1)).then(transmit(1))
    .then(all { assert(not(callerEndsAtOnce)), hold })

  // A send with no waiter that never stops at its budget.
  run noBudgetTest = init_NO_BUDGET.then(otherClaim(1)).then(send(1, false)).then(lookup(1))
    .then(openFail(1)).then(lookup(1)).then(backoffEnd(1))
    .then(openFail(1)).then(lookup(1)).then(backoffEnd(1))
    .then(openFail(1)).then(lookup(1))
    .then(all { assert(c(1).st == "backoff"), assert(not(budgetBounded)), hold })

  // A full mailbox ends a send with a caller and no budget at once.
  run fullEndsCallerTest = init.then(otherClaim(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arriveFull(1, 1))
    .then(all { assert(k(1, 1).why == "full"), hold }).then(refusalArrive(1, 1))
    .then(all { assert(c(1).outcome == "neverRan"), assert(c(1).retries == 0), assert(s.route == 1), assert(s.handled.get(1) == 0), hold })

  // A full mailbox ends a handler's message at once too. Its budget is for refusals that have to wait.
  run fullEndsHandlerTest = init.then(otherClaim(1)).then(send(1, false)).then(lookup(1)).then(transmit(1)).then(arriveFull(1, 1)).then(refusalArrive(1, 1))
    .then(all { assert(c(1).outcome == "neverRan"), assert(c(1).retries == 0), hold })

  // A budget from the helper waits out the full mailbox, goes to the same node and runs there once.
  run helperWaitsOutFullTest = init.then(otherClaim(1)).then(sendWithBudget(1)).then(lookup(1)).then(transmit(1)).then(arriveFull(1, 1)).then(refusalArrive(1, 1))
    .then(all { assert(c(1).st == "backoff"), assert(c(1).retries == 1), assert(c(1).target == 1), assert(s.route == 1), hold })
    .then(backoffEnd(1)).then(all { assert(c(1).st == "open"), hold }).then(transmit(1)).then(arrive(1, 2))
    .then(start(1, 2)).then(finish(1, 2)).then(release(1, 2)).then(replyArrive(1, 2))
    .then(all { assert(c(1).outcome == "ok"), assert(c(1).attempt == 2), assert(s.handled.get(1) == 1), hold })

  // A mailbox that stays full spends the budget, and the sender hears that nothing ran.
  run helperSpendsItsBudgetTest = init.then(otherClaim(1)).then(sendWithBudget(1)).then(lookup(1)).then(transmit(1)).then(arriveFull(1, 1)).then(refusalArrive(1, 1))
    .then(backoffEnd(1)).then(transmit(1)).then(arriveFull(1, 2)).then(refusalArrive(1, 2))
    .then(backoffEnd(1)).then(transmit(1)).then(arriveFull(1, 3)).then(refusalArrive(1, 3))
    .then(all { assert(c(1).outcome == "neverRan"), assert(c(1).retries == RETRY_LIMIT), assert(s.handled.get(1) == 0), hold })

  // The budget can end during the delay.
  run helperBudgetEndsTest = init.then(otherClaim(1)).then(sendWithBudget(1)).then(lookup(1)).then(transmit(1)).then(arriveFull(1, 1)).then(refusalArrive(1, 1)).then(budgetEnd(1))
    .then(all { assert(c(1).outcome == "neverRan"), assert(s.handled.get(1) == 0), hold })

  // A fence draws on the same budget, and the helper's send looks up the new owner.
  run helperWaitsOutFenceTest = init.then(otherClaim(1)).then(sendWithBudget(1)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1)).then(lapse(1)).then(otherClaim(2)).then(fence(1))
    .then(refusalArrive(1, 1)).then(all { assert(c(1).st == "backoff"), assert(c(1).target == 0), hold })
    .then(backoffEnd(1)).then(lookup(1)).then(transmit(1)).then(arrive(1, 2))
    .then(start(1, 2)).then(finish(1, 2)).then(release(1, 2)).then(replyArrive(1, 2))
    .then(all { assert(c(1).outcome == "ok"), assert(c(1).endedAt == -1), hold })

  // A failed load ends a send with a budget at once, with its budget unspent.
  run hookEndsHelperTest = init.then(sendWithBudget(1)).then(lookup(1)).then(transmit(1)).then(arriveHook(1, 1))
    .then(all { assert(k(1, 1).why == "hook"), hold }).then(refusalArrive(1, 1))
    .then(all { assert(c(1).outcome == "neverRan"), assert(c(1).retries == 0), hold })

  // The rule removed: a handler's message waits out a full mailbox with no budget from the helper.
  run fullWaitsWithoutBudgetTest = init_FULL_WAITS_WITHOUT_BUDGET.then(otherClaim(1)).then(send(1, false)).then(lookup(1)).then(transmit(1)).then(arriveFull(1, 1)).then(refusalArrive(1, 1))
    .then(all { assert(c(1).st == "backoff"), assert(not(fullEndsWithoutBudget)), hold })

  // The rule removed: the helper's send gives up at the first full mailbox.
  run fullEndsHelperTest = init_FULL_ENDS_HELPER.then(otherClaim(1)).then(sendWithBudget(1)).then(lookup(1)).then(transmit(1)).then(arriveFull(1, 1)).then(refusalArrive(1, 1))
    .then(all { assert(c(1).outcome == "neverRan"), assert(not(helperWaitsOutFull)), hold })

  // The rule removed: the helper's send waits on a hook that always fails.
  run hookWaitsTest = init_HOOK_WAITS.then(sendWithBudget(1)).then(lookup(1)).then(transmit(1)).then(arriveHook(1, 1)).then(refusalArrive(1, 1))
    .then(all { assert(c(1).st == "backoff"), assert(not(hookEndsAtOnce)), hold })

  // A write of the record with no condition takes it from under the node's own new claim.
  run giveUpBlindTest = init_GIVE_UP_BLIND.then(otherClaim(1)).then(evict(1)).then(setRoom(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1))
    .then(setRoom(1)).then(otherClaim(1)).then(giveUp(1, 1))
    .then(all { assert(s.owner == 0), assert(not(recordOutlivesHolder)), hold })

  // A give-up that raises the epoch leaves an epoch no node ever claimed.
  run giveUpRaisesEpochTest = init_GIVE_UP_RAISES_EPOCH.then(otherClaim(1)).then(evict(1)).then(setRoom(1)).then(send(1, true)).then(lookup(1)).then(transmit(1)).then(arrive(1, 1)).then(giveUp(1, 1))
    .then(all { assert(s.epoch == 2), assert(not(everyEpochClaimed)), hold })
}
