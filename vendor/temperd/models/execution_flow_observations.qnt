// Replays an observed Rust run of two nodes through the actions of execution_flow.qnt. A
// fact the model does not allow, or whose values differ from the model's, rejects the
// journal.
//
// A reply or a delivery changes nothing here: it only has to agree with what the model
// already released.
module execution_flow_observations {
  import execution_flow.* from "./execution_flow"

  type Fact = { kind: str, n: int, a: int, k: int, epoch: int, view: List[int], passed: bool, outcome: str, msgs: List[int] }

  action startJournal = s' = initial

  pure def ticketMsgs(l: List[Ticket]): List[int] = l.foldl([], (acc, t) => acc.append(t.msg))

  action observed(f: Fact): bool = {
    val t = f.kind
    if (t == "invoke") invoke(f.k)
    else if (t == "claim") claim(f.n, f.a)
    else if (t == "restore") restore(f.n, f.a)
    else if (t == "snapshot_land") snapshotLand(f.n, f.a)
    else if (t == "handle") handle(f.n, f.k)
    else if (t == "capture") capture(f.n, f.a)
    else if (t == "upload_land") uploadLand(f.n, f.a)
    else if (t == "check_start") checkStart(f.n, f.a)
    else if (t == "check_read") checkRead(f.n, f.a)
    else if (t == "check_response") all { i(f.n, f.a).checkOK == f.passed, checkResponse(f.n, f.a) }
    else if (t == "crash") crash(f.n)
    else if (t == "reply" or t == "deliver") s' = s
    else all { false, s' = s }
  }
  def agrees(f: Fact): bool = {
    val t = f.kind
    if (t == "claim") i(f.n, f.a).epoch == f.epoch
    else if (t == "restore") i(f.n, f.a).local == f.view
    else if (t == "handle") s.msgs.get(f.k).view == f.view
    else if (t == "check_start") ticketMsgs(i(f.n, f.a).batch) == f.msgs
    else if (t == "check_read") i(f.n, f.a).checkOK == f.passed
    else if (t == "deliver") s.msgs.get(follow(f.k)).status != "idle"
    else if (t == "reply") {
      if (f.outcome == "ok") s.msgs.get(f.k).status == "released"
      else s.msgs.get(f.k).status == "failed"
    }
    else true
  }
  action checked(f: Fact): bool = observed(f).expect(agrees(f) and safety)
}
