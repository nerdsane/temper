// Replays what a real run of the transfer did through the actions of actor_requests.qnt. A fact the model does not allow, or whose
// values differ from the model's, rejects the journal. crates/testing/src/model/journal.rs writes the journals, with no model in it.
//
// A fact's values are read back from the real cluster after its step: what the bucket holds, what a handler reads, what the client
// heard. So `agrees` compares the model's state after the step with the real one, which is where a false journal shows.
module actor_requests_observations {
  import actor_requests.* from "./actor_requests"

  type Fact = { kind: str, t: int, origin: int, work: str, word: str, client: str, balance: int,
    pending: List[int], applied: List[int], timers: List[int], cleared: bool, row: bool, retries: int }

  action startJournal = s' = initial

  pure def asSet(l: List[int]): Set[int] = l.foldl(Set(), (acc, v) => acc.union(Set(v)))
  def sent(f: Fact): Sent = { t: f.t, origin: f.origin }
  def answer(f: Fact): Answer = { label: f.t, origin: f.origin, kind: f.word }

  action observed(f: Fact): bool = {
    val k = f.kind
    if (k == "send") send(f.t)
    else if (k == "refuse") refuse(f.t)
    else if (k == "client_break") clientBreak(f.t)
    else if (k == "handle_transfer") handleTransfer(f.t)
    else if (k == "save1") all { s.held1.length() > 0, s.held1[0].kind == f.work, s.held1[0].t == f.t, save1 }
    else if (k == "crash1") crash1
    else if (k == "move1") move1
    else if (k == "fence1") fence1
    else if (k == "fire") fire(f.t)
    else if (k == "fire_fails") fireFails(f.t)
    else if (k == "arrive") arrive(sent(f))
    else if (k == "save2") all { s.held2.length() > 0, s.held2[0].kind == f.work, s.held2[0].t == f.t, s.held2[0].origin == f.origin, save2 }
    else if (k == "crash2") crash2
    else if (k == "credit_fails") creditFails(sent(f))
    else if (k == "credit_refused") creditRefused(sent(f))
    else if (k == "break_lost") breakLost(sent(f))
    else if (k == "break_still_runs") breakStillRuns(sent(f))
    else if (k == "break_reply") breakReply({ label: f.t, origin: f.origin, kind: "reply" })
    else if (k == "response") all { f.cleared == (f.word == "reply" and s.local1.pending.contains(f.t)), response(answer(f)) }
    else if (k == "response_lost") responseLost(answer(f))
    else if (k == "no_answer") responseLost({ label: f.t, origin: f.origin, kind: "reply" })
    else all { false, s' = s }
  }
  def one(x: One, f: Fact): bool = all { x.balance == f.balance, x.pending == asSet(f.pending), x.timers == asSet(f.timers) }
  def two(x: Two, f: Fact): bool = all { x.balance == f.balance, x.applied == asSet(f.applied) }
  def agrees(f: Fact): bool = {
    val k = f.kind
    if (k == "send" or k == "refuse" or k == "client_break") s.client.get(f.t) == f.client
    else if (k == "handle_transfer") all { one(s.local1, f), s.held1.length() > 0, s.held1[s.held1.length() - 1].kind == "transfer" }
    else if (k == "save1") all { one(s.saved1, f), s.client.get(f.t) == f.client }
    else if (k == "crash1" or k == "move1" or k == "fence1") one(s.local1, f)
    else if (k == "fire") all { one(s.local1, f), s.held1.length() > 0, s.held1[s.held1.length() - 1].kind == "resend" }
    else if (k == "fire_fails") all { s.saved1.timers.contains(f.t) == f.row, not(f.row) or s.retriesLeft.get(f.t) == f.retries }
    else if (k == "arrive") all { two(s.local2, f), s.held2.length() > 0, s.held2[s.held2.length() - 1].kind == f.work }
    else if (k == "save2") two(s.saved2, f)
    else if (k == "crash2") two(s.local2, f)
    else if (k == "response") all { s.local1.balance == f.balance, s.local1.pending == asSet(f.pending) }
    else true
  }
  action checked(f: Fact): bool = observed(f).expect(agrees(f) and safety)
}
