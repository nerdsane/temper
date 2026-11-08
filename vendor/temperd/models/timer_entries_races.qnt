// Race scripts for wake entries. Each runs a fixed opening, then lets a small set of actions
// interleave in every order, so TLC finishes. Each has a rule removal that must produce the bad
// order. These are NOT an exhaustive check of timer_entries.step.
module timer_entries_races {
  import timer_entries.* from "./timer_entries"
  var pc: int

  action raceInit = all { init, pc' = 0 }
  action entryWithFileInit = all { init_ENTRY_WITH_FILE, pc' = 0 }
  action deleteWhenSavedInit = all { init_DELETE_WHEN_SAVED, pc' = 0 }
  action reuseNameInit = all { init_REUSE_NAME_AFTER_ROLLBACK, pc' = 0 }
  action wakeDeletesInit = all { init_WAKE_DELETES_AT_ONCE, pc' = 0 }
  action cleanupOnArrivalInit = all { init_CLEANUP_ON_ARRIVAL, pc' = 0 }

  action free(a: bool): bool = all { a, pc' = pc }
  // Node 1 claims, restores and stores its snapshot.
  action opening(p: int): bool = any {
    all { pc == p, claim(1), pc' = p + 1 },
    all { pc == p + 1, restore(1), pc' = p + 2 },
    all { pc == p + 2, snapshotLand(1), pc' = p + 3 },
  }
  // The rest of a commit that is already allowed: the file, the check and the reply.
  action fileAndCheck(p: int): bool = any {
    all { pc == p, capture(1), pc' = p + 1 },
    all { pc == p + 1, uploadLand(1), pc' = p + 2 },
    all { pc == p + 2, checkStart(1), pc' = p + 3 },
    all { pc == p + 3, checkRead(1), pc' = p + 4 },
    all { pc == p + 4, checkResponse(1), pc' = p + 5 },
  }

  // ---- Entry and file. A crash at any point must leave a saved timer with its entry. ----
  action entryAndFileStep = any {
    opening(0),
    all { pc == 3, setTimer(1, 1, 2), pc' = 4 },
    all { pc == 4, any { putLand(1), putLost(1), commit(1), capture(1), uploadLand(1), crash(1) }, pc' = 4 },
  }

  // ---- A replaced owner's late file and the delete. ----
  // The new owner's restore and snapshot are part of the claim in this script.
  action oldOwnerLateFileStep = any {
    opening(0),
    all { pc == 3, setTimer(1, 1, 1), pc' = 4 },
    all { pc == 4, putLand(1), pc' = 5 },
    all { pc == 5, commit(1), pc' = 6 },
    fileAndCheck(6),
    all { pc == 11, tick, pc' = 12 },
    all { pc == 12, any { claim(2), restore(2), snapshotLand(2), fire(1, 1), commit(1), capture(1), uploadLand(1),
      checkStart(1), checkRead(1), checkResponse(1), delLand(1) }, pc' = 12 },
  }

  // ---- Rollback, its delete and the next entry. A slow delete must not remove the next entry. ----
  action rollbackDeleteStep = any {
    opening(0),
    all { pc == 3, setTimer(1, 1, 3), pc' = 4 },
    all { pc == 4, putLand(1), pc' = 5 },
    all { pc == 5, any { rollback(1), delLand(1), delLost(1), setTimer(1, 1, 3), putLand(1), putLand(2), commit(1),
      capture(1), uploadLand(1) }, pc' = 5 },
  }

  // ---- A wake from an old entry and a new change. The delete must wait for a check. ----
  action wakeAndChangeStep = any {
    opening(0),
    all { pc == 3, setTimer(1, 1, 1), pc' = 4 },
    all { pc == 4, putLand(1), pc' = 5 },
    all { pc == 5, commit(1), pc' = 6 },
    fileAndCheck(6),
    all { pc == 11, tick, pc' = 12 },
    all { pc == 12, fire(1, 1), pc' = 13 },
    all { pc == 13, commit(1), pc' = 14 },
    all { pc == 14, any { wakeStale(1, 1), setTimer(1, 2, 3), putLand(2), commit(1), capture(1), uploadLand(1),
      checkStart(1), checkRead(1), checkResponse(1), delLand(1), delLand(2), crash(1) }, pc' = 14 },
  }

  // ---- A wake from the entry an open change has stored. It must not retire what that change relies on. ----
  action wakeOpenChangeStep = any {
    opening(0),
    all { pc == 3, any { setTimer(1, 1, 1), putLand(1), wakeStale(1, 1), commit(1), capture(1), uploadLand(1),
      checkStart(1), checkRead(1), checkResponse(1), delLand(1) }, pc' = 3 },
  }
}
