// Generates tests for the Rust implementation. Each participant runs its own
// ordered script. Quint chooses the interleaving, whether each client appends or
// reads, and how a successful claim is confirmed. `driver` names the input for
// the Rust driver, and `s` holds the state Rust must match afterwards.
module mbt {
  import ownership.* from "./ownership"
  var pc: int -> int
  var driver: { name: str, node: int, op: int, write: bool }
  var scenario: str
  action initialHarness(name) = all {
    s' = { ...readyState, ops: Set(1, 2, 3).mapBy(_ => emptyOp) },
    pc' = Set(1, 2, 3, 11, 12).mapBy(_ => 0), scenario' = name,
    driver' = { name: "ready", node: 1, op: 0, write: false }
  }
  action mbtInit = initialHarness("takeover")
  action lateInit = initialHarness("late")
  action raceInit = initialHarness("race")
  action input(thread, nextPc, name, node, op, write) = all {
    pc' = pc.set(thread, nextPc), driver' = { name: name, node: node, op: op, write: write }
  }
  action mark(n, nextPc, name) = input(n, nextPc, name, n, n, false)
  action done = all { s' = s, pc' = pc, driver' = { name: "done", node: 0, op: 0, write: false } }

  // One client call on node n, as operation i, from pc offset through offset + 8.
  action clientOn(thread, n, i, offset, kinds) = {
    val pos = pc.get(thread) - offset
    val write = s.ops.get(i).write
    action at(nextPc, name) = input(thread, offset + nextPc, name, n, i, false)
    if (pos == 0) {
      nondet kind = kinds.oneOf()
      all { invoke(n, i, kind), input(thread, offset + 1, "invoke", n, i, kind) }
    } else if (pos == 1) all {
      handle(n, i), at(if (write) 2 else 4, "handle")
    } else if (pos == 2) all { uploadStart(n), at(3, "uploadStart") }
    else if (pos == 3) all { uploadComplete(s.nodes.get(n).epoch), at(4, "uploadComplete") }
    else if (pos == 4) all { checkStart(n), at(5, "checkStart") }
    else if (pos == 5) all { checkRead(n), at(6, "checkRead") }
    else if (pos == 6) all { checkResponse(n), at(7, "checkResponse") }
    else all { pos == 7,
      (if (s.nodes.get(n).phase == 4) all { release(n, i, false), at(8, "release") }
       else all { s' = s, at(8, "fenced") }) }
  }
  action client(n, offset, kinds) = clientOn(n, n, n, offset, kinds)

  action newNode(kinds) = {
    val p = pc.get(2)
    if (p < 2) all { tick, mark(2, p + 1, "tick") }
    else if (p == 2) all { crash(2), mark(2, 3, "crash") }
    else if (p == 3) all { start(2), mark(2, 4, "start") }
    else if (p == 4) all { readClaim(2), mark(2, 5, "readClaim") }
    else if (p == 5) all { claimCAS(2), mark(2, 6, "claimCAS") }
    else if (p == 6) any {
      all { claimResponse(2), mark(2, 7, "claimResponse") },
      all { resolveClaim(2), mark(2, 7, "resolveClaim") }
    }
    else if (p == 7) all { restore(2), mark(2, 8, "restore") }
    else if (p == 8) all { uploadComplete(2), mark(2, 9, "firstSnapshot") }
    else client(2, 9, kinds)
  }

  // Keep the old passing GET in flight until after the new owner's reply.
  // Read 3 has the same local view as reply 1, but was not in its batch.
  action lateRead = {
    val p = pc.get(3)
    if (pc.get(1) < 6) client(1, 0, Bool)
    else if (p == 0) all { pause(1), input(3, 1, "pause", 1, 0, false) }
    else if (pc.get(2) < 17) newNode(Set(true))
    else if (p == 1) all { resume(1), input(3, 2, "resume", 1, 0, false) }
    else if (p == 2) all { invoke(1, 3, false), input(3, 3, "invoke", 1, 3, false) }
    else if (p == 3) all { handle(1, 3), input(3, 4, "handle", 1, 3, false) }
    else if (pc.get(1) < 8) client(1, 0, Bool)
    else if (p == 4) all { finishCheck(1), input(3, 5, "finish", 1, 0, false) }
    else if (p == 5) all { checkStart(1), input(3, 6, "checkStart", 1, 0, false) }
    else if (p == 6) all { checkRead(1), input(3, 7, "checkRead", 1, 0, false) }
    else if (p == 7) all { checkResponse(1), input(3, 8, "checkResponse", 1, 0, false) }
    else done
  }

  // After a handoff both nodes claim. Whoever writes first wins, with no lease
  // wait. The other is rejected or reads the winner, and forwards.
  pure val LOST = 99
  pure val SERVED = 13
  def contending(n) = pc.get(10 + n) != LOST and pc.get(10 + n) != SERVED
  action claimant(n) = {
    val t = 10 + n
    val p = pc.get(t)
    val x = s.nodes.get(n)
    if (p == 0) all { readClaim(n), input(t, 1, "readClaim", n, 0, false) }
    else if (p == 1) {
      if (x.canClaim and x.seenVersion == s.version)
        all { claimCAS(n), input(t, 2, "claimCAS", n, 0, false) }
      else
        all { retryClaim(n), input(t, LOST, "retryClaim", n, 0, false) }
    }
    else if (p == 2) any {
      all { claimResponse(n), input(t, 3, "claimResponse", n, 0, false) },
      all { resolveClaim(n), input(t, 3, "resolveClaim", n, 0, false) }
    }
    else if (p == 3) all { restore(n), input(t, 4, "restore", n, 0, false) }
    else if (p == 4) all { uploadComplete(x.epoch), input(t, 5, "firstSnapshot", n, 0, false) }
    else clientOn(t, n, 2, 5, Bool)
  }
  action raceStep = {
    if (pc.get(1) < 8) client(1, 0, Bool)
    else if (pc.get(3) == 0) all { handoff(1), input(3, 1, "handoff", 1, 0, false) }
    else any {
      all { contending(1), claimant(1) },
      all { contending(2), claimant(2) },
      all { not(contending(1)), not(contending(2)), done }
    }
  }

  action mbtStep = all {
    scenario' = scenario,
    (if (scenario == "late") lateRead
     else if (scenario == "race") raceStep
     else any {
       all { pc.get(1) < 8, client(1, 0, Bool) },
       all { pc.get(2) < 17, newNode(Bool) },
       all { pc.get(1) == 8, pc.get(2) == 17, done }
     })
  }
}
