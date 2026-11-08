// Named runs of the entry protocol and of each rule removal.
module timer_entries_scenarios {
  import timer_entries.* from "./timer_entries"

  // Node n claims and restores, and the epoch's first snapshot lands.
  run load(n) = claim(n).then(restore(n)).then(snapshotLand(n))
  // Commit, file, check, release.
  run saveAndCheck(n) = commit(n).then(capture(n)).then(uploadLand(n))
    .then(checkStart(n)).then(checkRead(n)).then(checkResponse(n))
  run saved(n) = capture(n).then(uploadLand(n)).then(checkStart(n)).then(checkRead(n)).then(checkResponse(n))

  // ---- The protocol ----
  run setTimerSavesEntryFirstTest = init.then(load(1)).then(setTimer(1, 1, 2))
    .expect(s.puts == Set(1))
    .then(commit(1)).fail()
  run timerStepByStepTest = init.then(load(1)).then(setTimer(1, 1, 2)).then(putLand(1)).then(saveAndCheck(1))
    .expect(safety and s.bucket == Set(1) and restorable.current == 1 and s.released == Set(1))
    .then(unload(1)).then(tick).then(tick).then(load(1)).then(fire(1, 1)).then(saveAndCheck(1))
    .expect(safety and restorable.current == 0 and s.dels == Set(1))
    .then(delLand(1)).expect(safety and s.bucket == Set())
  run laterDeadlineWritesNothingTest = init.then(load(1)).then(setTimer(1, 1, 2)).then(putLand(1)).then(saveAndCheck(1))
    .then(setTimer(1, 2, 3)).expect(s.puts == Set() and s.nextId == 2)
    .then(saveAndCheck(1)).expect(safety)
  run earlierDeadlineWritesEntryTest = init.then(load(1)).then(setTimer(1, 1, 3)).then(putLand(1)).then(saveAndCheck(1))
    .then(setTimer(1, 2, 1)).expect(s.puts == Set(2)).then(putLand(2)).then(saveAndCheck(1))
    .expect(safety and restorable.current == 2 and s.dels == Set(1))
  run cancelLastTimerClearsEntryTest = init.then(load(1)).then(setTimer(1, 1, 2)).then(putLand(1)).then(saveAndCheck(1))
    .then(cancelTimer(1, 1)).then(saveAndCheck(1))
    .expect(safety and restorable.current == 0 and s.dels == Set(1))
  run replaceWithLaterWakesEarlyThenMovesTest = init.then(load(1)).then(setTimer(1, 1, 1)).then(putLand(1)).then(saveAndCheck(1))
    .then(setTimer(1, 1, 3)).then(saveAndCheck(1)).then(tick).then(reconcile(1)).then(putLand(2)).then(saveAndCheck(1))
    .expect(safety and restorable.current == 2 and s.dels == Set(1))

  // F1: the crash comes after the entry and before the reply, so the caller gets an error.
  run f1CrashAfterEntryBeforeFileTest = init.then(load(1)).then(setTimer(1, 1, 2)).then(putLand(1)).then(commit(1)).then(crash(1))
    .expect(safety and earliest(restorable.timers) == 0)
    .then(load(2)).expect(safety and lastOf(i(2).local).current == 0)
  run f1CrashAfterFileBeforeReplyTest = init.then(load(1)).then(setTimer(1, 1, 2)).then(putLand(1)).then(commit(1)).then(capture(1)).then(uploadLand(1)).then(crash(1))
    .expect(safety and earliest(restorable.timers) == 2 and s.released == Set())
  // The crash comes before the entry is stored, and its PUT lands afterwards. The timer was never
  // saved, so the entry wakes the actor once and gets retired.
  run f1CrashBeforeEntryStoredTest = init.then(load(1)).then(setTimer(1, 1, 2)).then(crash(1)).then(putLand(1))
    .expect(safety and earliest(restorable.timers) == 0 and s.bucket == Set(1))
    .then(load(2)).then(tick).then(tick).then(wakeStale(2, 1)).expect(s.dels == Set())
    .then(checkStart(2)).then(checkRead(2)).then(checkResponse(2)).expect(safety and s.dels == Set(1))
    .then(delLand(1)).expect(safety and s.bucket == Set())
  // A file still in the network when its sender died can land later, and the timer it holds still has its entry.
  run lateFileKeepsItsEntryTest = init.then(load(1)).then(setTimer(1, 1, 2)).then(putLand(1)).then(commit(1)).then(capture(1)).then(crash(1))
    .expect(safety and earliest(restorable.timers) == 0 and s.late.size() == 1)
    .then(claim(2)).then(restore(2)).then(tick).then(tick)
    .then(lateLandAny).expect(safety and s.lateChanged and earliest(restorable.timers) == 2 and s.bucket == Set(1))
  run lateLandAny = { nondet f = s.late.oneOf() lateLand(f) }
  // After a firing, an entry that still covers the next timer stays through that commit.
  run fireKeepsCoveringEntryTest = init.then(load(1)).then(setTimer(1, 1, 1)).then(putLand(1)).then(commit(1)).then(setTimer(1, 2, 3)).then(commit(1))
    .then(tick).then(fire(1, 1)).expect(s.puts == Set() and i(1).open.entry == 0 and i(1).open.deletes == Set())
    .then(saveAndCheck(1)).expect(safety and restorable.current == 1 and s.dels == Set())
  // F2: another node takes over, keeps the entry, fires the timer and retires the entry after its check.
  run f2TakeoverKeepsEntryTest = init.then(load(1)).then(setTimer(1, 1, 3)).then(putLand(1)).then(saveAndCheck(1)).then(crash(1))
    .then(load(2)).expect(safety and lastOf(i(2).local).current == 1 and s.puts == Set() and s.dels == Set() and s.bucket == Set(1))
    .then(tick).then(tick).then(tick).then(fire(2, 1)).then(saveAndCheck(2))
    .expect(safety and restorable.current == 0 and s.dels == Set(1))
  // F6: the actor moves, and its entry stays where it is with nothing written.
  run f6MoveLeavesEntryInPlaceTest = init.then(load(1)).then(setTimer(1, 1, 3)).then(putLand(1)).then(saveAndCheck(1)).then(unload(1))
    .then(load(2)).expect(safety and s.bucket == Set(1) and s.puts == Set() and s.dels == Set() and lastOf(i(2).local).current == 1)
  run f6NoReconcileAfterMoveTest = init.then(load(1)).then(setTimer(1, 1, 3)).then(putLand(1)).then(saveAndCheck(1)).then(unload(1))
    .then(load(2)).then(reconcile(2)).fail()
  // A replaced owner fires the timer and saves a file, and its failed check keeps the entry the new owner relies on.
  run replacedOwnerKeepsKeptEntryTest = init.then(load(1)).then(setTimer(1, 1, 1)).then(putLand(1)).then(saveAndCheck(1))
    .then(load(2)).then(tick).then(fire(1, 1)).then(saveAndCheck(1))
    .expect(safety and s.dels == Set() and s.bucket == Set(1) and i(1).phase == "none")
  // A paused owner's change is fenced, and it deletes nothing.
  run fencedOwnerDeletesNothingTest = init.then(load(1)).then(setTimer(1, 1, 2)).then(putLand(1)).then(saveAndCheck(1))
    .then(setTimer(1, 1, 1)).then(putLand(2))
    .then(load(2))
    .then(commit(1)).then(capture(1)).then(uploadLand(1)).then(checkStart(1)).then(checkRead(1)).then(checkResponse(1))
    .expect(safety and s.dels == Set() and s.bucket.contains(1))
  // A wake-up from an entry no longer named ends with its deletion, after a check.
  run staleEntryCleanedAfterCheckTest = init.then(load(1)).then(setTimer(1, 1, 3)).then(putLand(1)).then(rollback(1))
    .expect(s.dels == Set(1)).then(delLost(1))
    .then(tick).then(tick).then(wakeStale(1, 1)).expect(s.dels == Set())
    .then(checkStart(1)).then(checkRead(1)).then(checkResponse(1)).expect(safety and s.dels == Set(1))
  run lateDeleteOfStaleEntryIsHarmlessTest = init.then(load(1)).then(setTimer(1, 1, 3)).then(putLand(1)).then(rollback(1))
    .then(setTimer(1, 1, 3)).then(putLand(2)).then(saveAndCheck(1)).then(delLand(1))
    .expect(safety and s.bucket == Set(2))

  // ---- Rule removals. Each ends at a state where its property is false. ----
  // The design's wording: the entry goes out while the file uploads. A crash leaves a saved
  // timer with no entry, and the reply never left, so nothing is wrong with the reply gate.
  run ctlEntryWithFileTest = initMut("ENTRY_WITH_FILE").then(load(1)).then(setTimer(1, 1, 2))
    .then(commit(1)).then(capture(1)).then(uploadLand(1)).then(putLost(1)).then(crash(1))
    .expect(not(entryCoversEveryTimer) and s.released == Set())
  run ctlSkipEntryOnEarlierTest = initMut("SKIP_ENTRY_ON_EARLIER").then(load(1)).then(setTimer(1, 1, 3)).then(putLand(1)).then(saveAndCheck(1))
    .then(setTimer(1, 2, 1)).then(saveAndCheck(1)).expect(not(entryCoversEveryTimer))
  run ctlEntryRoundsUpTest = initMut("ENTRY_ROUNDS_UP").then(load(1)).then(setTimer(1, 1, 3)).then(putLand(1)).then(saveAndCheck(1))
    .expect(not(entryCoversEveryTimer))
  // The move to the next timer's entry deletes the old one at commit, and a crash undoes the commit.
  run ctlDeleteAtCommitTest = initMut("DELETE_AT_COMMIT").then(load(1)).then(setTimer(1, 1, 1)).then(putLand(1)).then(commit(1))
    .then(setTimer(1, 2, 3)).then(commit(1)).then(capture(1)).then(uploadLand(1))
    .then(tick).then(fire(1, 1)).then(commit(1)).then(reconcile(1)).then(putLand(2)).then(commit(1)).then(delLand(1)).then(crash(1))
    .expect(not(entryCoversEveryTimer))
  // The design's wording: delete once the change is saved. A saved file in a replaced epoch does not count.
  run ctlDeleteWhenSavedLateFileTest = initMut("DELETE_WHEN_SAVED").then(load(1)).then(setTimer(1, 1, 1)).then(putLand(1)).then(saveAndCheck(1))
    .then(load(2)).then(tick)
    .then(fire(1, 1)).then(commit(1)).then(capture(1)).then(uploadLand(1)).then(delLand(1))
    .expect(not(entryCoversEveryTimer))
  run ctlWakeDeletesAtOnceTest = initMut("WAKE_DELETES_AT_ONCE").then(load(1)).then(setTimer(1, 1, 1)).then(putLand(1)).then(saveAndCheck(1))
    .then(tick).then(fire(1, 1)).then(setTimerAfterFire).then(wakeStale(1, 1)).then(delLand(1)).then(crash(1))
    .expect(not(entryCoversEveryTimer))
  run setTimerAfterFire = commit(1).then(setTimer(1, 2, 3)).then(putLand(2)).then(commit(1))
  // A name used twice: the late cleanup of the first use removes the second.
  run ctlReuseNameTest = initMut("REUSE_NAME_AFTER_ROLLBACK").then(load(1)).then(setTimer(1, 1, 3)).then(putLand(1)).then(rollback(1))
    .then(setTimer(1, 1, 3)).expect(s.info.get(i(1).open.entry).minute == 1 and i(1).open.entry == 1)
    .then(saveAndCheck(1)).then(delLand(1))
    .expect(not(entryCoversEveryTimer))
  // The wake comes from the entry an open change just stored, so the cleanup removes the entry it relies on.
  run ctlCleanupOnArrivalTest = initMut("CLEANUP_ON_ARRIVAL").then(load(1)).then(setTimer(1, 1, 1)).then(putLand(1))
    .then(wakeStale(1, 1)).then(commit(1)).then(capture(1)).then(uploadLand(1))
    .then(checkStart(1)).then(checkRead(1)).then(checkResponse(1)).then(delLand(1))
    .expect(not(entryCoversEveryTimer))
  // With the rule, the wake waits for the slot and then finds the entry is current.
  run wakeWaitsForOpenChangeTest = init.then(load(1)).then(setTimer(1, 1, 1)).then(putLand(1)).then(wakeStale(1, 1)).fail()
  run wakeFromCurrentEntryIsNotStaleTest = init.then(load(1)).then(setTimer(1, 1, 1)).then(putLand(1)).then(commit(1)).then(wakeStale(1, 1)).fail()
  run ctlSkipCheckTest = initMut("SKIP_CHECK").then(load(1)).then(setTimer(1, 1, 2)).then(putLand(1)).then(commit(1))
    .then(load(2)).then(capture(1)).then(uploadLand(1))
    .then(checkStart(1)).then(checkRead(1)).then(checkResponse(1))
    .expect(not(releasedChangesSurvive))
}
