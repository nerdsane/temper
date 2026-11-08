// Named runs of storage_pipeline.qnt. A control test PASSES only if the property fires.
module storage_pipeline_scenarios {
  import storage_pipeline.* from "./storage_pipeline"

  run committed(t) = begin(t).then(commit)
  run capture(asSnapshot) = capturerAcquire.then(capturePass(asSnapshot))
  run nextPass(asSnapshot) = capturerRelease.then(capture(asSnapshot))
  // The epoch's first snapshot is built and confirmed durable.
  run started = init.then(capture(true)).then(uploadStart(1)).then(uploadLand(1)).then(uploadAck)
  run uploaded(t) = uploadStart(t).then(uploadLand(t)).then(uploadAck)

  // The design's "A write, step by step": commit, capture, upload, durable, release.
  run writeStepByStepTest = started.then(committed(1)).then(nextPass(false)).then(uploaded(2)).then(bind).then(release)
    .expect(safety and s.msgs.get(1).status == 3 and s.msgs.get(1).bound == 2 and s.confirmed == 2)
  // The design's "Three messages": a read shares deposit 1's file, and deposit 2,
  // which commits while file 2 is in flight, goes into file 3.
  run threeMessagesTest = started.then(committed(1)).then(handleRead).then(nextPass(false)).then(uploadStart(2))
    .then(committed(3)).then(uploadLand(2)).then(uploadAck)
    .then(bind).then(bind).then(release).then(release)
    .expect(safety and s.msgs.get(READ).view == [1] and s.msgs.get(READ).bound == 2 and s.msgs.get(3).status == 1)
    .then(nextPass(false)).then(uploaded(3)).then(bind).then(release)
    .expect(safety and s.msgs.get(3).status == 3 and s.msgs.get(3).bound == 3)
  // A reply cannot be released before its file is durable, or even bound before
  // its commit is in a file.
  run noBindBeforeCaptureTest = started.then(committed(1)).then(bind.fail())
  run noReleaseBeforeDurableTest = started.then(committed(1)).then(nextPass(false)).then(bind).then(release.fail())
  run releaseAfterDurableTest = started.then(committed(1)).then(nextPass(false)).then(bind).then(uploaded(2)).then(release)
    .expect(safety)
  // Commits between two passes share one file.
  run batchedCommitsTest = started.then(committed(1)).then(committed(2)).then(nextPass(false))
    .expect(safety and s.files[1].commits == [1, 2] and s.files[1].pages == Map(1 -> 1, 2 -> 2))
  run snapshotMatchesReplayTest = started.then(committed(1)).then(nextPass(false)).then(committed(2)).then(nextPass(true))
    .expect(safety and s.files[2].snapshot and s.files[2].pages == Map(1 -> 1, 2 -> 2))
  // Failure 1: rollback after a spill. Nothing from the transaction reaches a file.
  run f1NothingToCaptureAfterSpillTest = started.then(begin(1)).then(spill).then(capturerRelease).then(capturerAcquire)
    .then(capturePass(false).fail())
  run f1RollbackAfterSpillTest = started.then(begin(1)).then(spill).then(rollback)
    .then(committed(2)).then(nextPass(false))
    .expect(safety and s.files[1].commits == [2] and s.files[1].pages == Map(1 -> NO_PAGE, 2 -> 2))
  // The capturer stops at the last commit mark even when spilled frames follow.
  run spilledFramesNotCapturedTest = started.then(committed(2)).then(begin(1)).then(spill).then(nextPass(false))
    .expect(safety and s.files[1].commits == [2] and s.captured == 1 and s.wal.length() == 2)
  run f1CrashWhileHandlerRunsTest = started.then(begin(1)).then(spill).then(crash)
    .expect(safety and s.commitLog == [])
  // Failure 2: crash after the commit and before the upload.
  run f2CrashBeforeUploadTest = started.then(committed(1)).then(nextPass(false)).then(bind).then(crash)
    .expect(safety and s.confirmed == 1 and s.msgs.get(1).status == 2)
  // Failure 4 and 5: a failed upload leaves nothing, and the retry succeeds.
  run f4FailedUploadRetriesTest = started.then(committed(1)).then(nextPass(false)).then(uploadStart(2)).then(uploadFail(2))
    .then(uploadGiveUp).then(uploaded(2))
    .expect(safety and s.confirmed == 2)
  run f4NotDurableUntilStoredTest = started.then(committed(1)).then(nextPass(false)).then(uploadStart(2)).then(uploadFail(2))
    .then(uploadAck.fail())
  run lostResponseRetriesTest = started.then(committed(1)).then(nextPass(false)).then(uploadStart(2)).then(uploadLand(2))
    .then(uploadGiveUp).then(uploaded(2))
    .expect(safety and s.confirmed == 2)
  // A PUT in flight at a crash can still land.
  run lateLandingAfterCrashTest = started.then(committed(1)).then(nextPass(false)).then(uploadStart(2)).then(crash).then(uploadLand(2))
    .expect(safety and s.bucket == Set(1, 2) and s.confirmed == 1)
  // A checkpoint stops at the reader, so an uncopied commit stays in the WAL and
  // the WAL cannot reset.
  run checkpointHeldByReaderTest = started.then(committed(1)).then(capturerRelease).then(capturerAcquire)
    .then(committed(3)).then(capturePass(false)).then(checkpoint)
    .expect(safety and s.backfilled == 2 and s.wal.length() == 4)
    .then(walReset.fail())
  // The capturer does not checkpoint in the gap between read transactions.
  run noCheckpointWithoutReaderTest = started.then(committed(1)).then(capturerRelease).then(checkpoint.fail())
  // A checkpoint and reset, with the capturer finding its place in the new WAL.
  run checkpointThenResetTest = started.then(committed(1)).then(nextPass(false)).then(checkpoint)
    .then(capturerRelease).then(capturerAcquire)
    .expect(s.reader == 0)
    .then(walReset).then(committed(2))
    .expect(safety and s.gen == 1)
    .then(nextPass(false))
    .expect(safety and s.files[2].commits == [2] and s.captured == 1)

  // ---- Negative controls ----
  run ctlReadUncommittedTest = init_READ_UNCOMMITTED.then(begin(1)).then(spill).then(capture(true))
    .expect(not(filesHoldWholeTransactions))
  run ctlCheckpointUncopiedTest = init_CHECKPOINT_UNCOPIED.then(committed(1)).then(checkpoint).then(walReset)
    .expect(not(everyCommitCaptured))
  run ctlIgnoreWalResetTest = init_IGNORE_WAL_RESET.then(committed(1)).then(capture(true)).then(checkpoint)
    .then(capturerRelease).then(capturerAcquire).then(walReset).then(capturerRelease)
    .then(committed(2)).then(capturerAcquire)
    .expect(not(everyCommitCaptured))
  run ctlMergeOldestTest = init_MERGE_OLDEST.then(capture(true)).then(capturerRelease)
    .then(committed(1)).then(committed(2)).then(capture(false))
    .expect(not(filesHoldWholeTransactions))
  run ctlAckEarlyTest = init_ACK_EARLY.then(capture(true)).then(uploadStart(1)).then(uploadAck)
    .expect(not(durableIsHonest))
  run ctlOutOfOrderTest = init_OUT_OF_ORDER.then(capture(true)).then(capturerRelease)
    .then(committed(1)).then(capture(false)).then(uploadStart(2)).then(uploadLand(2))
    .expect(not(bucketHasNoGaps))
  run ctlSnapshotFromDbTest = init_SNAPSHOT_FROM_DB.then(capture(true)).then(capturerRelease)
    .then(committed(1)).then(capture(true))
    .expect(not(replayMatchesCommits) and not(filesHoldWholeTransactions))
  // The race: the capturer has fixed its mark, commit 2 lands, and its reply is
  // bound to the file about to be built, which will not contain it.
  run ctlGuessTxidTest = init_GUESS_TXID.then(capture(true)).then(capturerRelease)
    .then(committed(1)).then(bind).then(capturerAcquire).then(committed(2)).then(bind).then(capturePass(false))
    .expect(not(repliesCoverTheirChanges))
}
