// Named runs of storage.qnt: the design's failures, its examples, and one scripted
// failure for each removed rule. A control test PASSES only if the property fires.
module storage_scenarios {
  import storage.* from "./storage"

  run claimOnly(n) = readClaim(n).then(claimCAS(n))
  // Restore from a listing with nothing extra showing up during it.
  run restored(n) = claimOnly(n).then(listStart(n)).then(listFinish(n, Set(), Set()))
  run loaded(n) = restored(n).then(landSending(n)).then(uploadAck(n))
  run saved(n) = shipFile(n, false).then(landSending(n)).then(uploadAck(n))
  run checked(n) = checkStart(n).then(checkRead(n)).then(checkResponse(n))
  run write(n, i) = invoke(n, i, true).then(handle(n, i))
  run replied(n, i) = write(n, i).then(saved(n)).then(checked(n)).then(release(n, i)).then(finishCheck(n))
  run evicted(n) = finalSnapshot(n).then(landSending(n)).then(uploadAck(n)).then(evictFinish(n))
  // Node 1 owns epoch 1 and has replied to message 1.
  run ownerWithReply = init.then(loaded(1)).then(replied(1, 1))

  // ---- The ordinary path ----
  run writeAndReplyTest = ownerWithReply
    .expect(safety and replies == Set(1) and restoreNow == [1])
  run takeoverSeesReplyTest = ownerWithReply.then(loaded(2))
    .expect(safety and s.nodes.get(2).local == [1] and s.files.get(2).get(1).log == [1])
  // The first handler may run while the first snapshot is still uploading, but
  // nothing is released until that snapshot is stored.
  run noCheckBeforeFirstSnapshotTest = init.then(restored(1)).then(write(1, 1)).then(checkStart(1).fail())
  run replyAfterFirstSnapshotTest = init.then(restored(1)).then(write(1, 1))
    .then(landSending(1)).then(uploadAck(1)).then(saved(1)).then(checked(1)).then(release(1, 1))
    .expect(safety and replies == Set(1))
  run snapshotInsideEpochTest = ownerWithReply.then(write(1, 2)).then(saved(1))
    .then(shipFile(1, true)).then(landSending(1)).then(uploadAck(1))
    .expect(safety and s.files.get(1).get(4).snapshot and restoreNow == [1, 2])

  // ---- Failures from the design ----
  // Failure 2: crash after a commit and before its upload. The write is lost and
  // its caller never saw success.
  run f2CrashBeforeUploadTest = ownerWithReply.then(write(1, 2)).then(crash(1)).then(loaded(2))
    .expect(safety and s.nodes.get(2).local == [1] and s.ops.get(2).status == 2)
  // Same, with the upload sent but failing after the crash.
  run f2UploadSentThenDroppedTest = ownerWithReply.then(write(1, 2)).then(shipFile(1, false))
    .then(crash(1)).then(uploadDrop({ epoch: 1, txid: 3, snapshot: false, log: [2] })).then(loaded(2))
    .expect(safety and s.nodes.get(2).local == [1])
  // Failure 3: crash after the upload and before the reply. The write survives.
  run f3CrashAfterUploadTest = ownerWithReply.then(write(1, 2)).then(shipFile(1, false))
    .then(landSending(1)).then(crash(1)).then(loaded(2))
    .expect(safety and s.nodes.get(2).local == [1, 2] and s.ops.get(2).status == 2)
  // A PUT sent before a crash can land after it, and still before the next listing.
  run f3LateLandingAfterCrashTest = ownerWithReply.then(write(1, 2)).then(shipFile(1, false))
    .then(crash(1)).then(uploadLand({ epoch: 1, txid: 3, snapshot: false, log: [2] })).then(loaded(2))
    .expect(safety and s.nodes.get(2).local == [1, 2])
  // Failure 4: a failed upload is retried and the reply waits.
  run f4FailedUploadRetriesTest = ownerWithReply.then(write(1, 2)).then(shipFile(1, false))
    .then(uploadDrop(s.nodes.get(1).sendingFile))
    .then(uploadRetry(1)).then(landSending(1)).then(uploadAck(1)).then(checked(1)).then(release(1, 2))
    .expect(safety and replies == Set(1, 2))
  run f4NotDurableUntilStoredTest = ownerWithReply.then(write(1, 2)).then(shipFile(1, false))
    .then(uploadDrop(s.nodes.get(1).sendingFile)).then(uploadAck(1).fail())
  // Failure 5 and lost responses: the retry stores the same bytes again.
  run f5RetryAfterLostResponseTest = ownerWithReply.then(write(1, 2)).then(shipFile(1, false))
    .then(landSending(1)).then(uploadRetry(1)).then(landSending(1)).then(uploadAck(1))
    .expect(safety and s.sameBytesOK)
  // Failure 6, the design's diagram: node 1 is suspended, node 2 takes over, and
  // node 1's late files land in its old epoch and change nothing.
  run f6ReplacedOwnerKeepsWritingTest = ownerWithReply.then(write(1, 2)).then(pause(1))
    .then(loaded(2)).then(resume(1)).then(saved(1))
    .expect(safety and restoreNow == [1] and s.files.get(1).get(3).log == [2])
    .then(checked(1))
    .expect(safety and s.nodes.get(1).phase == 0 and replies == Set(1))
    .then(loaded(3))
    .expect(safety and s.nodes.get(3).local == [1])
  // Failure 7: the claimant of epoch 2 dies before storing TXID 1. Epoch 2 is
  // skipped, and the restore includes what node 1 uploaded after epoch 2 began.
  run f7NewOwnerDiesTest = ownerWithReply.then(restored(2))
    .then(uploadDrop(s.nodes.get(2).sendingFile)).then(crash(2))
    .then(write(1, 2)).then(saved(1))
    .then(loaded(3))
    .expect(safety and s.nodes.get(3).local == [1, 2] and not(s.files.get(2).get(1).present))
    .then(checked(1))
    .expect(safety and s.nodes.get(1).phase == 0 and s.ops.get(2).status == 2)
  // Failure 7 variant: the dead claimant's snapshot lands late, after the next
  // claimant began its listing and before it finished.
  run f7LateFirstSnapshotTest = ownerWithReply.then(restored(2)).then(crash(2))
    .then(claimOnly(3)).then(listStart(3))
    .then(uploadLand({ epoch: 2, txid: 1, snapshot: true, log: [1] }))
    .then(listFinish(3, Set(), Set()))
    .expect(safety and s.nodes.get(3).local == [1])
  // Failure 8: after power loss the local files are not read, even after a clean
  // eviction.
  run f8PowerLossBlocksReuseTest = ownerWithReply.then(evicted(1)).then(powerLoss(1, 0)).then(start(1))
    .then(claimOnly(1)).then(reuseLocal(1).fail())
  run f8PowerLossForcesRestoreTest = ownerWithReply.then(evicted(1)).then(powerLoss(1, 0)).then(start(1))
    .then(claimOnly(1)).then(listStart(1)).then(listFinish(1, Set(), Set()))
    .expect(safety and s.nodes.get(1).local == [1])

  // ---- Eviction, reuse and handoff ----
  run evictionKeepsOwnerTest = ownerWithReply.then(evicted(1))
    .expect(safety and s.owner == 1 and s.epoch == 1 and s.nodes.get(1).memo == 1)
  run reuseAfterCleanEvictionTest = ownerWithReply.then(evicted(1)).then(claimOnly(1)).then(reuseLocal(1))
    .expect(safety and s.nodes.get(1).local == [1] and s.nodes.get(1).sending == 1)
    .then(landSending(1)).then(uploadAck(1)).then(replied(1, 2))
    .expect(safety and restoreNow == [1, 2])
  // Reuse needs the first snapshot like any other activation: nothing replies first.
  run reuseStillGatedByFirstSnapshotTest = ownerWithReply.then(evicted(1)).then(claimOnly(1)).then(reuseLocal(1))
    .then(write(1, 2)).then(checkStart(1).fail())
  run noReuseAfterAnotherOwnerTest = ownerWithReply.then(evicted(1)).then(loaded(2)).then(replied(2, 2))
    .then(claimOnly(1)).then(reuseLocal(1).fail())
  run restoreAfterAnotherOwnerTest = ownerWithReply.then(evicted(1)).then(loaded(2)).then(replied(2, 2))
    .then(claimOnly(1)).then(listStart(1)).then(listFinish(1, Set(), Set()))
    .expect(safety and s.nodes.get(1).local == [1, 2])
  run noReuseAfterCrashTest = ownerWithReply.then(evicted(1)).then(crash(1)).then(start(1))
    .then(claimOnly(1)).then(reuseLocal(1).fail())
  // Node 1 re-claims after a clean eviction and stalls. Node 2 claims later and
  // saves a change. Node 1's reuse then differs from a restore, and nothing is wrong:
  // like a superseded restore, it can't pass a check and no later restore reads it.
  run supersededReuseIsHarmlessTest = ownerWithReply.then(evicted(1)).then(claimOnly(1)).then(loaded(2))
    .then(write(2, 2)).then(saved(2)).then(reuseLocal(1))
    .expect(safety and s.nodes.get(1).local == [1] and restoreNow == [1, 2])
    .then(landSending(1)).then(uploadAck(1))
    .expect(safety and restoreNow == [1, 2])
    .then(invoke(1, 3, false)).then(handle(1, 3)).then(checked(1))
    .expect(safety and s.nodes.get(1).phase == 0 and replies == Set(1))
  run handoffTest = ownerWithReply.then(finalSnapshot(1)).then(landSending(1)).then(uploadAck(1)).then(handoff(1))
    .expect(safety and s.owner == 0 and s.epoch == 1)
    .then(loaded(2))
    .expect(safety and s.owner == 2 and s.epoch == 2 and s.nodes.get(2).local == [1])

  // A close right after a stored snapshot of every commit stores no other file.
  run closeOnAStoredSnapshotStoresNoFileTest = init.then(loaded(1)).then(finalSnapshot(1))
    .expect(safety and s.puts == Set() and s.nodes.get(1).sending == 0 and not(s.files.get(1).get(2).present))
    .then(evictFinish(1))
    .expect(safety and s.nodes.get(1).memo == 1)
  run closeOnALaterSnapshotStoresNoFileTest = ownerWithReply.then(shipFile(1, true)).then(landSending(1))
    .then(uploadAck(1)).then(finalSnapshot(1))
    .expect(safety and s.puts == Set() and s.nodes.get(1).sending == 0)
    .then(handoff(1)).then(loaded(2))
    .expect(safety and s.nodes.get(2).local == [1])
  run closeOnAChangeFileStoresASnapshotTest = ownerWithReply.then(finalSnapshot(1))
    .expect(safety and s.nodes.get(1).sendingFile == { epoch: 1, txid: 3, snapshot: true, log: [1] })
    .then(evictFinish(1).fail())

  // ---- Restore races ----
  // A file that lands during the listing may be missed. Safe: its reply can't pass.
  run lateFileMissedByListingTest = ownerWithReply.then(write(1, 2)).then(shipFile(1, false))
    .then(claimOnly(2)).then(listStart(2)).then(landSending(1)).then(listFinish(2, Set(), Set()))
    .expect(safety and s.nodes.get(2).local == [1])
    .then(uploadAck(1)).then(checked(1))
    .expect(safety and s.nodes.get(1).phase == 0 and replies == Set(1))
  run lateFileSeenByListingTest = ownerWithReply.then(write(1, 2)).then(shipFile(1, false))
    .then(claimOnly(2)).then(listStart(2)).then(landSending(1)).then(listFinish(2, Set((1, 3)), Set()))
    .expect(safety and s.nodes.get(2).local == [1, 2])
  // A paged listing shows file 4 but missed file 3. The restore stops at the gap.
  run restoreStopsAtGapTest = init.then(loaded(1)).then(write(1, 1)).then(saved(1))
    .then(claimOnly(2)).then(listStart(2))
    .then(write(1, 2)).then(saved(1)).then(write(1, 3)).then(saved(1))
    .then(listFinish(2, Set((1, 4)), Set()))
    .expect(safety and s.nodes.get(2).local == [1])
  // A check that passed BEFORE the claim can deliver its reply AFTER it, because
  // the claimant's listing starts after the claim and so sees the reply's file.
  run delayedCheckTest = ownerWithReply.then(write(1, 2)).then(saved(1)).then(checkStart(1)).then(checkRead(1))
    .then(loaded(2)).then(checkResponse(1)).then(release(1, 2))
    .expect(safety and replies == Set(1, 2) and s.nodes.get(2).local == [1, 2])

  // The case an atomic restore cannot produce. Node 3 lists before epoch 2's first
  // snapshot lands, and picks up epoch 1's file 3 after it. Every atomic read in
  // that window returns [1], yet node 3 gets [1, 2]. This is still safe, because
  // message 2's reply can never pass a check once epoch 2 was claimed.
  run restoreNotEquivalentToAtomicReadTest = ownerWithReply.then(write(1, 2)).then(shipFile(1, false))
    .then(restored(2)).then(claimOnly(3)).then(listStart(3))
    .expect(restoreNow == [1])
    .then(landSending(2))
    .expect(restoreNow == [1])
    .then(uploadLand({ epoch: 1, txid: 3, snapshot: false, log: [2] }))
    .expect(restoreNow == [1])
    .then(listFinish(3, Set((1, 3)), Set()))
    .expect(safety and s.nodes.get(3).local == [1, 2] and restoreNow == [1])
    // Node 3's own first snapshot then wins, and message 2 survives though unreplied.
    .then(landSending(3)).then(uploadAck(3))
    .expect(safety and restoreNow == [1, 2])

  // Why acknowledgedHistorySurvives could not be copied from ownership.qnt. Node 2
  // claims epoch 2 and starts listing. Node 3 claims epoch 3, restores and replies.
  // Node 2's listing then finishes without that reply's change. "Every restore has
  // every earlier reply" is false here, and nothing is wrong: node 2 cannot pass a
  // check, and no later restore reads epoch 2.
  run supersededRestoreMissesNewerReplyTest = init.then(loaded(1)).then(write(1, 1)).then(shipFile(1, false))
    .then(claimOnly(2)).then(listStart(2)).then(loaded(3))
    .then(invoke(3, 2, true)).then(handle(3, 2)).then(saved(3)).then(checked(3)).then(release(3, 2))
    .then(listFinish(2, Set(), Set()))
    .expect(safety and s.ops.get(2).view != s.nodes.get(2).local and restoreNow == s.ops.get(2).view)
    .then(landSending(2)).then(uploadAck(2))
    .expect(safety and restoreNow == s.ops.get(2).view)
    .then(invoke(2, 3, false)).then(handle(2, 3)).then(checked(2))
    .expect(safety and s.nodes.get(2).phase == 0 and replies == Set(2))

  // ---- A claim landing after its sender died ----
  // Node 2 read the record and sent its claim, then died. The claim lands. Node 1 is
  // fenced at its next check, and node 3 reads node 1's history.
  run claimLandsAfterSenderDiedTest = ownerWithReply.then(readClaim(2)).then(crash(2))
    .then(claimLateLand((2, 1)))
    .expect(safety and s.owner == 2 and s.epoch == 2 and not(s.files.get(2).get(1).present))
    .then(write(1, 2)).then(saved(1)).then(checked(1))
    .expect(safety and s.nodes.get(1).phase == 0 and replies == Set(1))
    .then(loaded(3))
    .expect(safety and s.owner == 3 and s.epoch == 3 and s.nodes.get(3).local == [1, 2])
  // The restarted node is a new process. The late claim does not make it an owner.
  run lateClaimDoesNotServeTheRestartedNodeTest = ownerWithReply.then(readClaim(2)).then(crash(2)).then(start(2))
    .then(claimLateLand((2, 1)))
    .expect(safety and s.owner == 2 and s.nodes.get(2).phase == 0)
    .then(invoke(2, 2, false)).then(handle(2, 2).fail())
  // The restarted node's own claim then loses to the late one, and it reads again.
  run lateClaimBeatsTheSameNodesNewClaimTest = ownerWithReply.then(readClaim(2)).then(crash(2)).then(start(2))
    .then(readClaim(2)).then(claimLateLand((2, 1))).then(claimCAS(2).fail())
  run nodeClaimsAgainAfterLosingToItsLateClaimTest = ownerWithReply.then(readClaim(2)).then(crash(2)).then(start(2))
    .then(readClaim(2)).then(claimLateLand((2, 1))).then(retryClaim(2)).then(loaded(2))
    .expect(safety and s.epoch == 3 and s.nodes.get(2).local == [1])
  // A record that moved on makes the late claim fail its condition.
  run lateClaimFailsAfterTheRecordMovedTest = ownerWithReply.then(readClaim(2)).then(crash(2))
    .then(loaded(3)).then(claimLateLand((2, 1)).fail())

  // ---- Guarantee 4 as the design words it ----
  // Node 2 replies at epoch 2. Node 1's late file lands in epoch 1, and a restore
  // that lists afterwards reads epoch 2 and does not see it.
  run repliedEpochBlocksOlderFilesTest = ownerWithReply.then(write(1, 2)).then(shipFile(1, false))
    .then(loaded(2)).then(replied(2, 3)).then(landSending(1))
    .expect(safety and s.files.get(1).get(3).log == [2] and restoreNow == [1, 3])
    .then(loaded(3))
    .expect(safety and s.nodes.get(3).local == [1, 3])

  // ---- Negative controls: removing a rule must make the named property fire ----
  run ctlSkipFirstSnapshotTest = init_SKIP_FIRST_SNAPSHOT.then(restored(1))
    .then(invoke(1, 1, false)).then(handle(1, 1)).then(checked(1)).then(release(1, 1))
    .expect(not(emptyEpochIsHarmless) and not(durableReplies))
  run ctlPreviousEpochOnlyTest = init_PREVIOUS_EPOCH_ONLY.then(loaded(1)).then(replied(1, 1))
    .then(restored(2)).then(uploadDrop(s.nodes.get(2).sendingFile)).then(crash(2))
    .then(restored(3))
    .expect(not(acknowledgedHistorySurvives) and not(repliedChangesSurvive))
  run ctlListBeforeClaimTest = init_LIST_BEFORE_CLAIM.then(loaded(1)).then(readClaim(2))
    .then(replied(1, 1)).then(claimCAS(2)).then(listStart(2)).then(listFinish(2, Set(), Set()))
    .expect(not(acknowledgedHistorySurvives))
  run ctlApplyAcrossGapTest = init_APPLY_ACROSS_GAP.then(loaded(1)).then(write(1, 1)).then(saved(1))
    .then(claimOnly(2)).then(listStart(2))
    .then(write(1, 2)).then(saved(1)).then(write(1, 3)).then(saved(1))
    .then(listFinish(2, Set((1, 4)), Set()))
    .expect(not(restoresNeverSkip) and not(restoredIsRealHistory) and s.nodes.get(2).local == [1, 3])
  run ctlRebuildOnRetryTest = init_REBUILD_ON_RETRY.then(loaded(1)).then(write(1, 1)).then(shipFile(1, false))
    .then(landSending(1)).then(write(1, 2)).then(uploadRetry(1)).then(landSending(1))
    .expect(not(foldersAreWellFormed))
  run ctlUploadOutOfOrderTest = init_UPLOAD_OUT_OF_ORDER.then(loaded(1)).then(write(1, 1))
    .then(shipSkippingTxid(1)).then(landSending(1))
    .expect(not(foldersAreWellFormed))
  run ctlReuseAfterPowerLossTest = init_REUSE_AFTER_POWER_LOSS.then(loaded(1)).then(replied(1, 1)).then(evicted(1))
    .then(powerLoss(1, 0)).then(start(1)).then(claimOnly(1)).then(reuseLocal(1))
    .expect(not(reuseMatchesRestore) and not(acknowledgedHistorySurvives))
  run ctlReuseAfterOtherOwnerTest = init_REUSE_AFTER_OTHER_OWNER.then(loaded(1)).then(finalSnapshot(1)).then(evictFinish(1))
    .then(loaded(2)).then(replied(2, 1)).then(claimOnly(1)).then(reuseLocal(1))
    .expect(not(reuseMatchesRestore) and not(acknowledgedHistorySurvives))
  run ctlDurableEarlyTest = init_DURABLE_EARLY.then(loaded(1)).then(write(1, 1))
    .then(shipFile(1, false)).then(uploadAck(1)).then(checked(1)).then(release(1, 1))
    .expect(not(durableReplies))
  run ctlCheckBeforeDurableTest = init_CHECK_BEFORE_DURABLE.then(loaded(1)).then(write(1, 1))
    .then(checked(1)).then(release(1, 1))
    .expect(not(durableReplies))
  run ctlCloseOnAChangeFileTest = init_CLOSE_ON_A_CHANGE_FILE.then(loaded(1)).then(replied(1, 1))
    .then(finalSnapshot(1))
    .expect(not(closesEndOnASnapshot))
  run ctlSkipCheckTest = init_SKIP_CHECK.then(loaded(1)).then(loaded(2)).then(write(1, 1)).then(saved(1)).then(release(1, 1))
    .expect(not(repliedChangesSurvive))
  // Without the check a stale node's reply diverges from the new owner's.
  run ctlSkipCheckBreaksLinearizableTest = init_SKIP_CHECK.then(loaded(1)).then(loaded(2))
    .then(write(2, 2)).then(saved(2)).then(release(2, 2))
    .then(write(1, 1)).then(saved(1)).then(release(1, 1))
    .expect(not(linearizable) and not(eligibleReplies))
  // Only here can a late file in an old epoch change what a restore returns.
  run ctlLongestEpochWinsTest = init_LONGEST_EPOCH_WINS.then(loaded(1)).then(loaded(2))
    .then(write(1, 1)).then(saved(1))
    .expect(not(oldOwnersCannotChangeState))
  // Epoch 1 has the longer folder, so a restore that lists after epoch 2's reply reads it.
  run ctlLongestEpochBlocksNothingTest = init_LONGEST_EPOCH_WINS.then(loaded(1))
    .then(write(1, 1)).then(saved(1)).then(write(1, 2)).then(saved(1))
    .then(loaded(2)).then(replied(2, 3))
    .then(claimOnly(3)).then(listStart(3)).then(listFinish(3, Set(), Set()))
    .expect(not(repliedEpochBlocksOlder) and not(repliedChangesSurvive))
  // A check that began before a takeover releases a read handled after it. The read
  // misses a change whose reply had already returned.
  run ctlJoinRunningCheckTest = init_JOIN_RUNNING_CHECK.then(loaded(1)).then(write(1, 1)).then(saved(1))
    .then(checkStart(1)).then(checkRead(1))
    .then(loaded(2)).then(replied(2, 2))
    .then(invoke(1, 3, false)).then(handle(1, 3)).then(checkResponse(1)).then(release(1, 3))
    .expect(not(eligibleReplies) and not(linearizable))
  run ctlFirstFileNotSnapshotTest = init_FIRST_FILE_NOT_SNAPSHOT.then(restored(1)).then(landSending(1))
    .expect(not(restoreAlwaysPossible))
  // Deleting an old epoch under a restore that already chose it. A restore that
  // treats the missing file as absent loses replied data; one that restarts on a
  // missing file would not, so this shows the risk rather than the only outcome.
  run ctlDeleteOldEpochsTest = init_DELETE_OLD_EPOCHS.then(loaded(1)).then(replied(1, 1))
    .then(restored(2)).then(claimOnly(3)).then(listStart(3))
    .then(landSending(2)).then(deleteOld).then(listFinish(3, Set(), Set()))
    .expect(not(acknowledgedHistorySurvives))
  // Breaks the design's one S3 assumption, to show it is actually needed.
  run ctlStaleListingTest = init_STALE_LISTING.then(loaded(1)).then(replied(1, 1))
    .then(claimOnly(2)).then(listStart(2)).then(listFinish(2, Set(), Set((1, 2))))
    .expect(not(acknowledgedHistorySurvives))
}
