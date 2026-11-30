// Replays an observed Rust run through the actions of messaging.qnt. A fact the model does not
// allow, or whose values differ from the model's, rejects the journal.
//
// Some facts can be no-ops. Rust looks up where the model has a route to itself or a refusal that
// names this node, so a lookup may find the model already past that point, and it has to agree with
// what the model holds. An answer leaving a node, and a send ending, only have to agree.
//
// A journal cannot express:
// - Two reads of one lookup with the world moving between them, or a read that fails. The tours run
//   the bucket to quiet between choices.
// - Races between concurrent claims, or a load that loses one. A load is one step of a tour.
// - A node fencing on its own lapse with no other claim. The model's fence needs another claim.
//   A node that stops for that reason does so only in the tests of crates/dst/tests/messaging.rs.
// - A failed read that becomes a fenced refusal, a message over the size limit, and the limits on
//   waiting sends and arrivals. The model has none of them.
// - Time. A budget here is a count of waits, and a time limit can end only what the model allows.
// - More than two messages, one actor, or one sending node.
// - A handler's error. The model's handlers finish or get fenced.
// - A shutdown. Model 2 has it, and the placement and draining schedules test it.
// - A give-up that loses its write. The record changes only after this node's lease has run out, and
//   the model has such a node refuse as fenced, where a node that does not yet know says moved. Both
//   are refusals, and models/messaging_mbt.qnt reaches this path against the core.
// - A frame read by a node whose lease has run out, for the same reason. The tours do not carry one.
// - A connection that opens after its sends have gone. The model opens one only to send on it.
// - Room on a dead node's lease, which the model's flag does not know about. The tours fill a node
//   only while all three are up, and crash none while one is full.
module messaging_observations {
  import messaging.* from "./messaging"

  type Fact = { kind: str, m: int, a: int, n: int, w: bool, p: int, named: int, epoch: int,
    st: str, why: str, to: int, outcome: str }

  action startJournal = s' = initial

  action observed(f: Fact): bool = {
    val kd = f.kind
    val m = f.m
    val a = f.a
    val n = f.n
    if (kd == "send") send(m, f.w)
    else if (kd == "send_with_budget") sendWithBudget(m)
    else if (kd == "lookup") { if (c(m).st == "resolve") lookup(m) else s' = s }
    else if (kd == "transmit") transmit(m)
    else if (kd == "open_fail") openFail(m)
    else if (kd == "wait_limit") waitLimit(m)
    else if (kd == "backoff_end") backoffEnd(m)
    else if (kd == "budget_end") budgetEnd(m)
    else if (kd == "arrive") arrive(m, a)
    else if (kd == "arrive_full") arriveFull(m, a)
    else if (kd == "arrive_hook") arriveHook(m, a)
    else if (kd == "room_freed") roomFreed(m, a)
    else if (kd == "room_out") roomOut(m, a)
    else if (kd == "give_up") giveUp(m, a)
    else if (kd == "give_up_unknown") giveUpUnknown(m, a, f.w)
    else if (kd == "start") start(m, a)
    else if (kd == "finish") finish(m, a)
    else if (kd == "release") release(m, a)
    else if (kd == "reply_arrive") replyArrive(m, a)
    else if (kd == "unknown_arrive") unknownArrive(m, a)
    else if (kd == "refusal_arrive") refusalArriveAt(m, a, f.p)
    else if (kd == "drop_wire") dropWire(m, a)
    else if (kd == "other_claim") otherClaim(n)
    else if (kd == "evict") evict(n)
    else if (kd == "lapse") lapse(n)
    else if (kd == "crash") crash(n)
    else if (kd == "restart") restart(n)
    else if (kd == "fence") fence(n)
    else if (kd == "break_conn") breakConn(n)
    else if (kd == "set_room") setRoom(n)
    else if (kd == "answer" or kd == "finished") s' = s
    else all { false, s' = s }
  }
  def agrees(f: Fact): bool = {
    val kd = f.kind
    val m = f.m
    val a = f.a
    val x = k(m, a)
    if (kd == "lookup") f.named == 0 or c(m).target == f.named
    else if (kd == "transmit") all { c(m).attempt == a, x.node == f.n }
    else if (kd == "arrive") all {
      x.st == f.st,
      f.st != "box" or x.epoch == f.epoch,
      f.st != "giving" or x.seen == f.epoch,
      f.st != "refused" or x.why == f.why,
      f.why != "moved" or x.to == f.to
    }
    else if (kd == "give_up" or kd == "give_up_unknown") all { x.st == f.st, f.st != "refused" or x.why == f.why }
    else if (kd == "refusal_arrive") all { f.p == 0 or c(m).target == f.p, f.p == 0 or c(m).mayWait == f.w }
    else if (kd == "other_claim") all { s.owner == f.n, f.epoch == 0 or s.epoch == f.epoch }
    else if (kd == "answer") all {
      x.st == f.st,
      f.st != "refused" or x.why == f.why,
      f.why != "moved" or x.to == f.to
    }
    else if (kd == "finished") all { c(m).st == "done", c(m).outcome == f.outcome }
    else true
  }
  action checked(f: Fact): bool = observed(f).expect(agrees(f) and safety)
}
