// Replay an observed Rust execution through the ownership specification.
// Extra bookkeeping correlates the concrete GET ID and its actual frozen batch.
module observations {
  import ownership.* from "./ownership"
  type Fact = { kind: str, node: int, owner: int, epoch: int, op: int,
    seq: int, write: bool, passed: bool, view: List[int], ids: Set[int] }
  var checks: int -> { seq: int, ids: Set[int] }
  pure val none = { seq: 0, ids: Set() }
  action begin(ids: Set[int]): bool = all {
    s' = { ...initial, ops: ids.mapBy(_ => emptyOp) },
    checks' = NODES.mapBy(_ => none)
  }

  action observed(f: Fact): bool = {
    val n = f.node
    val k = f.kind
    all {
      (if (k == "tick") n == 0 else NODES.contains(n)),
      (if (k == "start") start(n)
       else if (k == "tick") tick
       else if (k == "pause") pause(n)
       else if (k == "resume") resume(n)
       else if (k == "crash") crash(n)
       else if (k == "read_claim") all { s.owner == f.owner, s.epoch == f.epoch, readClaim(n) }
       else if (k == "resolve_read") all { s.owner == f.owner, s.epoch == f.epoch, resolveClaim(n) }
       else if (k == "resolved_known") all { s.nodes.get(n).phase == 3, s.nodes.get(n).epoch == f.epoch, s' = s }
       else if (k == "retry_claim") retryClaim(n)
       else if (k == "claim") claimCAS(n)
       else if (k == "claim_known") claimResponse(n)
       else if (k == "handoff") handoff(n)
       else if (k == "restore") restore(n)
       else if (k == "installed" or k == "initial_upload") s' = s
       else if (k == "upload") uploadStart(n)
       else if (k == "stored") all { s.claims.contains((f.epoch,n)), uploadComplete(f.epoch) }
       else if (k == "invoke") invoke(n, f.op, f.write)
       else if (k == "handle") handle(n, f.op)
       else if (k == "check_start") all { f.seq > 0, checkStart(n) }
       else if (k == "check_read") all { checks.get(n).seq == f.seq, s.owner == f.owner, s.epoch == f.epoch, checkRead(n) }
       else if (k == "check_response") all { checks.get(n).seq == f.seq, checkResponse(n) }
       else if (k == "reply") all {
         checks.get(n).seq == f.seq, checks.get(n).ids.contains(f.op), release(n, f.op, false)
       }
       else if (k == "finish") all { checks.get(n).seq == f.seq, finishCheck(n) }
       else if (k == "fence") all { s.nodes.get(n).phase == 0, s' = s }
       else if (k == "route") all { not(s.nodes.get(n).canClaim), s.owner == f.owner, retryClaim(n) }
       else all { false, s' = s }),
      checks' = if (k == "check_start") checks.set(n, { seq: f.seq, ids: f.ids })
                else if (Set("finish","crash","fence","start").contains(k)) checks.set(n, none)
                else checks,
    }
  }
  def agrees(f: Fact): bool = {
    val k = f.kind
    val n = f.node
    if (k == "claim") s.owner == n and f.owner == n and s.epoch == f.epoch
    else if (k == "handoff") s.owner == 0 and s.epoch == f.epoch
    else if (k == "claim_known") s.nodes.get(n).epoch == f.epoch
    else if (k == "restore" or k == "installed") all {
      s.nodes.get(n).phase == 4, s.nodes.get(n).epoch == f.epoch, s.nodes.get(n).local == f.view
    }
    else if (k == "upload" or k == "initial_upload") all {
      s.nodes.get(n).epoch == f.epoch, s.epochs.get(f.epoch).pending, s.epochs.get(f.epoch).upload == f.view
    }
    else if (k == "stored") s.epochs.get(f.epoch).history == f.view
    else if (k == "handle" or k == "reply") s.ops.get(f.op).epoch == f.epoch and s.ops.get(f.op).view == f.view
    else if (k == "check_start") s.nodes.get(n).checkEpoch == f.epoch and f.ids.subseteq(s.nodes.get(n).checkOps)
    else if (k == "check_read") s.nodes.get(n).checkOK == f.passed
    else true
  }
  action checked(f: Fact): bool = observed(f).expect(agrees(f) and safety)
}
