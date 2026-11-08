// Focused harnesses: each node follows a script, and TLC checks every interleaving
// of those scripts with the network (landing, dropping and retrying uploads) and
// every listing outcome. These are NOT an exhaustive check of storage.step.
module storage_handover {
  import storage.* from "./storage"
  var pc: int -> int

  action harnessInit = all { readyInit, pc' = Map(1 -> 0, 2 -> 0, 3 -> 0) }
  // The same harnesses with one rule removed. TLC must find a violation in each,
  // which shows the harness can reach the interleaving that rule protects against.
  pure def broken(m: int): State = { ...readyState, mut: m }
  pure val startPc: int -> int = Map(1 -> 0, 2 -> 0, 3 -> 0)
  action skipCheckInit = all { s' = broken(SKIP_CHECK), pc' = startPc }
  action listBeforeClaimInit = all { s' = broken(LIST_BEFORE_CLAIM), pc' = startPc }
  action previousEpochInit = all { s' = broken(PREVIOUS_EPOCH_ONLY), pc' = startPc }
  action applyAcrossGapInit = all { s' = broken(APPLY_ACROSS_GAP), pc' = startPc }
  action reusePowerLossInit = all { s' = broken(REUSE_AFTER_POWER_LOSS), pc' = startPc }
  action reuseOtherOwnerInit = all { s' = broken(REUSE_AFTER_OTHER_OWNER), pc' = startPc }

  action advance(t) = pc' = pc.setBy(t, x => x + 1)
  action jump(t, to_) = pc' = pc.set(t, to_)
  action done = all { s' = s, pc' = pc }

  // PUTs land or fail at any time, even after their sender is gone, and any
  // running sender may retry. A retry re-adds the same bytes, so this stays finite.
  action network(ns) = {
    nondet n = ns.oneOf()
    any {
      all { s.puts.size() > 0, { nondet p = s.puts.oneOf() any { uploadLand(p), uploadDrop(p) } }, pc' = pc },
      all { uploadRetry(n), pc' = pc },
    }
  }
  // Claim, then restore from whatever the listing shows.
  action claimant(t, n, base) = {
    val p = pc.get(t) - base
    if (p == 0) all { readClaim(n), advance(t) }
    else if (p == 1) any {
      all { claimCAS(n), advance(t) },
      all { retryClaim(n), jump(t, base) },
    }
    else if (p == 2) all { listStart(n), advance(t) }
    else {
      nondet extra = presentIn(s.files).exclude(s.nodes.get(n).listed).powerset().oneOf()
      all { p == 3, listFinish(n, extra, Set()), advance(t) }
    }
  }
  // Handle one message, save it if it wrote, pass a check, and release it. A
  // failed check unloads the actor, and the last step is then a no-op.
  action client(t, n, i, isWrite, base) = {
    val p = pc.get(t) - base
    if (p == 0) all { invoke(n, i, isWrite), advance(t) }
    else if (p == 1) all { handle(n, i), jump(t, base + (if (isWrite) 2 else 4)) }
    else if (p == 2) all { shipFile(n, false), advance(t) }
    else if (p == 3) all { uploadAck(n), advance(t) }
    else if (p == 4) all { checkStart(n), advance(t) }
    else if (p == 5) all { checkRead(n), advance(t) }
    else if (p == 6) all { checkResponse(n), advance(t) }
    else if (p == 7) (if (s.nodes.get(n).phase == 4) all { release(n, i), advance(t) } else all { s' = s, advance(t) })
    else all { p == 8, s.nodes.get(n).phase == 4, finishCheck(n), advance(t) }
  }
  action firstAck(t, n) = all { uploadAck(n), advance(t) }

  // ---- Failure 6: a suspended owner keeps writing while a new owner takes over ----
  action oldWrites(t, n, i) = client(t, n, i, true, 0)
  action newOwner(t, n, i, isWrite) = {
    val p = pc.get(t)
    if (p < 4) claimant(t, n, 0)
    else if (p == 4) firstAck(t, n)
    else client(t, n, i, isWrite, 5)
  }
  action replacedOwnerStep = any {
    all { pc.get(1) < 8, oldWrites(1, 1, 1) },
    all { pc.get(2) < 13, newOwner(2, 2, 2, false) },
    all { pause(1), pc' = pc }, all { resume(1), pc' = pc },
    network(Set(1, 2)),
    done,
  }
  // For the SKIP_CHECK control only: the script always checks before it releases,
  // so the old owner also needs the chance to release early.
  action replacedOwnerNoCheckStep = any {
    replacedOwnerStep,
    all { s.mut == SKIP_CHECK, release(1, 1), pc' = pc },
  }

  // ---- Failure 7: a claimant dies before its first snapshot is stored ----
  action dyingClaimant(t, n) = {
    val p = pc.get(t)
    if (p < 4) claimant(t, n, 0) else all { p == 4, crash(n), advance(t) }
  }
  action deadClaimantStep = any {
    all { pc.get(1) < 8, oldWrites(1, 1, 1) },
    all { pc.get(2) < 5, dyingClaimant(2, 2) },
    all { pc.get(3) < 13, newOwner(3, 3, 3, false) },
    network(Set(1, 3)),
    done,
  }

  // ---- A claim that lands after its sender died ----
  action deadSender(t, n) = {
    val p = pc.get(t)
    if (p == 0) all { readClaim(n), advance(t) } else all { p == 1, crash(n), advance(t) }
  }
  action lateClaimStep = any {
    all { pc.get(1) < 8, oldWrites(1, 1, 1) },
    all { pc.get(2) < 2, deadSender(2, 2) },
    all { pc.get(3) < 13, newOwner(3, 3, 3, false) },
    all { s.lateClaims.size() > 0, { nondet c = s.lateClaims.oneOf() claimLateLand(c) }, pc' = pc },
    network(Set(1, 3)),
    done,
  }

  // ---- Listing gaps: three files land around a restore's listing ----
  action threeWrites(t, n) = {
    val p = pc.get(t)
    if (p < 2) client(t, n, 1, true, 0)
    else if (p == 2) all { shipFile(n, false), advance(t) }
    else if (p == 3) all { uploadAck(n), advance(t) }
    else if (p < 6) client(t, n, 2, true, 4)
    else if (p == 6) all { shipFile(n, false), advance(t) }
    else if (p == 7) all { uploadAck(n), advance(t) }
    else if (p < 10) client(t, n, 3, true, 8)
    else if (p == 10) all { shipFile(n, false), advance(t) }
    else if (p == 11) all { uploadAck(n), advance(t) }
    else if (p == 12) all { checkStart(n), advance(t) }
    else if (p == 13) all { checkRead(n), advance(t) }
    else if (p == 14) all { checkResponse(n), advance(t) }
    else if (p == 15) (if (s.nodes.get(n).phase == 4) all { release(n, 3), advance(t) } else all { s' = s, advance(t) })
    else all { false, s' = s, pc' = pc }
  }
  action listingGapStep = any {
    all { pc.get(1) < 16, threeWrites(1, 1) },
    all { pc.get(2) < 4, claimant(2, 2, 0) },
    all { s.puts.size() > 0, { nondet p = s.puts.oneOf() uploadLand(p) }, pc' = pc },
    done,
  }

  // ---- Reuse: eviction and re-claim race another owner and a power loss ----
  // The other owner writes, because a reuse that misses its change is the failure.
  action evictThenReclaim(t, n) = {
    val p = pc.get(t)
    if (p < 9) client(t, n, 1, true, 0)
    else if (p == 9) all { finalSnapshot(n), advance(t) }
    else if (p == 10) all { uploadAck(n), advance(t) }
    else if (p == 11) all { evictFinish(n), advance(t) }
    else if (p == 12) all { readClaim(n), advance(t) }
    else if (p == 13) any { all { claimCAS(n), advance(t) }, all { retryClaim(n), jump(t, 12) } }
    else if (p == 14) any {
      all { reuseLocal(n), jump(t, 16) },
      all { listStart(n), advance(t) },
    }
    else if (p == 15) {
      nondet extra = presentIn(s.files).exclude(s.nodes.get(n).listed).powerset().oneOf()
      all { listFinish(n, extra, Set()), advance(t) }
    }
    else if (p == 16) all { uploadAck(n), advance(t) }
    else client(t, n, 2, false, 17)
  }
  action powerCut(n, t) = all { pc.get(3) == 0, powerLoss(n, 0), pc' = pc.set(3, 1).set(t, 18 + 9) }
  action restartAfterCut(n, t) = all { pc.get(3) == 1, start(n), pc' = pc.set(3, 2).set(t, 12) }
  action reuseStep = any {
    all { pc.get(1) < 26, evictThenReclaim(1, 1) },
    all { pc.get(2) < 13, newOwner(2, 2, 3, true) },
    powerCut(1, 1),
    restartAfterCut(1, 1),
    network(Set(1, 2)),
    done,
  }
}
