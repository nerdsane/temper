// Model 1 of the actor API: a request and its Response, on the design's transfer between two accounts.
//
// Account 1 takes the money, records the transfer as pending, requests a credit under a label and sets a
// timer. Account 2 applies the credit once. A Response names its request by the label, clears the pending
// transfer and cancels the timer. An error Response leaves the transfer pending, and the timer asks again.
//
// `saved` is what reaches the bucket and `local` is what a handler reads: a handler sees the changes of the
// handlers before it, which have committed on the node and may not be saved yet. `held` is that unsaved work
// in order, each with the state after it. A crash or a lost ownership drops local and held together.
//
// An answer travels back over the connection that carried its request, which is decision 4's option (a). The
// sending node's memory holds it, so an answer has an origin, which is one run of one node on account 1. A
// crash of that run loses its answers. A move does not: the node stays up and sends the Response on to the
// actor's new owner, as an ordinary message.
//
// `s.mut` is fixed at the start. "NONE" is the rules, and any other value removes one named rule.
module actor_requests {
  pure val TRANSFERS = Set(1, 2)
  pure val TOTAL = 20
  pure val AMOUNT = 10
  // Sends of the credit again, per transfer, by a firing timer.
  pure val RESEND_LIMIT = 1
  // Failures a firing may have before the row is deleted. The design's example says 3, and 1 keeps the search small.
  pure val RETRIES = 1
  pure val CRASH_LIMIT = 2
  pure val MOVE_LIMIT = 1
  // Handlers that have committed and not been saved, per account.
  pure val HELD_LIMIT = 2
  // Whether a handler's failure and a refusal happen too. The author's rule treats them as it treats unknown, so the run with
  // two transfers leaves them out.
  pure val MORE_ERROR_KINDS = true

  type One = { balance: int, pending: Set[int], timers: Set[int] }
  type Two = { balance: int, applied: Set[int] }
  // kind: transfer, clear, resend. after is account 1's state with this work in it.
  type Work1 = { kind: str, t: int, after: One }
  // kind: credit, repeat. origin is the run of account 1 waiting for the answer.
  type Work2 = { kind: str, t: int, origin: int, after: Two }
  type Sent = { t: int, origin: int }
  // label is what the Response names. kind: reply, handler, neverRan, unknown.
  type Answer = { label: int, origin: int, kind: str }
  type State = {
    saved1: One, local1: One, held1: List[Work1],
    saved2: Two, local2: Two, held2: List[Work2],
    wire: Set[Sent], answers: Set[Answer],
    // The run of account 1's owner, and the runs that have died. A crash or a move starts a new run.
    run1: int, dead: Set[int], crashes: int, moves: int,
    // Per transfer. client: idle, sending, waiting, ok, unknown, neverRan, failed. attempt: a Transfer may still reach a handler.
    client: int -> str, attempt: int -> bool, retriesLeft: int -> int, stranded: Set[int],
    debits: int -> int, credits: int -> int, resends: int -> int, repeats: int,
    // What the properties and witnesses read.
    misrouted: bool, sawKinds: Set[str], followed: bool, late: bool, dropped: bool, clientRetried: bool,
    mut: str
  }
  var s: State

  pure val one0: One = { balance: TOTAL, pending: Set(), timers: Set() }
  pure val two0: Two = { balance: 0, applied: Set() }
  pure val initial: State = {
    saved1: one0, local1: one0, held1: [], saved2: two0, local2: two0, held2: [],
    wire: Set(), answers: Set(), run1: 1, dead: Set(), crashes: 0, moves: 0,
    client: TRANSFERS.mapBy(_ => "idle"), attempt: TRANSFERS.mapBy(_ => false),
    retriesLeft: TRANSFERS.mapBy(_ => RETRIES), stranded: Set(),
    debits: TRANSFERS.mapBy(_ => 0), credits: TRANSFERS.mapBy(_ => 0), resends: TRANSFERS.mapBy(_ => 0), repeats: 0,
    misrouted: false, sawKinds: Set(), followed: false, late: false, dropped: false, clientRetried: false,
    mut: "NONE"
  }
  action init = s' = initial
  action init_REQUEST_BEFORE_SAVE = s' = { ...initial, mut: "REQUEST_BEFORE_SAVE" }
  action init_RESPONSE_BEFORE_SAVE = s' = { ...initial, mut: "RESPONSE_BEFORE_SAVE" }
  action init_ERROR_CLEARS = s' = { ...initial, mut: "ERROR_CLEARS" }
  action init_NO_DEDUP = s' = { ...initial, mut: "NO_DEDUP" }
  action init_TIMER_IN_MEMORY = s' = { ...initial, mut: "TIMER_IN_MEMORY" }
  action init_TIMER_CANCEL_EARLY = s' = { ...initial, mut: "TIMER_CANCEL_EARLY" }
  action init_NO_REARM = s' = { ...initial, mut: "NO_REARM" }
  action init_CLIENT_RETRIES_UNKNOWN = s' = { ...initial, mut: "CLIENT_RETRIES_UNKNOWN" }
  // New with the finished model, for what the draft could not see.
  action init_RESPONSE_WRONG_LABEL = s' = { ...initial, mut: "RESPONSE_WRONG_LABEL" }
  action init_HANDLER_READS_BUCKET = s' = { ...initial, mut: "HANDLER_READS_BUCKET" }
  action init_SAVE_LATER_FILE_FIRST = s' = { ...initial, mut: "SAVE_LATER_FILE_FIRST" }
  action init_NEVER_RAN_AFTER_RUN = s' = { ...initial, mut: "NEVER_RAN_AFTER_RUN" }
  action init_MOVE_DROPS_UNSAVED = s' = { ...initial, mut: "MOVE_DROPS_UNSAVED" }

  val on = s.mut
  pure def other(t: int): int = if (t == 1) 2 else 1
  def setClient(t: int, c: str): int -> str = s.client.set(t, c)

  // ---- The client ----
  // A client sends Transfer. Only never-ran proves it safe to send again, or the switch sends after unknown too.
  action send(t: int): bool = {
    val c = s.client.get(t)
    all {
      or {
        c == "idle",
        c == "neverRan",
        all { c == "unknown", on == "CLIENT_RETRIES_UNKNOWN", s.debits.get(t) < 2 },
      },
      s' = { ...s, client: setClient(t, "sending"), attempt: s.attempt.set(t, true), clientRetried: s.clientRetried or c != "idle" },
    }
  }
  // The node refuses before any handler ran, so the client holds proof.
  action refuse(t: int): bool = {
    val c = s.client.get(t)
    all {
      or { c == "sending" and s.attempt.get(t), all { c == "waiting", on == "NEVER_RAN_AFTER_RUN" } },
      s' = { ...s, client: setClient(t, "neverRan"), attempt: s.attempt.set(t, false) },
    }
  }
  // The client's own connection breaks. A handler may still run, and may still save.
  action clientBreak(t: int): bool = {
    val c = s.client.get(t)
    all { c == "sending" or c == "waiting", s' = { ...s, client: setClient(t, "unknown") } }
  }

  // ---- Account 1 ----
  // Transfer's handler runs on account 1, on what the handlers before it left. It reaches here from the client,
  // or after the client gave up on it. The design's example treats a repeat as new, and only a client's retry repeats it.
  action handleTransfer(t: int): bool = {
    val after = { balance: s.local1.balance - AMOUNT, pending: s.local1.pending.union(Set(t)), timers: s.local1.timers.union(Set(t)) }
    val c = s.client.get(t)
    all {
      s.attempt.get(t),
      s.held1.length() < HELD_LIMIT,
      s' = { ...s, local1: after, held1: s.held1.append({ kind: "transfer", t: t, after: after }),
             client: if (c == "sending") setClient(t, "waiting") else s.client,
             attempt: s.attempt.set(t, false),
             wire: if (on == "REQUEST_BEFORE_SAVE") s.wire.union(Set({ t: t, origin: s.run1 })) else s.wire },
    }
  }
  // What the gate releases when account 1's work is saved.
  def released1(w: Work1): State =
    if (w.kind == "transfer")
      { ...s, saved1: w.after, debits: s.debits.set(w.t, s.debits.get(w.t) + 1),
        wire: if (on == "REQUEST_BEFORE_SAVE") s.wire else s.wire.union(Set({ t: w.t, origin: s.run1 })),
        client: if (s.client.get(w.t) == "waiting") setClient(w.t, "ok") else s.client }
    else if (w.kind == "resend")
      { ...s, saved1: w.after, wire: s.wire.union(Set({ t: w.t, origin: s.run1 })), resends: s.resends.set(w.t, s.resends.get(w.t) + 1) }
    else { ...s, saved1: w.after }
  // The oldest work reaches the bucket and passes its ownership check. Files land in order.
  action save1 = all {
    s.held1.length() > 0,
    val st = released1(s.held1[0])
    s' = { ...st, held1: s.held1.tail() },
  }
  // Only with the rule removed: a later file counts before an earlier one.
  action save1Late = all {
    on == "SAVE_LATER_FILE_FIRST",
    s.held1.length() == 2,
    val st = released1(s.held1[1])
    s' = { ...st, held1: [s.held1[0]] },
  }
  // A crash of account 1's node. Unsaved work goes, and so do the answers in that node's memory.
  action crash1 = all {
    s.crashes < CRASH_LIMIT,
    val saved = if (on == "TIMER_IN_MEMORY") { ...s.saved1, timers: Set() } else s.saved1
    s' = { ...s, saved1: saved, local1: saved, held1: [], crashes: s.crashes + 1,
           dead: s.dead.union(Set(s.run1)), run1: s.run1 + 1,
           answers: s.answers.filter(x => x.origin != s.run1),
           client: TRANSFERS.mapBy(t => { val c = s.client.get(t) if (c == "waiting" or c == "sending") "unknown" else c }) },
  }
  // Account 1 moves. A handoff waits until its work is saved. Its node stays up, so what it holds still travels.
  action move1 = all {
    s.moves < MOVE_LIMIT,
    s.held1.length() == 0 or on == "MOVE_DROPS_UNSAVED",
    s' = { ...s, moves: s.moves + 1, run1: s.run1 + 1, held1: [], local1: s.saved1 },
  }
  // Ownership moves with nothing handed off, and the old owner learns it has lost the actor. Its unsaved work
  // cannot survive, which the layers below prove, and its client gets the unknown error.
  action fence1 = all {
    s.moves < MOVE_LIMIT,
    s' = { ...s, moves: s.moves + 1, run1: s.run1 + 1, held1: [], local1: s.saved1,
           client: TRANSFERS.mapBy(t => { val c = s.client.get(t) if (c == "waiting") "unknown" else c }) },
  }
  // The timer comes due, and its handler sends the credit again and sets itself again.
  action fire(t: int): bool = {
    val timers = if (on == "NO_REARM") s.local1.timers.exclude(Set(t)) else s.local1.timers
    val after = { ...s.local1, timers: timers }
    all {
      s.local1.timers.contains(t),
      s.local1.pending.contains(t),
      s.resends.get(t) < RESEND_LIMIT,
      s.held1.length() < HELD_LIMIT,
      s' = { ...s, local1: after, held1: s.held1.append({ kind: "resend", t: t, after: after }) },
    }
  }
  // The timer's handler fails, and its changes roll back. That spends a retry. With none left the row goes,
  // as the real code does, which the plan's failure A14 is about. This one write of a library run is one step here.
  action fireFails(t: int): bool = all {
    s.saved1.timers.contains(t),
    s.local1.timers.contains(t),
    s.saved1.pending.contains(t),
    s.held1.length() == 0,
    if (s.retriesLeft.get(t) > 0)
      s' = { ...s, retriesLeft: s.retriesLeft.set(t, s.retriesLeft.get(t) - 1) }
    else {
      val after = { ...s.saved1, timers: s.saved1.timers.exclude(Set(t)) }
      s' = { ...s, saved1: after, local1: after, stranded: s.stranded.union(Set(t)) }
    },
  }

  // ---- Account 2 ----
  // The credit's handler runs, on what the handlers before it left, and looks in `applied`. The reply waits for the save.
  action arrive(x: Sent): bool = {
    val seen = if (on == "HANDLER_READS_BUCKET") s.saved2.applied else s.local2.applied
    val isRepeat = seen.contains(x.t) and on != "NO_DEDUP"
    val after = if (isRepeat) s.local2
      else { balance: s.local2.balance + AMOUNT, applied: s.local2.applied.union(Set(x.t)) }
    all {
      s.wire.contains(x),
      s.held2.length() < HELD_LIMIT,
      s' = { ...s, wire: s.wire.exclude(Set(x)), local2: after,
             held2: s.held2.append({ kind: if (isRepeat) "repeat" else "credit", t: x.t, origin: x.origin, after: after }),
             answers: if (on == "RESPONSE_BEFORE_SAVE") s.answers.union(Set({ label: x.t, origin: x.origin, kind: "reply" })) else s.answers },
    }
  }
  action save2 = all {
    s.held2.length() > 0,
    val w = s.held2[0]
    val st = { ...s, saved2: w.after, held2: s.held2.tail(),
      answers: if (on == "RESPONSE_BEFORE_SAVE" or s.dead.contains(w.origin)) s.answers
        else s.answers.union(Set({ label: w.t, origin: w.origin, kind: "reply" })) }
    if (w.kind == "credit") s' = { ...st, credits: st.credits.set(w.t, st.credits.get(w.t) + 1) }
    else s' = { ...st, repeats: st.repeats + 1 },
  }
  // Account 2's node dies. Its unsaved work goes, and each waiting requester sees a broken connection.
  action crash2 = all {
    s.crashes < CRASH_LIMIT,
    s.held2.length() > 0,
    s' = { ...s, saved2: s.saved2, local2: s.saved2, held2: [], crashes: s.crashes + 1,
           answers: s.answers.union(s.held2.foldl(Set(), (acc, w) =>
             if (s.dead.contains(w.origin)) acc else acc.union(Set({ label: w.t, origin: w.origin, kind: "unknown" })))) },
  }
  // A handler on account 2 fails. Nothing changes, and the Response says so under its label.
  action creditFails(x: Sent): bool = all {
    MORE_ERROR_KINDS,
    s.wire.contains(x),
    s' = { ...s, wire: s.wire.exclude(Set(x)),
           answers: if (s.dead.contains(x.origin)) s.answers else s.answers.union(Set({ label: x.t, origin: x.origin, kind: "handler" })) },
  }
  // No handler ran, as a refusal proves.
  action creditRefused(x: Sent): bool = all {
    MORE_ERROR_KINDS,
    s.wire.contains(x),
    s' = { ...s, wire: s.wire.exclude(Set(x)),
           answers: if (s.dead.contains(x.origin)) s.answers else s.answers.union(Set({ label: x.t, origin: x.origin, kind: "neverRan" })) },
  }
  // A connection breaks with a request on it. The request may be lost, or a frame already read may still run.
  action breakLost(x: Sent): bool = all {
    s.wire.contains(x),
    s' = { ...s, wire: s.wire.exclude(Set(x)),
           answers: if (s.dead.contains(x.origin)) s.answers else s.answers.union(Set({ label: x.t, origin: x.origin, kind: "unknown" })) },
  }
  action breakStillRuns(x: Sent): bool = all {
    s.wire.contains(x),
    not(s.dead.contains(x.origin)),
    not(s.answers.contains({ label: x.t, origin: x.origin, kind: "unknown" })),
    s' = { ...s, answers: s.answers.union(Set({ label: x.t, origin: x.origin, kind: "unknown" })) },
  }
  // A connection breaks with a reply on it.
  action breakReply(x: Answer): bool = all {
    s.answers.contains(x),
    x.kind == "reply",
    s' = { ...s, answers: s.answers.exclude(Set(x)).union(Set({ ...x, kind: "unknown" })) },
  }

  // ---- The Response ----
  // A Response can fail to reach the actor within its budget, and only a metric sees that. The timer covers it.
  action responseLost(x: Answer): bool = all {
    s.answers.contains(x),
    s' = { ...s, answers: s.answers.exclude(Set(x)), dropped: true },
  }
  // A Response reaches account 1, wherever it now runs. A reply clears the transfer its label names, if that is still pending.
  action response(x: Answer): bool = {
    val named = if (on == "RESPONSE_WRONG_LABEL" and TRANSFERS.contains(other(x.label))) other(x.label) else x.label
    val clears = s.local1.pending.contains(named) and (x.kind == "reply" or on == "ERROR_CLEARS")
    val after = { ...s.local1, pending: s.local1.pending.exclude(Set(named)), timers: s.local1.timers.exclude(Set(named)) }
    all {
      s.answers.contains(x),
      not(s.dead.contains(x.origin)),
      s.held1.length() < HELD_LIMIT,
      val st = { ...s, answers: s.answers.exclude(Set(x)), sawKinds: s.sawKinds.union(Set(x.kind)),
        followed: s.followed or x.origin != s.run1, late: s.late or not(s.local1.pending.contains(x.label)),
        misrouted: s.misrouted or named != x.label }
      if (clears)
        s' = { ...st, local1: after, held1: st.held1.append({ kind: "clear", t: named, after: after }),
               saved1: if (on == "TIMER_CANCEL_EARLY") { ...st.saved1, timers: st.saved1.timers.exclude(Set(named)) } else st.saved1 }
      else s' = st,
    }
  }

  action step = {
    nondet t = TRANSFERS.oneOf()
    nondet origin = 1.to(1 + CRASH_LIMIT + MOVE_LIMIT).oneOf()
    nondet kind = Set("reply", "handler", "neverRan", "unknown").oneOf()
    val x = { t: t, origin: origin }
    val y = { label: t, origin: origin, kind: kind }
    any {
      send(t), refuse(t), clientBreak(t), handleTransfer(t), save1, save1Late, crash1, move1, fence1, fire(t), fireFails(t),
      arrive(x), save2, crash2, creditFails(x), creditRefused(x), breakLost(x), breakStillRuns(x), breakReply(y), responseLost(y), response(y),
      s' = s,
    }
  }
  action simStep = step

  // ---- Properties ----
  // The two balances and any pending, unapplied amount add up to the total.
  val moneyConserved = s.saved1.balance + s.saved2.balance
    + TRANSFERS.fold(0, (sum, t) => if (s.saved1.pending.contains(t) and not(s.saved2.applied.contains(t))) sum + AMOUNT else sum) == TOTAL
  // A transfer leaves the pending list only once account 2 has applied it.
  val clearedMeansApplied = TRANSFERS.forall(t => (s.debits.get(t) >= 1 and not(s.saved1.pending.contains(t))) implies s.saved2.applied.contains(t))
  // Account 2 applies each credit once, however often it is asked.
  val creditedOnce = TRANSFERS.forall(t => s.credits.get(t) <= 1)
  // A pending transfer has a timer that will ask again, until its firings have failed too often.
  val pendingHasTimer = TRANSFERS.forall(t => s.saved1.pending.contains(t) implies (s.saved1.timers.contains(t) or s.stranded.contains(t)))
  // A client that saw the unknown error does not take the money twice.
  val debitedOnce = TRANSFERS.forall(t => s.debits.get(t) <= 1)
  // A Response clears the request it names, and no other.
  val responseNamesItsRequest = not(s.misrouted)
  // A client still waiting has a handler's work behind it, so the wait can end. A move that dropped the work would leave it waiting forever.
  val waitingHasWork = TRANSFERS.forall(t => s.client.get(t) == "waiting" implies s.held1.select(w => w.kind == "transfer" and w.t == t).length() > 0)
  val safety = moneyConserved and clearedMeansApplied and creditedOnce and pendingHasTimer and debitedOnce and responseNamesItsRequest and waitingHasWork

  // ---- Witnesses, each false in some reachable state ----
  def done(t: int): bool = s.debits.get(t) == 1 and not(s.saved1.pending.contains(t)) and s.saved2.applied.contains(t)
  val witnessDone = not(TRANSFERS.exists(t => done(t)))
  val witnessBothDone = not(TRANSFERS.forall(t => done(t)))
  val witnessRepeat = s.repeats == 0
  val witnessErrorThenDone = not(s.sawKinds.contains("unknown") and TRANSFERS.exists(t => done(t)))
  val witnessHandlerErrorResponse = not(s.sawKinds.contains("handler"))
  val witnessNeverRanResponse = not(s.sawKinds.contains("neverRan"))
  val witnessResendDone = not(TRANSFERS.exists(t => s.resends.get(t) >= 1 and done(t)))
  val witnessUnknownButSaved = not(TRANSFERS.exists(t => s.client.get(t) == "unknown" and s.debits.get(t) == 1))
  val witnessUnknownNotSaved = not(TRANSFERS.exists(t => s.client.get(t) == "unknown" and s.debits.get(t) == 0))
  val witnessLateResponse = not(s.late and s.sawKinds.contains("reply"))
  val witnessStranded = not(TRANSFERS.exists(t => s.stranded.contains(t) and s.saved1.pending.contains(t) and not(s.saved2.applied.contains(t))))
  val witnessCrashThenDone = not(s.crashes >= 1 and TRANSFERS.exists(t => done(t)))
  // New with the finished model.
  val witnessResponseFollowedMove = not(s.followed)
  val witnessResponseLost = not(s.dropped)
  val witnessClientRetriedNeverRan = not(s.clientRetried and TRANSFERS.exists(t => s.debits.get(t) == 1))
  val witnessTwoHeld = not(s.held1.length() == 2)
  val witnessHandlerReadUnsaved = not(s.held1.length() == 2 and s.held1[0].kind == "transfer" and s.held1[1].kind == "transfer")
}
