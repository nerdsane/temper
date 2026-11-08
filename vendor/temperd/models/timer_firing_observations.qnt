// Replays an observed Rust run through the actions of timer_firing.qnt. A fact the model does not
// allow, or whose values differ from the model's, rejects the journal.
//
// Two facts can be no-ops. A file that holds nothing new, such as an activation's first snapshot,
// leaves `stored` as it was. The core learns the earliest deadline at every commit, which may be
// what it already knew.
module timer_firing_observations {
  import timer_firing.* from "./timer_firing"

  type Fact = { kind: str, k: int, d: int, n: int, m: int, clock: int, attempt: int, deadline: int, hint: int,
    rows: Set[(int, int, int, int)] }

  action startJournal = s' = initial

  // A name, its deadline, its retries left and its attempt.
  pure def rowsOf(t: Table): Set[(int, int, int, int)] =
    NAMES.filter(k => t.rows.get(k).gen != 0).map(k => {
      val r = t.rows.get(k)
      (k, r.deadline, r.retries, r.attempt)
    })

  action observed(f: Fact): bool = {
    val k = f.kind
    if (k == "tick") tick
    else if (k == "send") send(f.m)
    else if (k == "start_message") startMessage
    else if (k == "start_timer") startTimer(f.k)
    else if (k == "handler_set") handlerSet(f.k, f.d, f.n)
    // Cancelling a name with no timer changes nothing, in Rust and here.
    else if (k == "handler_cancel") { if (s.txn.rows.get(f.k).gen != 0) handlerCancel(f.k) else s' = s }
    else if (k == "succeed") succeed
    else if (k == "fail") failRun
    else if (k == "retry") retryRun(f.k)
    else if (k == "crash") crash
    else if (k == "store") { if (s.stored != s.saved) store else s' = s }
    else if (k == "learn") { if (s.hint != earliestOf(s.saved)) learn else s' = s }
    else all { false, s' = s }
  }
  def agrees(f: Fact): bool = {
    val k = f.kind
    if (k == "tick") s.clock == f.clock
    else if (k == "start_message") all { s.cur.kind == "message", s.cur.name == f.m }
    else if (k == "start_timer") all { s.cur.kind == "timer", s.cur.name == f.k, s.cur.attempt == f.attempt,
      s.cur.deadline == f.deadline }
    else if (k == "store") rowsOf(s.stored) == f.rows
    else if (k == "learn") s.hint == f.hint
    else true
  }
  action checked(f: Fact): bool = observed(f).expect(agrees(f) and safety)
}
