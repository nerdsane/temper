// Written schedules for paths that random traces of messaging_mbt.qnt rarely reach. Each one runs on
// the real cores, as a random trace does, and each checks how the model ended.
module messaging_mbt_scenarios {
  import messaging.* from "./messaging"
  import messaging_mbt.* from "./messaging_mbt"

  action hereArrives(m: int, a: int): bool = all { arrive(m, a), driver' = f("arrive", m, a) }
  action hereFull(m: int, a: int): bool = all { arriveFull(m, a), driver' = f("arriveFull", m, a) }
  action hereHook(m: int, a: int): bool = all { arriveHook(m, a), driver' = f("arriveHook", m, a) }
  action ended(m: int, outcome: str): bool = all { assert(c(m).st == "done" and c(m).outcome == outcome), idle }
  // A handler runs and its reply leaves.
  run runs(m: int, a: int): bool = starts(m, a).then(finishes(m, a)).then(releases(m, a))
  // Node 1 owns the actor and a caller's message waits on it.
  run waitsOnOne(m: int, a: int): bool = claims(1).then(sends(m, true)).then(lookups(m)).then(opens(m)).then(arrives(m, a))

  run aReplyFromThePeerThenTheRouteTest = mbtInit.then(waitsOnOne(1, 1).then(runs(1, 1)).then(replies(1, 1)).then(ended(1, "ok"))
    .then(sends(2, true)).then(forcedTransmit(2)).then(arrives(2, 1)).then(runs(2, 1)).then(replies(2, 1)).then(ended(2, "ok")))

  run aReplyOnThisNodeTest = mbtInit.then(sends(1, true).then(lookups(1)).then(forcedTransmit(1)).then(hereArrives(1, 1))
    .then(runs(1, 1)).then(forcedHere(1, 1)).then(ended(1, "ok"))
    .then(sends(2, false)).then(forcedTransmit(2)).then(hereArrives(2, 1))
    .then(runs(2, 1)).then(forcedHere(2, 1)).then(ended(2, "ok")))

  // ---- Refusals that move a send ----
  run aFullNodeThenAStaleLeaseThenAnotherTest = mbtInit.then(roomChanges(3).then(sends(1, true)).then(lookups(1))
    .then(forcedTransmit(1)).then(hereArrives(1, 1)).then(forcedHere(1, 1)).then(roomChanges(1)).then(opens(1))
    .then(arrives(1, 2)).then(refusals(1, 2)).then(opens(1)).then(arrives(1, 3)).then(runs(1, 3)).then(replies(1, 3))
    .then(ended(1, "ok")))

  run staleLeasesUseUpThreeRefusalsTest = mbtInit.then(roomChanges(3).then(sends(1, true)).then(lookups(1))
    .then(forcedTransmit(1)).then(hereArrives(1, 1)).then(forcedHere(1, 1)).then(roomChanges(1)).then(opens(1))
    .then(arrives(1, 2)).then(refusals(1, 2)).then(roomChanges(2)).then(opens(1)).then(arrives(1, 3)).then(refusals(1, 3))
    .then(ended(1, "neverRan")))

  run aMovedRefusalFollowsTheOwnerTest = mbtInit.then(roomChanges(3).then(roomChanges(1)).then(sends(1, true)).then(lookups(1))
    .then(forcedTransmit(1)).then(hereArrives(1, 1)).then(forcedHere(1, 1)).then(roomChanges(1)).then(claims(1)).then(opens(1))
    .then(arrives(1, 2)).then(refusals(1, 2)).then(opens(1)).then(arrives(1, 3)).then(runs(1, 3)).then(replies(1, 3))
    .then(ended(1, "ok")))

  run aMovedRefusalNamesThisNodeTest = mbtInit.then(roomChanges(3).then(roomChanges(1)).then(sends(1, true)).then(lookups(1))
    .then(forcedTransmit(1)).then(hereArrives(1, 1)).then(forcedHere(1, 1)).then(opens(1)).then(roomChanges(3)).then(claims(3))
    .then(arrives(1, 2)).then(refusals(1, 2)).then(forcedTransmit(1)).then(hereArrives(1, 3)).then(runs(1, 3)).then(forcedHere(1, 3))
    .then(ended(1, "ok")))

  // Node 3 refuses for room, a wait passes, and node 1 refuses for room. Node 3 shows room by then and is still skipped,
  // because a wait does not clear the nodes that refused for room, so the last send goes to node 1 and may wait.
  run aWaitKeepsTheNodesThatRefusedForRoomTest = mbtInit.then(roomChanges(1).then(roomChanges(3)).then(sendsWithBudget(1)).then(lookups(1))
    .then(forcedTransmit(1)).then(hereArrives(1, 1)).then(forcedHere(1, 1)).then(opens(1)).then(lapses(2)).then(arrives(1, 2)).then(refusals(1, 2))
    .then(roomChanges(1)).then(claims(1)).then(evicts(1)).then(roomChanges(1)).then(roomChanges(3)).then(roomChanges(2))
    .then(delayEnds(1)).then(lookups(1)).then(opens(1)).then(arrives(1, 3)).then(givesUp(1, 3)).then(refusals(1, 3))
    .then(forcedTransmit(1)).then(all { assert(c(1).target == 1 and c(1).mayWait), idle }))

  // ---- Waiting for room ----
  run noRoomAnywhere = roomChanges(1).then(roomChanges(2)).then(roomChanges(3))
  run waitsForRoom(m: int): bool = noRoomAnywhere.then(sends(m, true)).then(lookups(m))
    .then(forcedTransmit(m)).then(hereArrives(m, 1)).then(forcedHere(m, 1)).then(forcedTransmit(m)).then(hereArrives(m, 2))

  run aWaitForRoomEndsInRoomTest = mbtInit.then(waitsForRoom(1).then(roomChanges(3)).then(roomFrees(1, 2)).then(hereArrives(1, 2))
    .then(runs(1, 2)).then(forcedHere(1, 2)).then(ended(1, "ok")))

  run aWaitForRoomRunsOutTest = mbtInit.then(waitsForRoom(1).then(roomEnds(1, 2)).then(forcedHere(1, 2)).then(ended(1, "neverRan")))

  run peerWaitsForRoom(a: int): bool = roomChanges(3).then(sends(1, true)).then(lookups(1)).then(forcedTransmit(1)).then(hereArrives(1, 1)).then(forcedHere(1, 1))
    .then(opens(1)).then(roomChanges(1)).then(roomChanges(2)).then(arrives(1, 2)).then(refusals(1, 2)).then(forcedTransmit(1)).then(arrives(1, a))

  run aPeerWaitForRoomRunsOutTest = mbtInit.then(peerWaitsForRoom(3)).then(roomEnds(1, 3)).then(refusals(1, 3)).then(ended(1, "neverRan"))

  run aPeerWaitForRoomEndsInRoomTest = mbtInit.then(peerWaitsForRoom(3)).then(roomChanges(1)).then(roomFrees(1, 3)).then(arrives(1, 3))
    .then(runs(1, 3)).then(replies(1, 3)).then(ended(1, "ok"))

  // ---- A full node named by the record ----
  run fullOwnerGives(m: int): bool = claims(1).then(evicts(1)).then(roomChanges(1)).then(sends(m, true)).then(lookups(m)).then(opens(m)).then(arrives(m, 1))

  run aFullOwnerGivesUpItsRecordTest = mbtInit.then(fullOwnerGives(1).then(givesUp(1, 1)).then(refusals(1, 1)).then(opens(1)).then(arrives(1, 2))
    .then(runs(1, 2)).then(replies(1, 2)).then(ended(1, "ok")).then(all { assert(s.owner == 2), idle }))

  run aChangedRecordGoesBackToTheTableTest = mbtInit.then(fullOwnerGives(1).then(roomChanges(1)).then(claims(1)).then(givesUp(1, 1))
    .then(arrives(1, 1)).then(runs(1, 1)).then(replies(1, 1)).then(ended(1, "ok")))

  run anUnknownWriteThatLandedRefusesAsFencedTest = mbtInit.then(fullOwnerGives(1).then(givesUpUnknown(1, 1, true)).then(refusals(1, 1))
    .then(ended(1, "neverRan")).then(all { assert(s.owner == 0), idle }))

  run anUnknownWriteThatDidNotLandRefusesAsFencedTest = mbtInit.then(fullOwnerGives(1).then(givesUpUnknown(1, 1, false)).then(refusals(1, 1))
    .then(ended(1, "neverRan")).then(all { assert(s.owner == 1), idle }))

  // Rust once skipped this: after a delay nothing said this node's record named it, so it refused
  // without giving the record up.
  run afterADelayAFullNodeHereGivesUpItsRecordTest = mbtInit.then(claims(3).then(sendsWithBudget(1)).then(forcedTransmit(1)).then(hereFull(1, 1)).then(forcedHere(1, 1))
    .then(evicts(3)).then(roomChanges(3)).then(delayEnds(1)).then(forcedTransmit(1)).then(hereArrives(1, 2))
    .then(givesUp(1, 2)).then(forcedHere(1, 2)).then(opens(1)).then(arrives(1, 3)).then(runs(1, 3)).then(replies(1, 3)).then(ended(1, "ok")))

  // ---- Two sends sharing one open ----
  // A full node here refuses both, and both pick node 1. Rust has one open for them, and the model
  // has one each. Everything after it is compared for each send on its own.
  run bothOpenOnOne: bool = claims(3).then(evicts(3)).then(roomChanges(3)).then(sends(1, true)).then(lookups(1))
    .then(forcedTransmit(1)).then(hereArrives(1, 1)).then(sends(2, true)).then(forcedTransmit(2)).then(givesUp(1, 1))
    .then(forcedHere(1, 1)).then(forcedHere(2, 1)).then(forcedHere(2, 1))
    .then(all { assert(c(1).st == "open" and c(2).st == "open" and c(1).target == 1 and c(2).target == 1), idle })

  run twoSendsShareAnOpenAndBothGetRepliesTest = mbtInit.then(bothOpenOnOne.then(opens(1)).then(forcedTransmit(2))
    .then(arrives(1, 2)).then(arrives(2, 2)).then(runs(1, 2)).then(replies(1, 2)).then(ended(1, "ok"))
    .then(runs(2, 2)).then(replies(2, 2)).then(ended(2, "ok")))

  run twoSendsShareAnOpenAndGoDifferentWaysTest = mbtInit.then(bothOpenOnOne.then(roomChanges(1)).then(opens(1)).then(forcedTransmit(2))
    .then(arrives(1, 2)).then(refusals(1, 2)).then(opens(1)).then(arrives(1, 3)).then(arrives(2, 2)).then(refusals(2, 2))
    .then(forcedTransmit(2)).then(arrives(2, 3)).then(runs(1, 3)).then(replies(1, 3)).then(ended(1, "ok"))
    .then(runs(2, 3)).then(replies(2, 3)).then(ended(2, "ok")))

  run twoSendsShareAnOpenThatBreaksTest = mbtInit.then(bothOpenOnOne.then(opens(1)).then(forcedTransmit(2)).then(breaks(1))
    .then(ended(1, "unknown")).then(ended(2, "unknown")))

  // ---- A node that lost the actor ----
  run lostToTwo = lapses(1).then(claims(2)).then(fences(1))

  run aFenceRefusesWhatHasNotStartedTest = mbtInit.then(waitsOnOne(1, 1).then(lostToTwo).then(refusals(1, 1)).then(ended(1, "neverRan")))
  run aFenceMakesAStartedMessageUnknownTest = mbtInit.then(waitsOnOne(1, 1).then(starts(1, 1)).then(lostToTwo).then(unknowns(1, 1)).then(ended(1, "unknown")))
  run aFenceAfterTheHandlerIsUnknownTooTest = mbtInit.then(waitsOnOne(1, 1).then(starts(1, 1)).then(finishes(1, 1)).then(lostToTwo).then(unknowns(1, 1)).then(ended(1, "unknown")))
  run aNodeWithNoLeaseRefusesAsFencedTest = mbtInit.then(claims(1).then(sends(1, true)).then(lookups(1)).then(opens(1)).then(evicts(1)).then(lapses(1))
    .then(arrives(1, 1)).then(refusals(1, 1)).then(ended(1, "neverRan")))

  // ---- Budgets ----
  // A handler's message whose open fails, and then one lookup finds the node free.
  run aHandlersMessageFollowsAFreshLookupTest = mbtInit.then(claims(1).then(sends(1, false)).then(lookups(1)).then(lapses(1)).then(openFails(1)).then(lookups(1))
    .then(forcedTransmit(1)).then(hereArrives(1, 1)).then(runs(1, 1)).then(forcedHere(1, 1)).then(ended(1, "ok")))

  run aBudgetRunsOutOnAFullMailboxTest = mbtInit.then(claims(3).then(sendsWithBudget(1)).then(forcedTransmit(1)).then(hereFull(1, 1)).then(forcedHere(1, 1))
    .then(delayEnds(1)).then(forcedTransmit(1)).then(hereFull(1, 2)).then(forcedHere(1, 2))
    .then(delayEnds(1)).then(forcedTransmit(1)).then(hereFull(1, 3)).then(forcedHere(1, 3)).then(ended(1, "neverRan")))

  run aFullMailboxOnAPeerWaitsAndGetsThroughTest = mbtInit.then(claims(1).then(sendsWithBudget(1)).then(lookups(1)).then(opens(1)).then(arrivesFull(1, 1)).then(refusals(1, 1))
    .then(delayEnds(1)).then(forcedTransmit(1)).then(arrives(1, 2)).then(runs(1, 2)).then(replies(1, 2)).then(ended(1, "ok")))

  run aFullMailboxEndsACallerAtOnceTest = mbtInit.then(claims(1).then(sends(1, true)).then(lookups(1)).then(opens(1)).then(arrivesFull(1, 1)).then(refusals(1, 1))
    .then(ended(1, "neverRan")))

  run aFullMailboxEndsAHandlersMessageAtOnceTest = mbtInit.then(claims(1).then(sends(1, false)).then(lookups(1)).then(opens(1)).then(arrivesFull(1, 1)).then(refusals(1, 1))
    .then(ended(1, "neverRan")))

  run aFailedLoadEndsEvenWithABudgetTest = mbtInit.then(sendsWithBudget(1).then(lookups(1)).then(forcedTransmit(1)).then(hereHook(1, 1)).then(forcedHere(1, 1))
    .then(ended(1, "neverRan")))

  run aFailedLoadOnAPeerEndsAtOnceTest = mbtInit.then(roomChanges(3).then(sendsWithBudget(1)).then(lookups(1)).then(forcedTransmit(1)).then(hereArrives(1, 1)).then(forcedHere(1, 1))
    .then(opens(1)).then(arrivesHook(1, 2)).then(refusals(1, 2)).then(ended(1, "neverRan")))

  // ---- Connections ----
  run aFailedOpenLooksUpOnceBeforeAnyErrorTest = mbtInit.then(claims(1).then(sends(1, true)).then(lookups(1)).then(openFails(1)).then(lookups(1)).then(ended(1, "neverRan")))

  run aFailedOpenWithABudgetWaitsTest = mbtInit.then(claims(1).then(sends(1, false)).then(lookups(1)).then(openFails(1)).then(lookups(1)).then(delayEnds(1))
    .then(opens(1)).then(arrives(1, 1)).then(runs(1, 1)).then(replies(1, 1)).then(ended(1, "ok")))

  run aBrokenConnectionIsUnknownAndTheMessageStillRunsTest = mbtInit.then(waitsOnOne(1, 1).then(breaks(1)).then(ended(1, "unknown")).then(runs(1, 1))
    .then(replies(1, 1)).then(all { assert(c(1).outcome == "unknown" and s.handled.get(1) == 1 and s.route == 0), idle }))

  run aFrameLostWithItsConnectionTest = mbtInit.then(claims(1).then(sends(1, true)).then(lookups(1)).then(opens(1)).then(breaks(1)).then(drops(1, 1))
    .then(ended(1, "unknown")))

  run aCrashEndsTheWaitAndARestartTakesAFreshCoreTest = mbtInit.then(waitsOnOne(1, 1).then(crashes(1)).then(ended(1, "unknown")).then(restarts(1))
    .then(sends(2, true)).then(lookups(2)).then(forcedTransmit(2)).then(hereArrives(2, 1)).then(runs(2, 1)).then(forcedHere(2, 1)).then(ended(2, "ok")))

  run aCallersTimeLimitIsUnknownTest = mbtInit.then(waitsOnOne(1, 1).then(limitEnds(1)).then(ended(1, "unknown")).then(runs(1, 1)).then(replies(1, 1))
    .then(all { assert(c(1).outcome == "unknown"), idle }))
}
