// One actor's timers on one node: which timer fires, when, and what a failure
// or a crash leaves behind. "saved" is the local database and "stored" is what a restart returns.
// Entries, owners and files are in timer_entries.qnt.
module timer_firing {
  pure val NAMES = Set(1, 2, 3)
  pure val DEADLINES = Set(1, 2, 3)
  pure val RETRIES = Set(0, 1)
  pure val MAX_CLOCK = 5
  pure val MAX_GENS = 5
  pure val MESSAGES = Set(1, 2, 3)
  pure val MAILBOX_LIMIT = 2
  pure val BACKOFF = 1

  // gen numbers one setting of a timer. given and fails are ghost fields used by properties. A row that
  // gaveUp has spent its retries, and its next run tells the actor so.
  type Row = { gen: int, deadline: int, retries: int, attempt: int, given: int, fails: int, failedAt: int, gaveUp: bool }
  // The ghost sets are saved with the table, so a crash undoes them with it. heard holds the settings
  // whose give-up run committed.
  type Table = { rows: int -> Row, everSet: Set[int], fired: Set[int], cancelled: Set[int], replaced: Set[int],
    gaveUp: Set[int], heard: Set[int], failedWrites: Set[int] }
  type Running = { kind: str, name: int, gen: int, deadline: int, startedAt: int, earlierWaiting: bool,
    rowExisted: bool, firedBefore: bool, attempt: int, wrote: bool, previous: Set[int], earlyRetry: bool, giveUp: bool }
  type State = {
    clock: int,
    // saved is committed, txn is the running handler's uncommitted copy, stored survives a crash.
    saved: Table, txn: Table, stored: Table,
    // Every setting and attempt that ever started, so a run can tell it is a repeat. Not undone by a crash.
    started: Set[(int, int)], repeats: int,
    // The core's memory of the earliest deadline. It can lag behind the table.
    hint: int,
    mailbox: List[int], cur: Running,
    last: str, timerStreak: int, messageStreak: int,
    // Rolled-back timers whose retry run has not committed yet. Memory, so a crash clears it.
    awaitingRetry: Set[int],
    nextGen: int, sent: Set[int],
    mut: str
  }
  var s: State

  pure val noRow: Row = { gen: 0, deadline: 0, retries: 0, attempt: 0, given: 0, fails: 0, failedAt: 0, gaveUp: false }
  pure val emptyTable: Table = { rows: NAMES.mapBy(_ => noRow), everSet: Set(), fired: Set(), cancelled: Set(),
    replaced: Set(), gaveUp: Set(), heard: Set(), failedWrites: Set() }
  pure val noRun: Running = { kind: "none", name: 0, gen: 0, deadline: 0, startedAt: 0, earlierWaiting: false,
    rowExisted: false, firedBefore: false, attempt: 0, wrote: false, previous: Set(), earlyRetry: false, giveUp: false }
  pure val initial: State = { clock: 0, saved: emptyTable, txn: emptyTable, stored: emptyTable, started: Set(), repeats: 0, hint: 0, mailbox: [], cur: noRun,
    last: "none", timerStreak: 0, messageStreak: 0, awaitingRetry: Set(), nextGen: 1, sent: Set(), mut: "NONE" }
  action init = s' = initial
  action initMut(name: str): bool = s' = { ...initial, mut: name }
  action init_FIRE_EARLY = s' = { ...initial, mut: "FIRE_EARLY" }
  action init_ANY_ORDER = s' = { ...initial, mut: "ANY_ORDER" }
  action init_STALE_ROW = s' = { ...initial, mut: "STALE_ROW" }
  action init_KEEP_ROW_AFTER_FIRE = s' = { ...initial, mut: "KEEP_ROW_AFTER_FIRE" }
  action init_DELETE_AT_START = s' = { ...initial, mut: "DELETE_AT_START" }
  action init_SPEND_AT_START = s' = { ...initial, mut: "SPEND_AT_START" }
  action init_NO_RETRY_SPEND = s' = { ...initial, mut: "NO_RETRY_SPEND" }
  action init_RETRY_FOREVER = s' = { ...initial, mut: "RETRY_FOREVER" }
  action init_DELETE_ON_GIVE_UP = s' = { ...initial, mut: "DELETE_ON_GIVE_UP" }
  action init_RETRY_NOT_FIRST = s' = { ...initial, mut: "RETRY_NOT_FIRST" }
  action init_NO_BACKOFF = s' = { ...initial, mut: "NO_BACKOFF" }
  action init_KEEP_FAILED_WRITES = s' = { ...initial, mut: "KEEP_FAILED_WRITES" }
  action init_ENQUEUE_DUE = s' = { ...initial, mut: "ENQUEUE_DUE" }
  action init_TIMERS_FIRST = s' = { ...initial, mut: "TIMERS_FIRST" }
  action init_MESSAGES_FIRST = s' = { ...initial, mut: "MESSAGES_FIRST" }

  // Deadline order, with the name breaking ties.
  pure def firstDue(t: Table, now: int): int =
    NAMES.fold(0, (b, k) => {
      val r = t.rows.get(k)
      if (r.gen == 0 or r.deadline > now) b
      else if (b == 0) k
      else if (r.deadline < t.rows.get(b).deadline or (r.deadline == t.rows.get(b).deadline and k < b)) k
      else b })
  pure def earliestOf(t: Table): int =
    NAMES.fold(0, (b, k) => { val d = t.rows.get(k).deadline
      if (t.rows.get(k).gen != 0 and (b == 0 or d < b)) d else b })
  def idle = s.cur.kind == "none"
  def dueNow = firstDue(s.saved, s.clock)
  def hintDue = s.hint != 0 and s.hint <= s.clock
  def anyDue = dueNow != 0 and hintDue

  action tick = all { s.clock < MAX_CLOCK, s' = { ...s, clock: s.clock + 1 } }
  action send(m) = all { not(s.sent.contains(m)), s.mailbox.length() < MAILBOX_LIMIT,
    s' = { ...s, sent: s.sent.union(Set(m)), mailbox: s.mailbox.append(m) } }
  action store = all { s.stored != s.saved, s' = { ...s, stored: s.saved } }
  // The core learns the table's earliest deadline, from a commit or a load.
  action learn = all { s.hint != earliestOf(s.saved), s' = { ...s, hint: earliestOf(s.saved) } }
  action crash = s' = { ...s, saved: s.stored, txn: s.stored, hint: earliestOf(s.stored), mailbox: [], cur: noRun, awaitingRetry: Set(),
    last: "none", timerStreak: 0, messageStreak: 0 }

  // ---- Choosing what runs next ----
  // With both waiting, a message and a timer take turns, so neither can starve the other.
  def timerTurn = if (s.mut == "TIMERS_FIRST") true
    else if (s.mut == "MESSAGES_FIRST") s.mailbox.length() == 0
    else s.last != "timer" or s.mailbox.length() == 0
  def messageTurn = if (s.mut == "MESSAGES_FIRST") true
    else if (s.mut == "TIMERS_FIRST") not(anyDue)
    else s.last != "message" or not(anyDue)
  def retryClear = s.mut == "RETRY_NOT_FIRST" or s.awaitingRetry.size() == 0
  action startMessage = all { idle, retryClear, s.mailbox.length() > 0, messageTurn,
    s' = { ...s, mailbox: s.mailbox.slice(1, s.mailbox.length()),
      cur: { ...noRun, kind: "message", name: s.mailbox[0], startedAt: s.clock }, txn: s.saved,
      last: "message", timerStreak: 0,
      messageStreak: if (anyDue) s.messageStreak + 1 else 0 } }
  // The transaction reads the next due row, so a timer cancelled or replaced since the core's
  // last look does not run. STALE_ROW trusts memory, and ANY_ORDER takes any due row.
  action startTimer(any_k) = {
    val k = if (s.mut == "ANY_ORDER" or s.mut == "STALE_ROW" or s.mut == "FIRE_EARLY") any_k else dueNow
    val r = s.saved.rows.get(k)
    val early = if (s.mut == "DELETE_AT_START") { ...s.saved, rows: s.saved.rows.set(k, noRow) }
      else if (s.mut == "SPEND_AT_START") { ...s.saved, rows: s.saved.rows.set(k, { ...r, retries: r.retries - 1 }) }
      else s.saved
    val due = if (s.mut == "FIRE_EARLY") r.gen != 0 else if (s.mut == "STALE_ROW") hintDue else r.gen != 0 and r.deadline <= s.clock
    all { idle, retryClear, k != 0, due, s.mut == "FIRE_EARLY" or hintDue, timerTurn,
      s' = { ...s,
        cur: { kind: "timer", name: k, gen: r.gen, deadline: r.deadline, startedAt: s.clock,
          earlierWaiting: firstDue(s.saved, s.clock) != 0 and r.gen != 0
            and s.saved.rows.get(firstDue(s.saved, s.clock)).deadline < r.deadline,
          rowExisted: r.gen != 0, firedBefore: s.stored.fired.contains(r.gen),
          attempt: r.attempt, wrote: false, previous: Set(), earlyRetry: s.awaitingRetry.contains(k), giveUp: r.gaveUp },
        started: s.started.union(Set((r.gen, r.attempt))),
        // Whether a firing has repeated. It stops at 1, so the state space stays finite.
        repeats: if (s.started.contains((r.gen, r.attempt))) 1 else s.repeats,
        // DELETE_AT_START and SPEND_AT_START save a change before the handler runs.
        saved: early,
        txn: early,
        stored: if (s.mut == "DELETE_AT_START" or s.mut == "SPEND_AT_START") early else s.stored,
        last: "timer", messageStreak: 0,
        timerStreak: if (s.mailbox.length() > 0) s.timerStreak + 1 else 0 } }
  }
  // ENQUEUE_DUE is the shape this design avoids: due timers join the mailbox.
  action enqueueDue(k) = all { s.mut == "ENQUEUE_DUE", s.saved.rows.get(k).gen != 0, s.saved.rows.get(k).deadline <= s.clock,
    s.mailbox.length() < 5, s' = { ...s, mailbox: s.mailbox.append(0 - k) } }

  // ---- What a handler does. All of it joins its transaction. ----
  action handlerSet(k, d, n) = { val g = s.nextGen val old = s.txn.rows.get(k)
    all { s.cur.kind != "none", g <= MAX_GENS,
      s' = { ...s, nextGen: g + 1, cur: { ...s.cur, wrote: true },
        txn: { ...s.txn, rows: s.txn.rows.set(k, { gen: g, deadline: d, retries: n, attempt: 0, given: n, fails: 0, failedAt: 0, gaveUp: false }),
          everSet: s.txn.everSet.union(Set(g)),
          replaced: if (old.gen != 0) s.txn.replaced.union(Set(old.gen)) else s.txn.replaced } } } }
  action handlerCancel(k) = { val old = s.txn.rows.get(k)
    all { s.cur.kind != "none", old.gen != 0,
      s' = { ...s, cur: { ...s.cur, wrote: true },
        txn: { ...s.txn, rows: s.txn.rows.set(k, noRow), cancelled: s.txn.cancelled.union(Set(old.gen)) } } } }

  // A success commits. A timer's row goes with it, unless the handler set the name again. A give-up
  // run's success says the actor heard of it, and is no firing.
  action succeed = { val k = s.cur.name val r = s.txn.rows.get(k)
    val ended = if (s.cur.giveUp) { ...s.txn, heard: s.txn.heard.union(Set(s.cur.gen)) }
      else { ...s.txn, fired: s.txn.fired.union(Set(s.cur.gen)) }
    all { s.cur.kind != "none",
      s' = { ...s, cur: noRun,
        saved: if (s.cur.kind == "timer" and s.mut != "KEEP_ROW_AFTER_FIRE" and r.gen == s.cur.gen)
            { ...ended, rows: ended.rows.set(k, noRow) }
          else if (s.cur.kind == "timer") ended
          else s.txn } } }

  // A failure rolls the handler back. A timer's retry is a separate run, which goes next.
  action failRun = { val k = s.cur.name
    val kept = if (s.mut == "KEEP_FAILED_WRITES" and s.cur.wrote)
        { ...s.txn, failedWrites: s.txn.failedWrites.union(Set(s.cur.gen + 100)) } else s.saved
    all { s.cur.kind != "none",
      s' = { ...s, cur: noRun, txn: kept, saved: kept,
        awaitingRetry: if (s.cur.kind == "timer" and kept.rows.get(k).gen == s.cur.gen)
            s.awaitingRetry.union(Set(k)) else s.awaitingRetry } } }
  // The retry run, in a commit of its own: spend one retry and set the next deadline, or give up.
  // Only the failures it sees count, so a crash before this commit spends nothing. A give-up keeps the
  // row, due now, so the actor hears of it next, and a failed give-up run waits for the backoff and
  // spends nothing. DELETE_ON_GIVE_UP deletes the row, so the actor never hears.
  action retryRun(k) = { val cur = s.saved.rows.get(k)
    val after = if (cur.gen == 0) s.saved
      else if (cur.gaveUp) { ...s.saved, rows: s.saved.rows.set(k, { ...cur,
          deadline: if (s.mut == "NO_BACKOFF") cur.deadline else s.clock + BACKOFF }) }
      else if (cur.retries == 0 and s.mut == "DELETE_ON_GIVE_UP")
        { ...s.saved, rows: s.saved.rows.set(k, noRow), gaveUp: s.saved.gaveUp.union(Set(cur.gen)) }
      else if (cur.retries == 0 and s.mut != "RETRY_FOREVER")
        { ...s.saved, rows: s.saved.rows.set(k, { ...cur, gaveUp: true, deadline: s.clock }),
          gaveUp: s.saved.gaveUp.union(Set(cur.gen)) }
      else { ...s.saved, rows: s.saved.rows.set(k, { ...cur,
          retries: if (s.mut == "NO_RETRY_SPEND" or s.mut == "RETRY_FOREVER") cur.retries else cur.retries - 1,
          attempt: cur.attempt + 1, fails: cur.fails + 1, failedAt: s.clock,
          deadline: if (s.mut == "NO_BACKOFF") cur.deadline else s.clock + BACKOFF }) }
    all { idle, s.awaitingRetry.contains(k),
      s' = { ...s, saved: after, txn: after, awaitingRetry: s.awaitingRetry.exclude(Set(k)) } } }

  action step = {
    nondet k = NAMES.oneOf()
    nondet d = DEADLINES.oneOf()
    nondet n = RETRIES.oneOf()
    nondet m = MESSAGES.oneOf()
    any { tick, send(m), store, learn, crash, startMessage, startTimer(k), enqueueDue(k),
      handlerSet(k, d, n), handlerCancel(k), succeed, failRun, retryRun(k) }
  }
  action simStep = {
    nondet c = 0.to(29).oneOf()
    nondet k = NAMES.oneOf()
    nondet d = DEADLINES.oneOf()
    nondet n = RETRIES.oneOf()
    nondet m = MESSAGES.oneOf()
    if (c == 0) crash else any { tick, send(m), store, learn, startMessage, startTimer(k), enqueueDue(k),
      handlerSet(k, d, n), handlerCancel(k), succeed, failRun, retryRun(k) }
  }

  // ---- Properties ----
  // G1: no timer handler starts before its deadline, by this node's clock.
  val firesOnlyWhenDue = s.cur.kind != "timer" or not(s.cur.rowExisted) or s.cur.deadline <= s.cur.startedAt
  // G2: a timer cancelled or replaced in a saved change never fires under its old setting.
  val firesOnlyLiveRows = s.cur.kind != "timer" or s.cur.rowExisted
  // G3: a setting whose firing is stored never fires again.
  val storedFiringNotRepeated = s.cur.kind != "timer" or not(s.cur.firedBefore)
  // G3: a stored timer ends only by firing, a cancel, a replacement or a give-up its actor heard.
  val noTimerLost = s.stored.everSet.forall(g =>
    NAMES.exists(k => s.stored.rows.get(k).gen == g) or s.stored.fired.contains(g) or s.stored.cancelled.contains(g)
    or s.stored.replaced.contains(g) or s.stored.heard.contains(g))
  // G3: each failure seen spends one retry, and a crash spends none.
  pure def retriesAdd(t: Table): bool = NAMES.forall(k => { val r = t.rows.get(k)
    r.gen == 0 or (r.retries + r.fails == r.given and r.attempt == r.fails) })
  val retriesAccountedFor = retriesAdd(s.saved) and retriesAdd(s.stored)
  // G3: a retry waits for its backoff.
  val retryWaitsForBackoff = NAMES.forall(k => { val r = s.saved.rows.get(k)
    r.gen == 0 or r.fails == 0 or r.deadline >= r.failedAt + BACKOFF })
  // G3: nothing a failed handler wrote is saved.
  val failedWritesUndone = s.saved.failedWrites.size() == 0
  // G3: the library stops once the author's retries are spent.
  val retriesBounded = NAMES.forall(k => { val r = s.saved.rows.get(k) r.gen == 0 or r.fails <= r.given })
  // G4: nothing earlier is waiting when a timer starts.
  val firesInOrder = s.cur.kind != "timer" or not(s.cur.earlierWaiting)
  // F7: due timers stay out of the mailbox, so a burst cannot fill it.
  val mailboxHoldsOnlyMessages = s.mailbox.length() <= MAILBOX_LIMIT and s.mailbox.foldl(true, (acc, m) => acc and m > 0)
  // Open point in the design: neither kind of work starves the other.
  val messagesNotStarved = s.timerStreak <= 1
  val timersNotStarved = s.messageStreak <= 1
  // G3: the next firing waits for the retry run, so a failure cannot repeat with no backoff.
  val retryRunsBeforeNextFiring = s.cur.kind != "timer" or not(s.cur.earlyRetry)
  val safety = firesOnlyWhenDue and firesOnlyLiveRows and storedFiringNotRepeated and noTimerLost and retriesAccountedFor
    and retryWaitsForBackoff and failedWritesUndone and retriesBounded and firesInOrder and mailboxHoldsOnlyMessages
    and messagesNotStarved and timersNotStarved and retryRunsBeforeNextFiring

  val witnessFired = s.saved.fired.size() == 0
  val witnessRetried = not(NAMES.exists(k => s.saved.rows.get(k).fails > 0))
  val witnessGaveUp = s.saved.gaveUp.size() == 0
  val witnessRepeatAfterCrash = s.repeats == 0
  val witnessReplaced = s.saved.replaced.size() == 0
  val witnessCancelled = s.saved.cancelled.size() == 0
  val witnessTwoInOrder = s.saved.fired.size() < 2
  // A timer started while a message waited, and a message started while a timer was due.
  val witnessTimerTookTurn = s.timerStreak == 0
  val witnessMessageTookTurn = s.messageStreak == 0
}
