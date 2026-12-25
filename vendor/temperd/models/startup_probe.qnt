// A node's startup check of its store: `crates/ownership/src/lease.rs`. Each start writes `probes/<node>/<boot>` four
// times: Create (if absent), Duplicate (if absent, must be refused), Replace (if it is the one Create stored, must store),
// Stale (if it is the one Create stored, must be refused), and runs only if every answer is the one expected. A boot
// number is used again only after its counter was lost, and then the Create of the later start is refused, so the
// later start stops rather than run under a number that ran. Here every process holds the same number.
//
// A write's answer can be lost, and the write can then land while its sender has moved on. A start whose answer was
// lost reads the probe: each write carries a mark unique to its start (a 128-bit nonce drawn at random for it; here
// the start's own id, `by`), so the read says whether its own Create or Replace landed. Duplicate and Stale can never store against a store that keeps its
// conditions, so they are asked again as they are. An ETag is a fresh number for each stored write.
//
// The rule: no two starts pass the check under one number.
// The switches. NO_CONDITION is a store that ignores conditions, which the check must still catch with its retries
// (noPassOnIgnoringStore). TRUST_CONTENT takes
// a probe of the right step as its own whoever's mark it holds. STOP_ON_LOSS is the check before the retry: a lost
// answer stops the start (t-v2-startup-check-stops-on-one-store-failure).
//
//   python3 scripts/startup_probe_model.py
module startup_probe {
  pure val PROCESSES = Set(1, 2)
  pure val LOSS_LIMIT = 2

  // A write: its start, the step it is (1 Create, 2 Duplicate, 3 Replace, 4 Stale), whether its condition is "absent"
  // (else it names the ETag it must match), and which try of its sender it is.
  type Write = { by: int, step: int, absent: bool, tag: int, attempt: int }
  type Probe = { exists: bool, by: int, step: int, tag: int }
  // A start's phase: off, send (its next write is `step`), wait (for that write's answer), read (after a lost one),
  // passed or stopped. `first` is the ETag its Create stored.
  type Process = { phase: str, step: int, first: int, attempt: int, lost: bool }
  type State = {
    probe: Probe,
    tags: int,
    procs: int -> Process,
    flying: Set[Write],
    losses: int,
    lostThenPassed: bool,
    mut: str,
  }
  var s: State

  pure val initial: State = {
    probe: { exists: false, by: 0, step: 0, tag: 0 },
    tags: 0,
    procs: PROCESSES.mapBy(_ => { phase: "off", step: 0, first: 0, attempt: 0, lost: false }),
    flying: Set(),
    losses: 0,
    lostThenPassed: false,
    mut: "NONE",
  }
  action init = s' = initial
  action init_NO_CONDITION = s' = { ...initial, mut: "NO_CONDITION" }
  action init_TRUST_CONTENT = s' = { ...initial, mut: "TRUST_CONTENT" }
  action init_STOP_ON_LOSS = s' = { ...initial, mut: "STOP_ON_LOSS" }

  def updated(p: int, f: Process): int -> Process = s.procs.set(p, f)

  action start(p: int): bool = all {
    s.procs.get(p).phase == "off",
    s' = { ...s, procs: updated(p, { ...s.procs.get(p), phase: "send", step: 1 }) },
  }
  action send(p: int): bool = {
    val f = s.procs.get(p)
    val absent = f.step == 1 or f.step == 2
    all {
      f.phase == "send",
      s' = { ...s,
        procs: updated(p, { ...f, phase: "wait", attempt: f.attempt + 1 }),
        flying: s.flying.union(Set({ by: p, step: f.step, absent: absent, tag: if (absent) 0 else f.first, attempt: f.attempt + 1 })),
      },
    }
  }
  // What a start does with the answer to its own write: whether it stored, and the ETag it stored under. A Create or a
  // Replace asked again after a lost answer that is refused may have been refused for its own earlier try, which landed
  // late, so the start reads the probe rather than stop.
  def answered(f: Process, stored: bool, tag: int): Process =
    if (f.step == 1) { if (stored) { ...f, phase: "send", step: 2, first: tag } else if (f.lost) { ...f, phase: "read" } else { ...f, phase: "stopped" } }
    else if (f.step == 2) { if (stored) { ...f, phase: "stopped" } else { ...f, phase: "send", step: 3 } }
    else if (f.step == 3) { if (stored) { ...f, phase: "send", step: 4 } else if (f.lost) { ...f, phase: "read" } else { ...f, phase: "stopped" } }
    else { if (stored) { ...f, phase: "stopped" } else { ...f, phase: "passed" } }

  // The store takes a write. Its sender hears the answer only if it still waits for this write.
  action land(w: Write): bool = {
    val stored = s.mut == "NO_CONDITION" or (if (w.absent) not(s.probe.exists) else s.probe.exists and s.probe.tag == w.tag)
    val tag = s.tags + 1
    val f = s.procs.get(w.by)
    val waiting = f.phase == "wait" and f.step == w.step and f.attempt == w.attempt
    val after = answered(f, stored, tag)
    all {
      w.in(s.flying),
      s' = { ...s,
        flying: s.flying.exclude(Set(w)),
        probe: if (stored) { exists: true, by: w.by, step: w.step, tag: tag } else s.probe,
        tags: if (stored) tag else s.tags,
        procs: if (waiting) updated(w.by, after) else s.procs,
        lostThenPassed: s.lostThenPassed or (waiting and after.phase == "passed" and f.lost),
      },
    }
  }
  // The answer does not come, and the write may land later. A Create or a Replace may have stored, so the start reads
  // the probe; a Duplicate or a Stale cannot have, so it is asked again.
  action lost(p: int): bool = {
    val f = s.procs.get(p)
    val after = if (s.mut == "STOP_ON_LOSS") "stopped" else if (f.step == 1 or f.step == 3) "read" else "send"
    all {
      f.phase == "wait",
      s.losses < LOSS_LIMIT,
      s' = { ...s, losses: s.losses + 1, procs: updated(p, { ...f, phase: after, lost: true }) },
    }
  }
  // A read of the probe after a lost answer. A read's own lost answer only costs a try, so it is not a step here.
  action read(p: int): bool = {
    val f = s.procs.get(p)
    val o = s.probe
    val mine = o.by == p or s.mut == "TRUST_CONTENT"
    val heard =
      if (f.step == 1) {
        if (not(o.exists)) { ...f, phase: "send" }
        else if (mine and o.step == 1) { ...f, phase: "send", step: 2, first: o.tag }
        else { ...f, phase: "stopped" }
      } else {
        if (o.exists and mine and o.step == 1 and o.tag == f.first) { ...f, phase: "send" }
        else if (o.exists and mine and o.step == 3 and o.tag != f.first) { ...f, phase: "send", step: 4 }
        else { ...f, phase: "stopped" }
      }
    all {
      f.phase == "read",
      s' = { ...s, procs: updated(p, heard) },
    }
  }
  action step = any {
    nondet p = oneOf(PROCESSES)
    any { start(p), send(p), lost(p), read(p) },
    all { s.flying != Set(), nondet w = oneOf(s.flying) land(w) },
  }

  val passed = PROCESSES.filter(p => s.procs.get(p).phase == "passed")
  // No two starts pass the check under one number.
  val rule = passed.size() <= 1
  // A store that ignores conditions passes no start: Duplicate stores where it must be refused. The retry keeps that.
  val noPassOnIgnoringStore = not(s.mut == "NO_CONDITION" and passed.size() > 0)

  // Witnesses, each of which TLC must break, so the run reaches what it claims to cover.
  // A start whose answer was lost still passes: the retry's point. With STOP_ON_LOSS it holds.
  val noPassAfterLoss = not(s.lostThenPassed)
  // Some start passes at all.
  val nonePass = passed.size() == 0
  // A later start is stopped by an earlier one's probe, the check's purpose.
  val noneStoppedByAnother = not(PROCESSES.exists(p => s.procs.get(p).phase == "stopped") and passed.size() == 1)
}
