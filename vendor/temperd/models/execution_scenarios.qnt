// One scripted run for each design failure and each rule removal.
module execution_scenarios {
  import execution.* from "./execution"

  action hold = all { s' = s }
  // Actor 1 loaded and ready at epoch 1, its first snapshot stored.
  run ready = init.then(accept(1, true, false)).then(beginLoad(1)).then(claimWon(1)).then(restored(1))
    .then(snapshotLand(1)).then(built(1))
  run readyMut(name) = initMut(name).then(accept(1, true, false)).then(beginLoad(1)).then(claimWon(1)).then(restored(1))
    .then(snapshotLand(1)).then(built(1))
  run ok1 = startHandler(1).then(handlerWrite(1)).then(handlerWrite(1)).then(returnOk(1)).then(commit(1))
  run save1 = captureStart(1).then(captureDone(1)).then(uploadLand(1))
  run gateAll = checkStart(1).then(checkRead(1)).then(checkResponse(1))

  run happyPathTest = ready.then(ok1).then(save1).then(gateAll)
    .then(all { m(1).status == "released", m(1).view == [1, 1], s.history.get(1) == [1, 1], safety, s' = s })

  // Three messages, step by step: the read and deposit 1 share a batch, deposit 2 waits.
  run threeMessagesTest = init.then(accept(1, true, false)).then(accept(2, false, false))
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1)).then(built(1))
    .then(ok1).then(captureStart(1)).then(captureDone(1))
    .then(startHandler(1)).then(returnOk(1)).then(commit(1)).then(accept(3, true, false))
    .then(startHandler(1)).then(handlerWrite(1)).then(handlerWrite(1)).then(returnOk(1)).then(commit(1))
    .then(uploadLand(1)).then(gateAll)
    .then(all { m(1).status == "released", m(2).status == "released", m(3).status == "held", x(1).releasedOrder == [1, 2], safety, s' = s })
    .then(save1).then(gateAll)
    .then(all { m(3).status == "released", x(1).releasedOrder == [1, 2, 3], safety, s' = s })

  // G1: the next message waits while a handler awaits an outside call.
  run handlerAwaitBlocksNextTest = init.then(accept(1, true, false)).then(accept(2, true, false))
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1)).then(built(1))
    .then(startHandler(1)).then(handlerWrite(1)).then(awaitStart(1))
    .then(startHandler(1).fail())

  // F1: an error rolls back, goes through the gate, and the instance is rebuilt.
  run f1HandlerErrorTest = ready.then(startHandler(1)).then(handlerWrite(1)).then(returnFail(1)).then(rollback(1))
    .then(all { x(1).stage == "rebuilding", m(1).status == "held", not(m(1).ok), x(1).saved == [], safety, s' = s })
    .then(rebuilt(1)).then(gateAll)
    .then(all { m(1).status == "released", not(m(1).ok), safety, s' = s })

  // F3: past its time limit, a handler is cancelled at its next await.
  run f3DeadlineAtAwaitTest = ready.then(startHandler(1)).then(handlerWrite(1)).then(deadline(1)).then(awaitStart(1))
    .then(cancelTaken(1)).then(rollback(1))
    .then(all { x(1).saved == [], safety, s' = s })

  // An error's text can show a change that is not saved, so the error waits behind the upload.
  run errorWaitsForEarlierUploadTest = init.then(accept(1, true, false)).then(accept(2, false, false))
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1)).then(built(1))
    .then(ok1).then(startHandler(1)).then(returnFail(1)).then(rollback(1)).then(rebuilt(1))
    .then(save1).then(gateAll)
    .then(all { x(1).releasedOrder == [1, 2], safety, s' = s })

  run errorHeldBehindUploadTest = init.then(accept(1, true, false)).then(accept(2, false, false))
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1)).then(built(1))
    .then(ok1).then(startHandler(1)).then(returnFail(1)).then(rollback(1)).then(rebuilt(1))
    .then(checkStart(1).fail())

  // F6: a failed check fails held work, refuses waiting messages, and a resend is safe.
  run f6CheckFailsTest = init.then(accept(1, true, true)).then(accept(2, true, false))
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1)).then(built(1))
    .then(startHandler(1)).then(handlerSend(1)).then(handlerWrite(1)).then(handlerWrite(1)).then(returnOk(1)).then(commit(1))
    .then(save1).then(steal(1)).then(gateAll)
    .then(all { m(1).status == "error", m(2).status == "refused", s.sent == Set(), x(1).stage == "unloaded", safety, s' = s })
    .then(resend(2)).then(accept(2, true, false)).then(all { m(2).status == "queued", safety, s' = s })

  // F7 with F6: a handler that blocks its thread outlives its activation. The next load waits for it.
  run blockedHandlerHoldsReloadTest = ready.then(startHandler(1)).then(handlerWrite(1)).then(blockStart(1))
    .then(steal(1)).then(leaseStop).then(rejoin).then(accept(2, true, false))
    .then(all { x(1).zombie, m(1).status == "error", m(2).status == "queued", safety, s' = s })
    .then(zombieGone(1)).then(beginLoad(1)).then(all { safety, s' = s })
  run blockedHandlerRefusesReloadTest = ready.then(startHandler(1)).then(handlerWrite(1)).then(blockStart(1))
    .then(steal(1)).then(leaseStop).then(rejoin).then(accept(2, true, false))
    .then(beginLoad(1).fail())

  // A message that arrives while the final snapshot uploads starts the next load.
  run messageDuringCloseTest = ready.then(ok1).then(save1).then(gateAll).then(closeStart(1)).then(accept(2, true, false))
    .then(closeFinish(1))
    .then(all { x(1).stage == "waiting", x(1).mailbox == [2], not(x(1).instance), safety, s' = s })
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1))
    .then(all { x(1).saved == [1, 1], x(1).epoch == 2, safety, s' = s })

  // F5: a crash loses held replies; uploaded changes survive and the rest do not.
  run f5CrashLosesHeldTest = ready.then(ok1).then(crash)
    .then(all { m(1).status == "lost", s.history.get(1) == [], safety, s' = s })

  // F8 and capacity: a full mailbox refuses, and a node at its limit makes the message wait.
  run f8MailboxFullTest = init.then(accept(1, true, false)).then(accept(2, true, false)).then(accept(3, true, false))
    .then(all { x(1).mailbox == [1, 2], m(3).status == "refused", m(3).ran == 0, safety, s' = s })
  // G3: a handler that returns OK past its limit still counts as failed.
  run okPastLimitFailsTest = ready.then(startHandler(1)).then(handlerWrite(1)).then(handlerWrite(1)).then(deadline(1)).then(returnOk(1))
    .then(commit(1).fail())
  run okPastLimitRollsBackTest = ready.then(startHandler(1)).then(handlerWrite(1)).then(handlerWrite(1)).then(deadline(1)).then(returnOk(1)).then(rollback(1))
    .then(all { m(1).status == "held", not(m(1).ok), x(1).saved == [], safety, s' = s })
  // A failed rebuild refuses the mailbox and holds the actor until its error has left.
  run failedRebuildKeepsErrorTest = init.then(accept(1, true, false)).then(accept(2, true, false))
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1)).then(built(1))
    .then(startHandler(1)).then(returnFail(1)).then(rollback(1)).then(buildFailed(1))
    .then(all { m(1).status == "held", m(2).status == "refused", x(1).stage == "closing", safety, s' = s })
    .then(closeFinish(1).fail())
  run failedRebuildThenCloseTest = init.then(accept(1, true, false)).then(accept(2, true, false))
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1)).then(built(1))
    .then(startHandler(1)).then(returnFail(1)).then(rollback(1)).then(buildFailed(1)).then(gateAll).then(closeFinish(1))
    .then(all { m(1).status == "released", not(m(1).ok), x(1).stage == "unloaded", safety, s' = s })
  // A fence with a commit in flight: the reload waits until that work has ended.
  run fenceDuringCommitWaitsTest = ready.then(startHandler(1)).then(handlerWrite(1)).then(handlerWrite(1)).then(returnOk(1)).then(leaseStop).then(rejoin)
    .then(all { m(1).status == "error", x(1).zombie, safety, s' = s })
    .then(accept(2, true, false)).then(beginLoad(1).fail())
  // A fence during an install: same rule.
  run fenceDuringInstallWaitsTest = init.then(accept(1, true, false)).then(beginLoad(1)).then(claimWon(1)).then(leaseStop).then(rejoin)
    .then(all { m(1).status == "refused", x(1).zombie, safety, s' = s })
    .then(zombieGone(1)).then(accept(2, true, false)).then(beginLoad(1))
    .then(all { x(1).stage == "claiming", safety, s' = s })
  run capacityWaitsThenRefusesTest = ready.then(accept(4, true, false)).then(beginLoad(2)).then(claimWon(2)).then(restored(2)).then(built(2))
    .then(accept(5, true, false)).then(noRoom(3))
    .then(all { m(5).status == "refused", m(5).ran == 0, safety, s' = s })

  run capacityBlocksLoadTest = ready.then(accept(4, true, false)).then(beginLoad(2)).then(claimWon(2)).then(restored(2)).then(built(2))
    .then(accept(5, true, false)).then(beginLoad(3).fail())

  run shutdownRefusesWaitingTest = init.then(accept(1, true, false)).then(accept(2, true, false))
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1)).then(built(1))
    .then(ok1).then(shutdown)
    .then(all { m(2).status == "refused", safety, s' = s })


  // ---- The log limit ----
  // Two commits with nothing copied put the log over its limit, and the next handler waits.
  run twoCommits = init.then(accept(1, true, false)).then(accept(2, true, false))
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1)).then(built(1))
    .then(ok1).then(startHandler(1)).then(handlerWrite(1)).then(handlerWrite(1)).then(returnOk(1)).then(commit(1))
    .then(accept(3, true, false))
  run logLimitHoldsNextHandlerTest = twoCommits
    .then(all { x(1).log == 4, safety, s' = s })
    .then(startHandler(1).fail())
  // A commit may land during a capture, so that capture does not make the log resettable.
  run commitDuringCaptureStillHoldsTest = init.then(accept(1, true, false)).then(accept(2, true, false))
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1)).then(built(1))
    .then(ok1).then(startHandler(1)).then(captureStart(1)).then(handlerWrite(1)).then(handlerWrite(1)).then(returnOk(1)).then(commit(1)).then(captureDone(1))
    .then(all { x(1).shipped == 2, x(1).saved.length() == 4, safety, s' = s })
    .then(checkpoint(1).fail())
  // Copy everything, checkpoint, and the handler may start. Its commit starts the log over.
  run logResetLetsHandlerStartTest = twoCommits.then(captureStart(1)).then(captureDone(1))
    .then(checkpoint(1))
    .then(all { x(1).resettable, safety, s' = s })
    .then(startHandler(1)).then(handlerWrite(1)).then(handlerWrite(1)).then(returnOk(1)).then(commit(1))
    .then(all { x(1).log == 2, not(x(1).resettable), x(1).saved.length() == 6, safety, s' = s })
  run checkpointOnceTest = twoCommits.then(captureStart(1)).then(captureDone(1))
    .then(all { x(1).shipped == 4, s' = s })
    .then(checkpoint(1))
    .then(checkpoint(1).fail())

  // ---- Captures ----
  // A fence with a capture in flight on a ready actor: the capture is leftover work.
  run fenceDuringCaptureWaitsTest = ready.then(ok1).then(captureStart(1)).then(leaseStop).then(rejoin)
    .then(all { x(1).zombie, m(1).status == "error", safety, s' = s })
    .then(accept(2, true, false)).then(beginLoad(1).fail())
  run closeWaitsForCaptureTest = ready.then(ok1).then(captureStart(1)).then(closeStart(1).fail())

  // ---- A failed activation hook ----
  // A message that arrives after a failed hook waits in the mailbox like any message
  // during closing, and starts the next load.
  run messageAfterFailedHookWaitsTest = init.then(accept(1, true, false)).then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1))
    .then(buildFailed(1))
    .then(all { m(1).status == "refused", m(1).ran == 0, x(1).stage == "closing", safety, s' = s })
    .then(accept(2, true, false))
    .then(all { x(1).mailbox == [2], m(2).status == "queued", safety, s' = s })
    .then(closeFinish(1))
    .then(all { x(1).stage == "waiting", x(1).mailbox == [2], safety, s' = s })

  // ---- Lost claim ----
  run lostClaimRefusesWaitingTest = init.then(accept(1, true, false)).then(accept(2, true, false)).then(beginLoad(1)).then(claimRouted(1))
    .then(all { m(1).status == "refused", m(2).status == "refused", x(1).stage == "unloaded", safety, s' = s })

  // ---- Rule removals. Each must violate the property it names. ----
  action violates(p: bool): bool = all { not(p), s' = s }

  run ctlReentrantTest = initMut("REENTRANT").then(accept(1, true, false)).then(accept(2, true, false))
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1)).then(built(1))
    .then(startHandler(1)).then(handlerWrite(1)).then(awaitStart(1)).then(startHandler(1))
    .then(handlerWrite(1)).then(handlerWrite(1)).then(returnOk(1)).then(commit(1))
    .then(violates(wholeMessages and everyMessageAccounted))
  run ctlReentrantOverlapTest = initMut("REENTRANT").then(accept(1, true, false)).then(accept(2, true, false))
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1)).then(built(1))
    .then(startHandler(1)).then(awaitStart(1)).then(startHandler(1))
    .then(violates(oneHandlerAtATime))
  run ctlCommitOnFailureTest = readyMut("COMMIT_ON_FAILURE").then(startHandler(1)).then(handlerWrite(1)).then(returnFail(1)).then(rollback(1))
    .then(violates(wholeMessages))
  run ctlSkipRebuildTest = initMut("SKIP_REBUILD").then(accept(1, true, false)).then(accept(2, false, false))
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1)).then(built(1))
    .then(startHandler(1)).then(handlerWrite(1)).then(returnFail(1)).then(rollback(1)).then(startHandler(1))
    .then(violates(instanceMatchesSaved))
  run ctlKeepFailedSendsTest = initMut("KEEP_FAILED_SENDS").then(accept(1, false, true)).then(beginLoad(1)).then(claimWon(1)).then(restored(1))
    .then(snapshotLand(1)).then(built(1)).then(startHandler(1)).then(handlerSend(1)).then(returnFail(1)).then(rollback(1)).then(rebuilt(1)).then(gateAll)
    .then(violates(failedSendsDropped))
  run ctlErrorSkipsGateTest = initMut("ERROR_SKIPS_GATE").then(accept(1, true, false)).then(accept(2, false, false))
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1)).then(built(1))
    .then(ok1).then(startHandler(1)).then(returnFail(1)).then(rollback(1))
    .then(violates(releasedIsSaved))
  run ctlReleaseBeforeDurableTest = readyMut("RELEASE_BEFORE_DURABLE").then(ok1).then(gateAll)
    .then(violates(releasedIsSaved))
  run ctlSkipCheckTest = readyMut("SKIP_CHECK").then(ok1).then(steal(1)).then(save1).then(gateAll)
    .then(violates(releasedIsSaved))
  run ctlSendEarlyTest = initMut("SEND_EARLY").then(accept(1, true, true)).then(beginLoad(1)).then(claimWon(1)).then(restored(1))
    .then(snapshotLand(1)).then(built(1)).then(startHandler(1)).then(handlerSend(1)).then(handlerWrite(1)).then(handlerWrite(1)).then(returnOk(1)).then(commit(1))
    .then(violates(sendsLeaveWithChange))
  run ctlGateReorderTest = initMut("GATE_REORDER").then(accept(1, true, false)).then(accept(2, false, false))
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1)).then(built(1))
    .then(ok1).then(startHandler(1)).then(returnOk(1)).then(commit(1)).then(save1).then(gateAll)
    .then(violates(gateKeepsOrder))
  run ctlEvictWithHeldTest = readyMut("EVICT_WITH_HELD").then(ok1).then(closeStart(1)).then(closeFinish(1))
    .then(violates(everyMessageAccounted))
  run ctlEvictWithMailboxTest = initMut("EVICT_WITH_MAILBOX").then(accept(1, true, false)).then(accept(2, true, false))
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1)).then(built(1))
    .then(closeStart(1)).then(closeFinish(1))
    .then(violates(everyMessageAccounted))
  run ctlKeepInstanceTest = readyMut("KEEP_INSTANCE").then(ok1).then(save1).then(gateAll).then(closeStart(1)).then(closeFinish(1))
    .then(violates(idleUsesNothing))
  run ctlNoMailboxLimitTest = initMut("NO_MAILBOX_LIMIT").then(accept(1, true, false)).then(accept(2, true, false)).then(accept(3, true, false))
    .then(violates(mailboxBounded))
  run ctlNoLoadedLimitTest = readyMut("NO_LOADED_LIMIT").then(accept(4, true, false)).then(beginLoad(2)).then(claimWon(2)).then(restored(2)).then(built(2))
    .then(accept(5, true, false)).then(beginLoad(3))
    .then(violates(loadedBounded))
  run ctlNoLoadingLimitTest = initMut("NO_LOADING_LIMIT").then(accept(1, true, false)).then(accept(4, true, false)).then(beginLoad(1)).then(beginLoad(2))
    .then(violates(loadingBounded))
  // Actor 1 runs its activation hook, and actor 2's load still starts under a limit of one place.
  run hookLeavesLoadRoomTest = init.then(accept(1, true, false)).then(beginLoad(1)).then(claimWon(1)).then(restored(1))
    .then(accept(4, true, false)).then(beginLoad(2))
    .then(all { x(1).stage == "building", x(2).stage == "claiming", safety, s' = s })
  run ctlHookHoldsPlaceTest = initMut("HOOK_HOLDS_PLACE").then(accept(1, true, false)).then(beginLoad(1)).then(claimWon(1)).then(restored(1))
    .then(accept(4, true, false)).then(violates(hookLeavesLoadRoom)).then(beginLoad(2).fail())
  // A wake loads actor 2 with no message and it becomes ready.
  run wakeLoadsTest = init.then(wake(2)).then(beginLoad(2)).then(claimWon(2)).then(restored(2)).then(built(2))
    .then(all { x(2).stage == "ready", x(2).woke, not(witnessWakeLoaded), safety, s' = s })
  // Actor 2's wake holds the one place wakes may take, so actor 3's wake waits, and actor 1's message still loads.
  run wakeLeavesRoomTest = init.then(wake(2)).then(beginLoad(2)).then(claimWon(2)).then(restored(2)).then(wake(3))
    .then(all { not(mayBegin(3)), s' = s }).then(accept(1, true, false)).then(beginLoad(1))
    .then(all { x(1).stage == "claiming", x(2).stage == "building", x(3).stage == "waiting", safety, s' = s })
  run ctlWakesTakeAllTest = initMut("WAKES_TAKE_ALL").then(wake(2)).then(beginLoad(2)).then(claimWon(2))
    .then(restored(2)).then(wake(3)).then(beginLoad(3)).then(accept(1, true, false))
    .then(violates(askedLoadHasRoom)).then(beginLoad(1).fail())
  // Actor 2 was woken first, and actor 3's message loads before it.
  run messagesLoadFirstTest = init.then(wake(2)).then(accept(5, true, false)).then(all { not(mayBegin(2)), s' = s })
    .then(beginLoad(3)).then(all { x(3).stage == "claiming", x(2).stage == "waiting", safety, s' = s })
  run ctlWakesGoFirstTest = initMut("WAKES_GO_FIRST").then(wake(2)).then(accept(5, true, false))
    .then(violates(messagesLoadFirst)).then(beginLoad(2))
  run ctlRefuseRanMessageTest = readyMut("REFUSE_RAN_MESSAGE").then(startHandler(1)).then(leaseStop).then(rejoin)
    .then(violates(refusedNeverRan))
  run ctlRefuseRanRunsTwiceTest = readyMut("REFUSE_RAN_MESSAGE").then(startHandler(1)).then(leaseStop).then(rejoin)
    .then(zombieGone(1)).then(resend(1)).then(accept(1, true, false)).then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(built(1)).then(startHandler(1))
    .then(violates(atMostOnce))
  run twoCommitsMut(name) = initMut(name).then(accept(1, true, false)).then(accept(2, true, false))
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1)).then(built(1))
    .then(ok1).then(startHandler(1)).then(handlerWrite(1)).then(handlerWrite(1)).then(returnOk(1)).then(commit(1))
    .then(accept(3, true, false))
  run ctlNoLogLimitTest = twoCommitsMut("NO_LOG_LIMIT")
    .then(startHandler(1)).then(handlerWrite(1)).then(handlerWrite(1)).then(returnOk(1)).then(commit(1))
    .then(violates(logBounded))
  run ctlJoinRunningCheckTest = initMut("JOIN_RUNNING_CHECK").then(accept(1, true, false)).then(accept(2, true, false))
    .then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(snapshotLand(1)).then(built(1))
    .then(ok1).then(save1).then(checkStart(1)).then(startHandler(1)).then(handlerWrite(1)).then(handlerWrite(1)).then(returnOk(1)).then(commit(1))
    .then(checkRead(1)).then(checkResponse(1))
    .then(violates(releasedIsSaved))
  run ctlRouteDropsMailboxTest = initMut("ROUTE_DROPS_MAILBOX").then(accept(1, true, false)).then(beginLoad(1)).then(claimRouted(1))
    .then(violates(everyMessageAccounted))
  run ctlReloadOverZombieTest = readyMut("RELOAD_OVER_ZOMBIE").then(startHandler(1)).then(blockStart(1)).then(leaseStop).then(rejoin)
    .then(accept(2, true, false)).then(beginLoad(1)).then(claimWon(1)).then(restored(1)).then(built(1)).then(startHandler(1))
    .then(violates(oneHandlerAtATime))
}
