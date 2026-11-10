// Written paths through Model 2 with decision 7(c). Those under the rules come first, then each switch's damage.
module actor_deploy_7c_scenarios {
  import actor_deploy_7c.* from "./actor_deploy_7c"

  action ok(p: bool): bool = all { assert(p), s' = s }

  // Node `n` is on the new release, the copy of the leases knows it, and it has claimed and saved actor 1.
  run newNodeClaims(n: int): bool = restartPlanned(n, NEWR).then(refreshLeases).then(startSend(1, n, false, false))
    .then(lookup(1)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true)).then(upload(n, 1))
  // Node `n` is new, and has claimed and saved actor 2, the type only the new release has.
  run newNodeClaimsNewType(n: int): bool = restartPlanned(n, NEWR).then(refreshLeases).then(startSend(3, n, false, false))
    .then(lookup(3)).then(arrive(3)).then(claimWrite(3)).then(handler(3, true)).then(upload(n, 2))
  run sendFrom(n: int, budget: bool): bool = startSend(1, n, false, budget).then(lookup(1))
  run oldNodeHoldsActor1(n: int): bool = sendFrom(n, false).then(arrive(1)).then(claimWrite(1)).then(handler(1, true))

  // ---- Under the rules ----
  // With no version, a new node's claim stops nobody. An old node runs the actor next, and nothing refuses.
  run oldNodeRunsWhatANewNodeRanTest = init.then(newNodeClaims(3)).then(restartPlanned(3, OLDR)).then(refreshLeases)
    .then(sendFrom(1, false)).then(ok(s.msgs.get(1).target == 1)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true)).then(upload(1, 1))
    .then(ok(s.rec.get(1).holder == 1 and s.msgs.get(1).refusals == 0 and not(s.erased)))

  // A new node owns the actor, and an old sender's message goes to that live owner.
  run liveNewOwnerServesOldSenderTest = init.then(newNodeClaims(3)).then(sendFrom(1, false))
    .then(ok(s.msgs.get(1).target == 3)).then(arrive(1)).then(handler(1, true))
    .then(ok(s.oldReachedNew))

  // The rollback with an unknown type. A new node holds actor 2 and comes back old while the record names it. It gives the record
  // up, the message goes to the picker, and it runs on the node that can run it.
  run namedNodeWithoutTheTypeGivesUpTest = init.then(restartPlanned(2, NEWR)).then(newNodeClaimsNewType(3))
    .then(crash(3)).then(restartAfterCrash(3, OLDR)).then(refreshLeases)
    .then(startSend(3, 2, false, false)).then(lookup(3)).then(ok(s.msgs.get(3).target == 3)).then(arrive(3))
    .then(ok(s.msgs.get(3).st == "giveup" and s.rec.get(2).holder == 3)).then(giveUpWrite(3))
    .then(ok(s.rec.get(2).holder == 0 and s.msgs.get(3).st == "place" and s.msgs.get(3).refusals == 1 and s.typeGaveUp))
    .then(pick(3, 2)).then(arrive(3)).then(claimWrite(3)).then(handler(3, true))
    .then(ok(s.rec.get(2).holder == 2 and not(s.ranUnknown)))

  // The same give-up reads the record, its node's lease runs out, and a wake's claim lands first. The give-up changes nothing.
  run giveUpLosesToAClaimTest = init.then(restartPlanned(2, NEWR)).then(newNodeClaimsNewType(3))
    .then(setNewTimer(3, 2)).then(upload(3, 2)).then(crash(3)).then(restartAfterCrash(3, OLDR)).then(refreshLeases)
    .then(startSend(3, 2, false, false)).then(lookup(3)).then(arrive(3)).then(ok(s.msgs.get(3).st == "giveup"))
    .then(pause(3)).then(elect(2)).then(scan(2)).then(wakeArrive(2, 2)).then(ok(s.rec.get(2).holder == 2))
    .then(giveUpWrite(3)).then(ok(s.giveUpLost and s.rec.get(2).holder == 2 and s.msgs.get(3).st == "go"))

  // Every node goes back. The actor's timer waits, its entry stays, and nothing runs that the release cannot run.
  run rollbackWithEveryNodeOldKeepsTheEntryTest = init.then(restartPlanned(2, NEWR)).then(newNodeClaimsNewType(3))
    .then(setNewTimer(3, 2)).then(upload(3, 2)).then(restartPlanned(3, OLDR)).then(restartPlanned(2, OLDR)).then(refreshLeases)
    .then(ok(s.entry.get(2) and s.timers.get(2).exists)).then(elect(1)).then(scan(2)).then(wakeArrive(2, 1))
    .then(ok(s.wakeRefused and s.rollbackWakeRefused and s.entry.get(2) and not(s.wakes.get(2).going) and not(s.ranUnknown)))
    // A new node returns, and a later scan's wake reaches it.
    .then(restartPlanned(2, NEWR)).then(refreshLeases).then(scan(2)).then(wakeArrive(2, 2))
    .then(ok(s.wakeTriedAnother and s.wakes.get(2).target == 2)).then(wakeArrive(2, 2))
    .then(ok(s.rec.get(2).holder == 2)).then(fire(2, 2))
    .then(ok(s.timers.get(2).ran and not(s.entry.get(2)) and s.wakeRanLater))

  // A15. An old scanner finds a due wake for a type it lacks. It refuses, and the same scan tries a node that can run it.
  run oldScannerHandsAWakeToANewNodeTest = init.then(restartPlanned(1, NEWR)).then(newNodeClaimsNewType(3))
    .then(setNewTimer(3, 2)).then(upload(3, 2)).then(restartPlanned(3, NEWR)).then(elect(2)).then(scan(2))
    .then(ok(s.wakes.get(2).target == 2)).then(wakeArrive(2, 1))
    .then(ok(s.wakeRefused and s.entry.get(2) and s.wakes.get(2).target == 1)).then(wakeArrive(2, 1))
    .then(ok(s.rec.get(2).holder == 1))

  // A live old owner lacks a new message. The sender waits out its budget, and the owner stays.
  run liveOldOwnerMakesSenderWaitTest = init.then(oldNodeHoldsActor1(1))
    .then(restartPlanned(3, NEWR)).then(refreshLeases)
    .then(startSend(2, 3, true, true)).then(lookup(2)).then(ok(s.msgs.get(2).target == 1))
    .then(arrive(2)).then(ok(s.msgs.get(2).st == "backoff" and s.msgs.get(2).refusals == 0))
    .then(backoffEnd(2)).then(lookup(2)).then(arrive(2))
    .then(ok(s.msgs.get(2).st == "ended" and s.budgetEnded and s.rec.get(1).holder == 1 and not(s.endedOwner) and not(s.msgs.get(2).everRan)))

  // With no budget the same refusal ends at once, as never-ran.
  run liveOldOwnerEndsASendWithNoBudgetTest = init.then(oldNodeHoldsActor1(1))
    .then(restartPlanned(3, NEWR)).then(refreshLeases)
    .then(startSend(2, 3, true, false)).then(lookup(2)).then(arrive(2))
    .then(ok(s.msgs.get(2).st == "ended" and not(s.msgs.get(2).everRan)))

  // The owner upgrades during the wait, and the message runs.
  run ownerUpgradesDuringTheWaitTest = init.then(oldNodeHoldsActor1(1))
    .then(restartPlanned(3, NEWR)).then(refreshLeases)
    .then(startSend(1, 3, true, true)).then(lookup(1)).then(arrive(1))
    .then(restartPlanned(1, NEWR)).then(refreshLeases).then(backoffEnd(1)).then(lookup(1)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true))
    .then(ok(s.msgs.get(1).everRan and not(s.ranUnknown)))

  // A new message at an old node with the actor free is CannotRun, and it goes to the picker.
  run newMessageAtOldNodeGoesToPickerTest = init.then(restartPlanned(3, NEWR)).then(refreshLeases)
    .then(startSend(1, 3, true, false)).then(useRoute(1, 1)).then(arrive(1))
    .then(ok(s.msgs.get(1).st == "place" and s.msgs.get(1).refusals == 1 and s.rec.get(1).holder == 0))
    .then(pick(1, 3)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true))
    .then(ok(s.rec.get(1).holder == 3 and not(s.ranUnknown)))

  // A new type from a full new sender. The picker's filter leaves only the other new node, though an old one has room.
  run filterSkipsANodeWithoutTheTypeTest = init.then(restartPlanned(1, NEWR)).then(restartPlanned(2, NEWR)).then(fill(1)).then(refreshLeases)
    .then(startSend(3, 1, false, false)).then(lookup(3)).then(arrive(3)).then(ok(s.msgs.get(3).st == "place"))
    .then(ok(roomSet(s, s.msgs.get(3), 2) == Set(2))).then(pick(3, 2)).then(arrive(3)).then(claimWrite(3)).then(handler(3, true))
    .then(ok(s.rec.get(2).holder == 2))

  // Ending one. The copy of the leases shows no node with the type. A client ends, and nothing else refused it.
  run noCapableNodeEndsAClientTest = init.then(restartPlanned(1, NEWR)).then(fill(1))
    .then(startSend(3, 1, false, false)).then(lookup(3)).then(arrive(3)).then(ok(s.msgs.get(3).st == "place"))
    .then(pickNone(3)).then(ok(s.msgs.get(3).st == "ended" and s.noneEnded))
  // A send with a budget waits, reads the copy again, and runs on a node that has appeared.
  run noCapableNodeWaitsWithABudgetTest = init.then(restartPlanned(1, NEWR)).then(fill(1))
    .then(startSend(3, 1, false, true)).then(lookup(3)).then(arrive(3)).then(pickNone(3))
    .then(ok(s.msgs.get(3).st == "backoff" and s.noneWaited))
    .then(restartPlanned(2, NEWR)).then(refreshLeases).then(backoffEnd(3)).then(lookup(3)).then(pick(3, 2)).then(arrive(3)).then(claimWrite(3)).then(handler(3, true))
    .then(ok(s.rec.get(2).holder == 2))
  // Ending two. Capable nodes all show no room, so the message may wait on one.
  run capableNodesShowingNoRoomMayWaitTest = init.then(restartPlanned(1, NEWR)).then(restartPlanned(2, NEWR)).then(fill(1)).then(fill(2)).then(refreshLeases)
    .then(startSend(3, 1, false, false)).then(lookup(3)).then(arrive(3)).then(pick(3, 2))
    .then(ok(s.showedNoRoom and s.msgs.get(3).mayWait)).then(arrive(3)).then(ok(s.msgs.get(3).st == "room" and s.roomWaited))
  // Ending three. A stale copy showed room, and every capable node has refused for lack of it. The last send may wait.
  run everyCapableNodeRefusedForRoomTest = init.then(restartPlanned(1, NEWR)).then(restartPlanned(2, NEWR)).then(refreshLeases).then(fill(1)).then(fill(2))
    .then(startSend(3, 1, false, false)).then(lookup(3)).then(arrive(3)).then(pick(3, 2)).then(arrive(3))
    .then(ok(s.msgs.get(3).refusals == 2 and s.msgs.get(3).st == "place" and roomSet(s, s.msgs.get(3), 2) == Set()))
    .then(pick(3, 2)).then(ok(s.allRefusedRoom and s.msgs.get(3).mayWait))

  // A stale copy costs a refusal, and the send then reaches the capable node.
  run staleCopyCostsOneRefusalTest = init.then(restartPlanned(1, NEWR)).then(restartPlanned(2, NEWR)).then(refreshLeases)
    .then(restartPlanned(2, OLDR)).then(restartPlanned(3, NEWR))
    .then(startSend(3, 1, false, false)).then(useRoute(3, 2)).then(arrive(3))
    .then(ok(s.staleRefused and s.msgs.get(3).st == "place" and s.msgs.get(3).refusals == 1))

  // A timer's payload this release does not know is set again, with its retries unspent, and a new node runs it.
  run oldNodeSetsAnUnknownTimerAgainTest = init.then(newNodeClaims(3)).then(setNewTimer(3, 1)).then(upload(3, 1)).then(restartPlanned(3, OLDR)).then(refreshLeases)
    .then(oldNodeHoldsActor1(1)).then(fire(1, 1))
    .then(ok(s.timers.get(1).exists and s.timers.get(1).postponed and s.timers.get(1).retries == TIMER_RETRIES and not(s.timerLost)))
    .then(restartPlanned(2, NEWR)).then(refreshLeases).then(restartPlanned(1, OLDR))
    .then(startSend(1, 2, false, false)).then(lookup(1)).then(arrive(1)).then(claimWrite(1)).then(fire(2, 1))
    .then(ok(s.timers.get(1).ran))

  // A stated limit. An old node holds an actor whose timer it cannot name, with a new node running. The timer is set again, and the
  // old node keeps the actor: a wake that reaches it is taken, and nothing moves the actor to the node that could run it.
  run newPayloadWaitsWhileAnOldNodeHoldsTheActorTest = init.then(newNodeClaims(3)).then(setNewTimer(3, 1)).then(upload(3, 1)).then(restartPlanned(3, NEWR))
    .then(oldNodeHoldsActor1(1)).then(fire(1, 1)).then(elect(2)).then(scan(1))
    .then(ok(s.wakes.get(1).target == 1)).then(wakeArrive(1, 1))
    .then(ok(s.rec.get(1).holder == 1 and s.timers.get(1).exists and not(s.timers.get(1).ran) and s.nodes.get(3).release == NEWR))

  // A crash leaves the lease live, so a dead node is named until the lease runs out.
  run deadNodeIsNamedUntilItsLeaseRunsOutTest = init.then(newNodeClaims(3)).then(crash(3))
    .then(sendFrom(1, false)).then(ok(s.msgs.get(1).target == 3)).then(arrive(1))
    .then(ok(s.msgs.get(1).st == "ended"))
    .then(expire(3)).then(sendFrom(1, false)).then(ok(s.msgs.get(1).target == 1))

  // ---- The risk 7(c) accepts ----
  // Under the rules this path erases nothing, because no release writes what another lacks.
  run theRuleKeptErasesNothingTest = init.then(newNodeClaims(3)).then(restartPlanned(3, OLDR)).then(oldNodeHoldsActor1(1)).then(upload(1, 1))
    .then(ok(not(s.erased)))
  // The rule broken: the new release saves a field, the old one loads it and saves. Nothing refused, and the field is gone.
  run theRuleBrokenErasesSilentlyTest = init_RULE_BROKEN.then(newNodeClaims(3)).then(ok(s.newField.get(1))).then(restartPlanned(3, OLDR)).then(refreshLeases)
    .then(oldNodeHoldsActor1(1)).then(upload(1, 1))
    .then(ok(s.erased and not(s.newField.get(1)) and s.erasedAfterNoRefusal and s.msgs.get(1).everRan and not(s.ranUnknown) and not(s.ranRefused)))

  // ---- Each switch's damage ----
  run damageClaimNoConditionTest = init_CLAIM_NO_CONDITION.then(restartPlanned(3, NEWR)).then(refreshLeases)
    .then(startSend(1, 1, false, false)).then(lookup(1)).then(arrive(1))
    .then(startSend(2, 3, false, false)).then(lookup(2)).then(arrive(2)).then(claimWrite(2))
    .then(claimWrite(1)).then(ok(not(writesFollowTheirRead) and s.rec.get(1).holder == 1))
  run damageLateFileCountsTest = init_LATE_FILE_COUNTS.then(oldNodeHoldsActor1(1))
    .then(restartPlanned(3, NEWR)).then(refreshLeases).then(pause(1))
    .then(startSend(2, 3, false, false)).then(lookup(2)).then(arrive(2)).then(claimWrite(2)).then(handler(2, true)).then(upload(3, 1))
    .then(upload(1, 1)).then(ok(not(lateFilesDoNotCount)))
  run damageKeepRecordTest = init_KEEP_RECORD_AFTER_REFUSAL.then(restartPlanned(2, NEWR)).then(newNodeClaimsNewType(3))
    .then(crash(3)).then(restartAfterCrash(3, OLDR)).then(refreshLeases)
    .then(startSend(3, 2, false, false)).then(lookup(3)).then(arrive(3))
    .then(ok(s.rec.get(2).holder == 3 and s.msgs.get(3).st == "place"))
  run damagePickIgnoresTypeTest = init_PICK_IGNORES_TYPE.then(restartPlanned(1, NEWR)).then(restartPlanned(2, NEWR)).then(fill(1)).then(refreshLeases)
    .then(startSend(3, 1, false, false)).then(lookup(3)).then(arrive(3)).then(pick(3, 3)).then(arrive(3))
    .then(ok(s.msgs.get(3).refusals == 2))
  run damageOneReasonPlaceTest = init_ONE_REASON_PLACE.then(oldNodeHoldsActor1(1))
    .then(restartPlanned(3, NEWR)).then(refreshLeases)
    .then(startSend(1, 3, true, true)).then(lookup(1)).then(arrive(1))
    .then(ok(s.msgs.get(1).refusals == 1 and s.msgs.get(1).st == "place"))
  run damageDispatchUnknownMessageTest = init_DISPATCH_UNKNOWN_MESSAGE.then(oldNodeHoldsActor1(1))
    .then(restartPlanned(3, NEWR)).then(refreshLeases)
    .then(startSend(1, 3, true, false)).then(lookup(1)).then(arrive(1)).then(handler(1, true))
    .then(ok(s.ranUnknown))
  run damageClaimUnknownTypeTest = init_CLAIM_UNKNOWN_TYPE.then(restartPlanned(1, NEWR)).then(startSend(3, 1, false, false))
    .then(useRoute(3, 2)).then(arrive(3)).then(claimWrite(3)).then(handler(3, true)).then(ok(s.ranUnknown))
}
