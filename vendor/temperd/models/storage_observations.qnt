// Replays an observed Rust execution through the actions of storage.qnt. A fact the
// model does not allow, or whose values differ from the model's, rejects the journal.
//
// Three facts can be no-ops, because the model keeps one copy of a file in flight
// where a real retry can leave several, and once a file is stored the others change
// nothing: a landing or failure of a copy the model no longer holds, and a retry
// while a copy is still out.
module storage_observations {
  import storage.* from "./storage"

  type Fact = { kind: str, node: int, owner: int, epoch: int, txid: int, op: int, seq: int,
    write: bool, passed: bool, snapshot: bool, view: List[int], ids: Set[int], shown: Set[(int, int)] }
  var checks: int -> { seq: int, ids: Set[int] }
  pure val noCheck = { seq: 0, ids: Set() }

  action begin = all { s' = initialState(NONE), checks' = NODES.mapBy(_ => noCheck) }

  pure def fileOf(f: Fact): Put = { epoch: f.epoch, txid: f.txid, snapshot: f.snapshot, log: f.view }
  def stored(p: Put): bool = {
    val f = s.files.get(p.epoch).get(p.txid)
    f.present and f.snapshot == p.snapshot and f.log == p.log
  }

  action observed(f: Fact): bool = {
    val n = f.node
    val k = f.kind
    val file = fileOf(f)
    all {
      (if (k == "land" or k == "drop") true else NODES.contains(n)),
      (if (k == "start") start(n)
       else if (k == "pause") pause(n)
       else if (k == "resume") resume(n)
       else if (k == "crash") crash(n)
       else if (k == "read_claim") all { s.owner == f.owner, s.epoch == f.epoch, readClaim(n) }
       else if (k == "retry_claim") retryClaim(n)
       else if (k == "claim") claimCAS(n)
       else if (k == "list_start") listStart(n)
       else if (k == "list_finish") all {
         s.nodes.get(n).listed.subseteq(f.shown),
         listFinish(n, f.shown.exclude(s.nodes.get(n).listed), Set())
       }
       else if (k == "reuse") reuseLocal(n)
       else if (k == "ship") shipFile(n, f.snapshot)
       else if (k == "final_snapshot" or k == "final_skipped") finalSnapshot(n)
       else if (k == "land") {
         if (s.puts.contains(file)) uploadLand(file) else all { stored(file), s' = s }
       }
       else if (k == "drop") { if (s.puts.contains(file)) uploadDrop(file) else s' = s }
       else if (k == "retry") {
         if (s.puts.contains(s.nodes.get(n).sendingFile)) s' = s else uploadRetry(n)
       }
       else if (k == "ack") uploadAck(n)
       else if (k == "invoke") invoke(n, f.op, f.write)
       else if (k == "handle") handle(n, f.op)
       else if (k == "check_start") all { f.seq > 0, checkStart(n) }
       else if (k == "check_read") all { checks.get(n).seq == f.seq, s.owner == f.owner, s.epoch == f.epoch, checkRead(n) }
       else if (k == "check_response") all { checks.get(n).seq == f.seq, checkResponse(n) }
       else if (k == "reply") all {
         checks.get(n).seq == f.seq, checks.get(n).ids.contains(f.op), release(n, f.op)
       }
       else if (k == "finish") all { checks.get(n).seq == f.seq, finishCheck(n) }
       else if (k == "fence") all { s.nodes.get(n).phase == 0, s' = s }
       else if (k == "evict_finish") evictFinish(n)
       else if (k == "handoff") handoff(n)
       else all { false, s' = s }),
      checks' = if (k == "check_start") checks.set(n, { seq: f.seq, ids: f.ids })
                else if (Set("finish", "crash", "fence", "start").contains(k)) checks.set(n, noCheck)
                else checks,
    }
  }
  def agrees(f: Fact): bool = {
    val k = f.kind
    val n = f.node
    if (k == "claim") s.owner == n and f.owner == n and s.epoch == f.epoch
    else if (k == "handoff") s.owner == 0 and s.epoch == f.epoch
    else if (k == "list_finish" or k == "reuse") all {
      s.nodes.get(n).phase == 4, s.nodes.get(n).epoch == f.epoch, s.nodes.get(n).local == f.view
    }
    else if (k == "ship" or k == "final_snapshot" or k == "retry") s.nodes.get(n).sendingFile == fileOf(f)
    else if (k == "final_skipped") s.nodes.get(n).phase == 5 and s.nodes.get(n).sending == 0
    else if (k == "land") stored(fileOf(f))
    else if (k == "ack") s.nodes.get(n).epoch == f.epoch and s.files.get(f.epoch).get(f.txid).present
    else if (k == "handle" or k == "reply") s.ops.get(f.op).epoch == f.epoch and s.ops.get(f.op).view == f.view
    else if (k == "check_start") s.nodes.get(n).checkEpoch == f.epoch and f.ids.subseteq(s.nodes.get(n).checkOps)
    else if (k == "check_read") s.nodes.get(n).checkOK == f.passed
    else true
  }
  action checked(f: Fact): bool = observed(f).expect(agrees(f) and safety)
}
