// Written paths through the rolling deploy model. Those under the rules come first, then each switch's damage.
module actor_deploy_scenarios {
  import actor_deploy.* from "./actor_deploy"

  action ok(p: bool): bool = all { assert(p), s' = s }

  // Node `n` is on the new release, the copy of the leases knows it, and it has claimed and saved actor 1.
  run newNodeClaims(n: int): bool = restartPlanned(n, NEWR).then(refreshLeases).then(startSend(1, n, false, false))
    .then(lookup(1)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true)).then(upload(n, 1))
  // The same, under OPTION_E: the upload writes the record too.
  run sendFrom(n: int, budget: bool): bool = startSend(1, n, false, budget).then(lookup(1))

  // ---- Under the rules ----
  run claimRaisesTheVersionTest = init.then(newNodeClaims(3))
    .then(ok(s.rec.get(1).version == NEWR and s.rec.get(1).holder == 3 and s.newField.get(1)))

  // A new node owns the actor, and an old sender's message goes to that live owner.
  run liveNewOwnerServesOldSenderTest = init.then(newNodeClaims(3)).then(sendFrom(1, false))
    .then(ok(s.msgs.get(1).target == 3)).then(arrive(1)).then(handler(1, true))
    .then(ok(s.oldReachedNew and not(s.erased)))

  // A planned restart hands off and keeps the version. An old sender skips itself and finds the new node.
  run handoffKeepsVersionAndOldSenderFindsNewNodeTest = init.then(newNodeClaims(3)).then(restartPlanned(3, NEWR))
    .then(ok(s.rec.get(1).holder == 0 and s.rec.get(1).version == NEWR))
    .then(sendFrom(1, false)).then(ok(s.msgs.get(1).st == "place" and s.msgs.get(1).refusals == 0))
    .then(pick(1, 3)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true))
    .then(ok(s.rec.get(1).holder == 3 and not(s.erased)))

  // A new node claims, crashes and returns on the old release while another new node runs.
  // The record names the refusing node, so it gives the record up, and the message runs elsewhere.
  run refusingNamedNodeGivesUpTest = init.then(restartPlanned(2, NEWR)).then(newNodeClaims(3))
    .then(crash(3)).then(restartAfterCrash(3, OLDR)).then(refreshLeases)
    .then(sendFrom(1, false)).then(ok(s.msgs.get(1).target == 3)).then(arrive(1))
    .then(ok(s.msgs.get(1).st == "giveup")).then(giveUpWrite(1))
    .then(ok(s.rec.get(1).holder == 0 and s.rec.get(1).version == NEWR and s.msgs.get(1).st == "place"))
    .then(pick(1, 2)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true))
    .then(ok(s.rec.get(1).holder == 2 and not(s.erased)))

  // A rollback with every node old. Every message ends as never-ran, and nothing is erased.
  run rollbackRefusesEverywhereTest = init.then(newNodeClaims(3)).then(restartPlanned(3, OLDR)).then(refreshLeases)
    .then(sendFrom(1, false)).then(pickNone(1))
    .then(ok(s.msgs.get(1).st == "ended" and s.rollbackEnded and not(s.erased) and s.rec.get(1).version == NEWR))

  // A new node claims and dies with nothing saved. Old nodes still refuse it, which is the cost decision 7 names.
  run claimWithNothingSavedStillRefusesTest = init.then(restartPlanned(3, NEWR)).then(refreshLeases)
    .then(startSend(1, 3, false, false)).then(lookup(1)).then(arrive(1)).then(claimWrite(1))
    .then(restartPlanned(3, OLDR)).then(refreshLeases)
    .then(ok(s.rec.get(1).version == NEWR and not(s.newField.get(1))))
    .then(sendFrom(1, false)).then(pickNone(1))
    .then(ok(s.msgs.get(1).st == "ended" and s.rollbackEnded))

  // An old node reads the record, a new node claims and hands off, and the old node's conditional claim loses.
  run claimLosesToANewerWriterTest = init.then(restartPlanned(3, NEWR)).then(refreshLeases)
    .then(startSend(1, 1, false, false)).then(lookup(1)).then(arrive(1))
    .then(ok(s.msgs.get(1).st == "claim"))
    .then(startSend(2, 3, false, false)).then(lookup(2)).then(arrive(2)).then(claimWrite(2)).then(handler(2, true)).then(upload(3, 1))
    .then(restartPlanned(3, NEWR))
    .then(claimWrite(1)).then(ok(s.claimLost and s.msgs.get(1).st == "go"))
    .then(arrive(1)).then(ok(s.msgs.get(1).st == "place"))
    .then(ok(not(s.erased) and s.rec.get(1).version == NEWR))

  // A live old owner lacks a new message. The sender waits out its budget and the owner stays.
  run liveOldOwnerMakesSenderWaitTest = init.then(sendFrom(1, false)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true))
    .then(restartPlanned(3, NEWR)).then(refreshLeases)
    .then(startSend(1, 3, true, true)).then(lookup(1)).then(ok(s.msgs.get(1).target == 1))
    .then(arrive(1)).then(ok(s.msgs.get(1).st == "backoff" and s.msgs.get(1).refusals == 0))
    .then(backoffEnd(1)).then(lookup(1)).then(arrive(1))
    .then(ok(s.msgs.get(1).st == "ended" and s.budgetEnded and s.rec.get(1).holder == 1 and not(s.endedOwner)))

  // With no budget the same refusal ends at once, as never-ran.
  run liveOldOwnerEndsASendWithNoBudgetTest = init.then(sendFrom(1, false)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true))
    .then(restartPlanned(3, NEWR)).then(refreshLeases)
    .then(startSend(2, 3, true, false)).then(lookup(2)).then(arrive(2))
    .then(ok(s.msgs.get(2).st == "ended" and not(s.msgs.get(2).everRan)))

  // A new message at an old node with the actor free is CannotRun, and it goes to the picker.
  run newMessageAtOldNodeGoesToPickerTest = init.then(restartPlanned(3, NEWR)).then(refreshLeases)
    .then(startSend(1, 3, true, false)).then(useRoute(1, 1)).then(arrive(1))
    .then(ok(s.msgs.get(1).st == "place" and s.msgs.get(1).refusals == 1 and s.msgs.get(1).known == -1))
    .then(reread(1)).then(pick(1, 3)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true))
    .then(ok(s.rec.get(1).holder == 3 and not(s.ranUnknown)))

  // A copy of the leases that is out of date costs a refusal, and the send then reaches the capable node.
  run staleCopyCostsOneRefusalTest = init.then(restartPlanned(2, NEWR)).then(newNodeClaims(3))
    .then(restartPlanned(2, OLDR)).then(restartPlanned(3, NEWR))
    .then(sendFrom(1, false)).then(ok(s.msgs.get(1).st == "place")).then(pick(1, 2)).then(arrive(1))
    .then(ok(s.staleRefused and s.msgs.get(1).st == "place" and s.msgs.get(1).refusals == 1))
    .then(pick(1, 3)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true))
    .then(ok(s.rec.get(1).holder == 3 and not(s.erased)))

  // A crash leaves the lease live, so a dead node is named until the lease runs out.
  run deadNodeIsNamedUntilItsLeaseRunsOutTest = init.then(newNodeClaims(3)).then(crash(3))
    .then(sendFrom(1, false)).then(ok(s.msgs.get(1).target == 3)).then(arrive(1))
    .then(ok(s.msgs.get(1).st == "ended"))
    .then(expire(3)).then(sendFrom(1, false)).then(ok(s.msgs.get(1).st == "place"))

  // Stated limit one. The sender's node is full, and old nodes do not know the new message, so the limit runs out.
  run newMessageCanUseUpTheLimitTest = init.then(restartPlanned(3, NEWR)).then(refreshLeases)
    .then(startSend(1, 3, true, false)).then(useRoute(1, 1)).then(arrive(1)).then(reread(1)).then(pick(1, 2)).then(arrive(1))
    .then(ok(s.msgs.get(1).refusals == 2))

  // A zombie: a node keeps running after its lease ran out. A new node claims, and the zombie's late file does not count.
  run lateFileFromAnOldOwnerDoesNotCountTest = init.then(sendFrom(1, false)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true))
    .then(restartPlanned(3, NEWR)).then(refreshLeases)
    .then(pause(1))
    .then(startSend(2, 3, false, false)).then(lookup(2)).then(arrive(2)).then(claimWrite(2)).then(handler(2, true)).then(upload(3, 1))
    .then(upload(1, 1)).then(ok(s.zombieFile and not(s.erased) and s.newField.get(1)))

  // ---- Each switch's damage ----
  run damageNoVersionCheckTest = init_NO_VERSION_CHECK.then(newNodeClaims(3)).then(restartPlanned(3, OLDR))
    .then(sendFrom(1, false)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true)).then(upload(1, 1))
    .then(ok(s.erased))
  run damageHandoffDropsVersionTest = init_HANDOFF_DROPS_VERSION.then(newNodeClaims(3)).then(restartPlanned(3, OLDR))
    .then(ok(not(versionNeverFalls)))
    .then(sendFrom(1, false)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true)).then(upload(1, 1))
    .then(ok(s.erased))
  run damageGiveUpDropsVersionTest = init_GIVEUP_DROPS_VERSION.then(newNodeClaims(3)).then(crash(3)).then(restartAfterCrash(3, OLDR))
    .then(sendFrom(1, false)).then(arrive(1)).then(giveUpWrite(1))
    .then(ok(not(versionNeverFalls)))
  run damageClaimDoesNotRaiseTest = init_CLAIM_DOES_NOT_RAISE.then(newNodeClaims(3)).then(restartPlanned(3, OLDR))
    .then(sendFrom(1, false)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true)).then(upload(1, 1))
    .then(ok(s.erased))
  // The check passed on a read that a newer claim has since overtaken. Only the condition on the write stops it.
  run damageClaimNoConditionTest = init_CLAIM_NO_CONDITION.then(restartPlanned(3, NEWR)).then(refreshLeases)
    .then(startSend(1, 1, false, false)).then(lookup(1)).then(arrive(1))
    .then(startSend(2, 3, false, false)).then(lookup(2)).then(arrive(2)).then(claimWrite(2)).then(handler(2, true)).then(upload(3, 1))
    .then(restartPlanned(3, NEWR))
    .then(claimWrite(1)).then(ok(not(versionNeverFalls)))
    .then(handler(1, true)).then(upload(1, 1)).then(ok(s.erased))
  run damageLateFileCountsTest = init_LATE_FILE_COUNTS.then(sendFrom(1, false)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true))
    .then(restartPlanned(3, NEWR)).then(refreshLeases).then(pause(1))
    .then(startSend(2, 3, false, false)).then(lookup(2)).then(arrive(2)).then(claimWrite(2)).then(handler(2, true)).then(upload(3, 1))
    .then(upload(1, 1)).then(ok(s.erased))
  run damageKeepRecordTest = init_KEEP_RECORD_AFTER_REFUSAL.then(restartPlanned(2, NEWR)).then(newNodeClaims(3))
    .then(crash(3)).then(restartAfterCrash(3, OLDR)).then(refreshLeases)
    .then(sendFrom(1, false)).then(arrive(1))
    .then(ok(s.rec.get(1).holder == 3 and s.msgs.get(1).st == "place"))
  run damageSkipEvenIfNamedTest = init_SKIP_EVEN_IF_NAMED.then(restartPlanned(2, NEWR)).then(newNodeClaims(3))
    .then(crash(3)).then(restartAfterCrash(3, OLDR)).then(refreshLeases)
    .then(startSend(1, 3, false, false)).then(lookup(1)).then(ok(s.msgs.get(1).st == "place"))
  run damagePickIgnoresVersionTest = init_PICK_IGNORES_VERSION.then(newNodeClaims(3)).then(restartPlanned(3, NEWR))
    .then(sendFrom(1, false)).then(pick(1, 2)).then(arrive(1)).then(ok(s.msgs.get(1).refusals == 1))
  run damageOneReasonWaitTest = init_ONE_REASON_WAIT.then(newNodeClaims(3)).then(restartPlanned(3, NEWR))
    .then(startSend(1, 1, false, false)).then(lookup(1)).then(ok(s.msgs.get(1).st == "place"))
  run damageOneReasonPlaceTest = init_ONE_REASON_PLACE.then(sendFrom(1, false)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true))
    .then(restartPlanned(3, NEWR)).then(refreshLeases)
    .then(startSend(1, 3, true, true)).then(lookup(1)).then(arrive(1))
    .then(ok(s.msgs.get(1).refusals == 1 and s.msgs.get(1).st == "place"))
  run damageDispatchUnknownMessageTest = init_DISPATCH_UNKNOWN_MESSAGE.then(sendFrom(1, false)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true))
    .then(restartPlanned(3, NEWR)).then(refreshLeases)
    .then(startSend(1, 3, true, false)).then(lookup(1)).then(arrive(1)).then(handler(1, true))
    .then(ok(s.ranUnknown))

  // The override erases, and the record stays raised, so a node without it still refuses.
  run overrideErasesAndStaysRaisedTest = init_OVERRIDE.then(newNodeClaims(3)).then(restartPlanned(3, OLDR)).then(refreshLeases)
    .then(sendFrom(1, false)).then(ok(s.msgs.get(1).target == 1)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true)).then(upload(1, 1))
    .then(ok(s.erased and s.rec.get(1).version == NEWR and s.rec.get(1).holder == 1))
    .then(restartPlanned(1, OLDR))
    .then(startSend(2, 2, false, false)).then(lookup(2)).then(ok(s.msgs.get(2).st == "place"))
    .then(ok(s.rec.get(1).version == NEWR))

  // ---- Option (e) ----
  // A new node that only read the actor leaves it free to return to an old node.
  run optionELeavesAReadOnlyActorFreeTest = init_OPTION_E.then(restartPlanned(3, NEWR)).then(refreshLeases)
    .then(startSend(1, 3, false, false)).then(lookup(1)).then(arrive(1)).then(claimWrite(1)).then(handler(1, false))
    .then(ok(s.rec.get(1).version == OLDR)).then(restartPlanned(3, OLDR))
    .then(sendFrom(1, false)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true)).then(upload(1, 1))
    .then(ok(not(s.erased) and s.rec.get(1).holder == 1))
  // The other order loses the field: the file lands, the node dies before it raises, and an old node erases it.
  run optionEUploadFirstErasesTest = init_E_UPLOAD_FIRST.then(restartPlanned(3, NEWR)).then(refreshLeases).then(startSend(1, 3, false, false))
    .then(lookup(1)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true)).then(upload(3, 1))
    .then(ok(s.newField.get(1) and s.rec.get(1).version == OLDR))
    .then(restartPlanned(3, OLDR)).then(sendFrom(1, false)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true)).then(upload(1, 1))
    .then(ok(s.erased))
  // Its first upload raises the version, so an old node then refuses as it does under (a).
  run optionERaisesAtTheFirstUploadTest = init_OPTION_E.then(restartPlanned(3, NEWR)).then(refreshLeases).then(startSend(1, 3, false, false))
    .then(lookup(1)).then(arrive(1)).then(claimWrite(1)).then(handler(1, true))
    .then(ok(s.rec.get(1).version == OLDR)).then(raiseVersion(3, 1)).then(upload(3, 1))
    .then(ok(s.rec.get(1).version == NEWR and s.rec.get(1).holder == 3 and s.newField.get(1)))
    .then(restartPlanned(3, OLDR)).then(refreshLeases)
    .then(sendFrom(1, false)).then(pickNone(1)).then(ok(s.msgs.get(1).st == "ended" and not(s.erased)))
}
