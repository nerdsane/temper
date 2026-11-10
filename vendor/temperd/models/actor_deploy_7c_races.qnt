// Race scripts for Model 2 with decision 7(c). Each runs a fixed opening, then lets the racing steps interleave in every order, so
// TLC finishes. This is NOT an exhaustive check of actor_deploy_7c.step.
module actor_deploy_7c_races {
  import actor_deploy_7c.* from "./actor_deploy_7c"
  var pc: int

  action raceInit = all { init, pc' = 0 }
  action noConditionInit = all { init_CLAIM_NO_CONDITION, pc' = 0 }
  action giveUpNoConditionInit = all { init_GIVEUP_NO_CONDITION, pc' = 0 }
  action lateFileInit = all { init_LATE_FILE_COUNTS, pc' = 0 }
  action lastOnlyInit = all { init_PICK_LAST_ONLY, pc' = 0 }

  // Two senders claim one actor. The condition on the write is all that stops the second overwriting the first.
  action twoClaimsStep = any {
    all { pc == 0, startSend(1, 1, false, false), pc' = 1 },
    all { pc == 1, lookup(1), pc' = 2 },
    all { pc == 2, arrive(1), pc' = 3 },
    all { pc == 3, startSend(2, 2, false, false), pc' = 4 },
    all { pc == 4, lookup(2), pc' = 5 },
    all { pc == 5, arrive(2), pc' = 6 },
    all { pc == 6, any { claimWrite(1), claimWrite(2), arrive(1), arrive(2), handler(1, true), handler(2, true), upload(1, 1), upload(2, 1) }, pc' = 6 },
  }

  // A node named in the record comes back without the type and reads the record to give it up. Its lease runs out, and a wake's
  // claim races the write.
  action giveUpAndWakeStep = any {
    all { pc == 0, restartPlanned(2, NEWR), pc' = 1 },
    all { pc == 1, restartPlanned(3, NEWR), pc' = 2 },
    all { pc == 2, refreshLeases, pc' = 3 },
    all { pc == 3, startSend(3, 3, false, false), pc' = 4 },
    all { pc == 4, lookup(3), pc' = 5 },
    all { pc == 5, arrive(3), pc' = 6 },
    all { pc == 6, claimWrite(3), pc' = 7 },
    all { pc == 7, setNewTimer(3, 2), pc' = 8 },
    all { pc == 8, crash(3), pc' = 9 },
    all { pc == 9, restartAfterCrash(3, OLDR), pc' = 10 },
    all { pc == 10, refreshLeases, pc' = 11 },
    all { pc == 11, startSend(3, 2, false, false), pc' = 12 },
    all { pc == 12, lookup(3), pc' = 13 },
    all { pc == 13, arrive(3), pc' = 14 },
    all { pc == 14, pause(3), pc' = 15 },
    all { pc == 15, elect(2), pc' = 16 },
    all { pc == 16, scan(2), pc' = 17 },
    all { pc == 17, any { wakeArrive(2, 2), giveUpWrite(3), arrive(3), pick(3, 2), claimWrite(3), handler(3, true) }, pc' = 17 },
  }

  // An old owner's lease runs out with a handler's commit not yet uploaded. A new node claims and saves, and the old file arrives.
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

  // Nodes 2 and 3 went back to the old release after the copy last read them, so two stale nodes look as if they run the new type,
  // and node 4 really does. A cached route starts the send at node 2. It has three refusals to spend, which is enough only if none
  // goes on a repeat.
  action staleCopiesStep = any {
    all { pc == 0, restartPlanned(2, NEWR), pc' = 1 },
    all { pc == 1, restartPlanned(3, NEWR), pc' = 2 },
    all { pc == 2, restartPlanned(4, NEWR), pc' = 3 },
    all { pc == 3, refreshLeases, pc' = 4 },
    all { pc == 4, restartPlanned(2, OLDR), pc' = 5 },
    all { pc == 5, restartPlanned(3, OLDR), pc' = 6 },
    all { pc == 6, startSend(3, 4, false, false), pc' = 7 },
    all { pc == 7, useRoute(3, 2), pc' = 8 },
    all { pc == 8, any { arrive(3), pick(3, 2), pick(3, 3), pick(3, 4), claimWrite(3), handler(3, true) }, pc' = 8 },
  }
}
