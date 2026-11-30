// Replays an observed Rust run through the actions of execution.qnt. A fact the model does
// not allow, or whose values differ from the model's, rejects the journal.
//
// A writing message is two writes in the model and one row in the real log, so a real log
// is compared with the model's log with each repeat folded.
//
// Two facts can be no-ops. The model marks leftover work only when a fence finds some, and
// Rust reports that a fence's leftovers ended whatever the fence found. A reply or a send
// changes nothing here: it only has to agree with what the model already released.
module execution_observations {
  import execution.* from "./execution"

  type Fact = { kind: str, a: int, m: int, write: bool, send: bool, refused: bool,
    epoch: int, view: List[int], outcome: str, passed: bool, msgs: List[int] }

  action startJournal = s' = initial

  pure def folded(l: List[int]): List[int] =
    l.foldl([], (acc, v) => if (acc.length() > 0 and acc[acc.length() - 1] == v) acc else acc.append(v))
  pure def ticketMsgs(l: List[Ticket]): List[int] = l.foldl([], (acc, t) => acc.append(t.msg))

  action observed(f: Fact): bool = {
    val k = f.kind
    val a = f.a
    if (k == "accept") accept(f.m, f.write, f.send)
    else if (k == "resend") resend(f.m)
    else if (k == "begin_load") beginLoad(a)
    else if (k == "claim_won") claimWon(a)
    else if (k == "routed") claimRouted(a)
    else if (k == "restored") restored(a)
    else if (k == "snapshot_land") snapshotLand(a)
    else if (k == "built") built(a)
    else if (k == "rebuilt") rebuilt(a)
    else if (k == "build_failed") buildFailed(a)
    else if (k == "start") startHandler(a)
    else if (k == "write") handlerWrite(a)
    else if (k == "send") handlerSend(a)
    else if (k == "await_start") awaitStart(a)
    else if (k == "await_end") awaitEnd(a)
    else if (k == "block_start") blockStart(a)
    else if (k == "block_end") blockEnd(a)
    else if (k == "deadline") deadline(a)
    else if (k == "cancel_taken") cancelTaken(a)
    else if (k == "return_ok") returnOk(a)
    else if (k == "return_fail") returnFail(a)
    else if (k == "commit") commit(a)
    else if (k == "rollback") rollback(a)
    else if (k == "capture_start") captureStart(a)
    else if (k == "capture_done") captureDone(a)
    else if (k == "compact") checkpoint(a)
    else if (k == "upload_land") uploadLand(a)
    else if (k == "check_start") checkStart(a)
    else if (k == "check_read") checkRead(a)
    else if (k == "check_response") all { x(a).checkOK == f.passed, checkResponse(a) }
    else if (k == "close_start") closeStart(a)
    else if (k == "close_finish") closeFinish(a)
    else if (k == "leftover_gone") { if (x(a).zombie) zombieGone(a) else s' = s }
    else if (k == "no_room") noRoom(a)
    else if (k == "steal") steal(a)
    else if (k == "lease_stop") leaseStop
    else if (k == "crash") crash
    else if (k == "shutdown") shutdown
    else if (k == "refused" or k == "reply" or k == "deliver") s' = s
    else all { false, s' = s }
  }
  def agrees(f: Fact): bool = {
    val k = f.kind
    val a = f.a
    if (k == "accept") m(f.m).status == (if (f.refused) "refused" else "queued")
    else if (k == "claim_won") x(a).epoch == f.epoch
    else if (k == "restored") folded(x(a).saved) == f.view
    else if (k == "start") x(a).cur == f.m
    else if (k == "commit") all { m(f.m).status == "held", m(f.m).ok, folded(m(f.m).view) == f.view }
    else if (k == "rollback") all { m(f.m).status == "held", not(m(f.m).ok) }
    else if (k == "check_start") ticketMsgs(x(a).batch) == f.msgs
    else if (k == "check_read") x(a).checkOK == f.passed
    else if (k == "refused") m(f.m).status == "refused"
    else if (k == "deliver") s.sent.contains(f.m)
    else if (k == "reply") {
      if (f.outcome == "ok") all { m(f.m).status == "released", m(f.m).ok }
      else if (f.outcome == "handler_error") all { m(f.m).status == "released", not(m(f.m).ok) }
      else m(f.m).status == "error"
    }
    else true
  }
  action checked(f: Fact): bool = observed(f).expect(agrees(f) and safety)
}
