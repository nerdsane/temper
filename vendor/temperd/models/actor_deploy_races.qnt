// Race scripts for the rolling deploy. Each runs a fixed opening, then lets the racing steps interleave in every
// order, so TLC finishes. This is NOT an exhaustive check of actor_deploy.step.
module actor_deploy_races {
  import actor_deploy.* from "./actor_deploy"
  var pc: int

  action raceInit = all { init, pc' = 0 }
  action noConditionInit = all { init_CLAIM_NO_CONDITION, pc' = 0 }
  action giveUpNoConditionInit = all { init_GIVEUP_NO_CONDITION, pc' = 0 }
  action lateFileInit = all { init_LATE_FILE_COUNTS, pc' = 0 }
  action handoffDropsInit = all { init_HANDOFF_DROPS_VERSION, pc' = 0 }
  action noCheckInit = all { init_NO_VERSION_CHECK, pc' = 0 }
  action senderTriesInit = all { init_SENDER_TRIES_OWN_NODE, pc' = 0 }
  action lastOnlyInit = all { init_PICK_LAST_ONLY, pc' = 0 }
  action uploadFirstInit = all { init_E_UPLOAD_FIRST, pc' = 0 }
  action optionEInit = all { init_OPTION_E, pc' = 0 }

  // An old node has read the record and passed its check. A new node claims, saves and hands off before the old
  // node's write lands. The condition on that write is all that stops the old node.
  action oldCheckNewClaimStep = any {
    all { pc == 0, restartPlanned(3, NEWR), pc' = 1 },
    all { pc == 1, refreshLeases, pc' = 2 },
    all { pc == 2, startSend(1, 1, false, false), pc' = 3 },
    all { pc == 3, lookup(1), pc' = 4 },
    all { pc == 4, arrive(1), pc' = 5 },
    all { pc == 5, startSend(2, 3, false, false), pc' = 6 },
    all { pc == 6, lookup(2), pc' = 7 },
    all { pc == 7, arrive(2), pc' = 8 },
    all { pc == 8, any { claimWrite(1), claimWrite(2), arrive(1), arrive(2), handler(1, true), handler(2, true), upload(1, 1), upload(3, 1),
      restartPlanned(3, NEWR), pick(1, 3), pickNone(1) }, pc' = 8 },
  }

  // A full old owner reads the record to give it up, and its lease runs out while it does. A new node claims and
  // raises the version. The give-up is conditional on that read, and it carries the version from that read.
  action giveUpAndClaimStep = any {
    all { pc == 0, restartPlanned(3, NEWR), pc' = 1 },
    all { pc == 1, refreshLeases, pc' = 2 },
    all { pc == 2, startSend(1, 1, false, false), pc' = 3 },
    all { pc == 3, lookup(1), pc' = 4 },
    all { pc == 4, arrive(1), pc' = 5 },
    all { pc == 5, claimWrite(1), pc' = 6 },
    all { pc == 6, crash(1), pc' = 7 },
    all { pc == 7, restartAfterCrash(1, OLDR), pc' = 8 },
    all { pc == 8, fill(1), pc' = 9 },
    all { pc == 9, startSend(2, 2, false, false), pc' = 10 },
    all { pc == 10, lookup(2), pc' = 11 },
    all { pc == 11, arrive(2), pc' = 12 },
    all { pc == 12, pause(1), pc' = 13 },
    all { pc == 13, startSend(1, 3, false, false), pc' = 14 },
    all { pc == 14, lookup(1), pc' = 15 },
    all { pc == 15, arrive(1), pc' = 16 },
    all { pc == 16, any { claimWrite(1), giveUpWrite(2), handler(1, true), upload(3, 1), arrive(2) }, pc' = 16 },
  }

  // An old owner's lease runs out with a handler's commit not yet uploaded. A new node claims and saves its field,
  // and then the old file arrives.
  action lateFileStep = any {
    all { pc == 0, startSend(1, 1, false, false), pc' = 1 },
    all { pc == 1, lookup(1), pc' = 2 },
    all { pc == 2, arrive(1), pc' = 3 },
    all { pc == 3, claimWrite(1), pc' = 4 },
    all { pc == 4, handler(1, true), pc' = 5 },
    all { pc == 5, restartPlanned(3, NEWR), pc' = 6 },
    all { pc == 6, refreshLeases, pc' = 7 },
    all { pc == 7, pause(1), pc' = 8 },
    all { pc == 8, startSend(2, 3, false, false), pc' = 9 },
    all { pc == 9, lookup(2), pc' = 10 },
    all { pc == 10, arrive(2), pc' = 11 },
    all { pc == 11, any { upload(1, 1), claimWrite(2), handler(2, true), upload(3, 1), stopAfterLapse(1) }, pc' = 11 },
  }

  // Nodes 2 and 3 went back to the old release after the copy of the leases last read them, so two stale nodes look capable,
  // and node 4 really is. An old sender has three refusals to spend, which is enough only if none goes on itself or on a repeat.
  action staleCopiesStep = any {
    all { pc == 0, restartPlanned(2, NEWR), pc' = 1 },
    all { pc == 1, restartPlanned(3, NEWR), pc' = 2 },
    all { pc == 2, restartPlanned(4, NEWR), pc' = 3 },
    all { pc == 3, refreshLeases, pc' = 4 },
    all { pc == 4, startSend(1, 2, false, false), pc' = 5 },
    all { pc == 5, lookup(1), pc' = 6 },
    all { pc == 6, arrive(1), pc' = 7 },
    all { pc == 7, claimWrite(1), pc' = 8 },
    all { pc == 8, restartPlanned(2, OLDR), pc' = 9 },
    all { pc == 9, restartPlanned(3, OLDR), pc' = 10 },
    all { pc == 10, startSend(1, 1, false, false), pc' = 11 },
    all { pc == 11, any { lookup(1), arrive(1), pick(1, 2), pick(1, 3), pick(1, 4), claimWrite(1), handler(1, true) }, pc' = 11 },
  }

  // Option (e). A new node has committed, and its raise, its file, a crash and an old node's claim race.
  action raiseAndUploadStep = any {
    all { pc == 0, restartPlanned(3, NEWR), pc' = 1 },
    all { pc == 1, refreshLeases, pc' = 2 },
    all { pc == 2, startSend(1, 3, false, false), pc' = 3 },
    all { pc == 3, lookup(1), pc' = 4 },
    all { pc == 4, arrive(1), pc' = 5 },
    all { pc == 5, claimWrite(1), pc' = 6 },
    all { pc == 6, handler(1, true), pc' = 7 },
    all { pc == 7, startSend(2, 1, false, false), pc' = 8 },
    all { pc == 8, any { raiseVersion(3, 1), upload(3, 1), crash(3), expire(3), lookup(2), arrive(2), claimWrite(2), handler(2, true), upload(1, 1), pickNone(2) }, pc' = 8 },
  }

  // A new node saves and restarts, racing an old sender's lookup. The handoff has to keep the version.
  action handoffAndOldSenderStep = any {
    all { pc == 0, restartPlanned(3, NEWR), pc' = 1 },
    all { pc == 1, refreshLeases, pc' = 2 },
    all { pc == 2, startSend(1, 3, false, false), pc' = 3 },
    all { pc == 3, lookup(1), pc' = 4 },
    all { pc == 4, arrive(1), pc' = 5 },
    all { pc == 5, claimWrite(1), pc' = 6 },
    all { pc == 6, handler(1, true), pc' = 7 },
    all { pc == 7, upload(3, 1), pc' = 8 },
    all { pc == 8, startSend(2, 1, false, false), pc' = 9 },
    all { pc == 9, any { lookup(2), restartPlanned(3, OLDR), arrive(2), claimWrite(2), handler(2, true), upload(1, 1), pick(2, 2), pick(2, 3), pickNone(2), refreshLeases }, pc' = 9 },
  }
}
