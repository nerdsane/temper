// A node's boot counter: `crates/ownership/src/boot.rs`. Every start of one node number reads `boots/<node>.json` and writes
// the next number on the condition that the record is still the one it read. A write's answer can be lost, and the write can
// then land while its sender has moved on. An ETag is a hash of the content and the content only grows, so here the number a
// write read stands for the ETag it names.
//
// The rule: a start holds a number only once its own write was stored, so no two starts hold one number.
// The switches break it. NO_CONDITION is a write that ignores what it read. TRUST_UNKNOWN takes a lost answer for a stored write.
//
//   python3 scripts/boot_model.py
module boot_counter {
  pure val PROCESSES = Set(1, 2)
  // Starts of all processes together. A process that started again is how a supervisor fights.
  pure val START_LIMIT = 3
  pure val LOSS_LIMIT = 2

  type Write = { by: int, start: int, read: int, wants: int }
  type Held = { by: int, start: int, boot: int }
  type Process = { phase: str, start: int, read: int, wants: int }
  type State = {
    counter: int,
    procs: int -> Process,
    flying: Set[Write],
    held: Set[Held],
    starts: int,
    losses: int,
    late: bool,
    mut: str,
  }
  var s: State

  pure val initial: State = {
    counter: 0,
    procs: PROCESSES.mapBy(_ => { phase: "off", start: 0, read: 0, wants: 0 }),
    flying: Set(),
    held: Set(),
    starts: 0,
    losses: 0,
    late: false,
    mut: "NONE",
  }
  action init = s' = initial
  action init_NO_CONDITION = s' = { ...initial, mut: "NO_CONDITION" }
  action init_TRUST_UNKNOWN = s' = { ...initial, mut: "TRUST_UNKNOWN" }

  def updated(p: int, f: Process): int -> Process = s.procs.set(p, f)

  action start(p: int): bool = all {
    s.procs.get(p).phase.in(Set("off", "held")),
    s.starts < START_LIMIT,
    s' = { ...s, starts: s.starts + 1, procs: updated(p, { phase: "read", start: s.starts + 1, read: 0, wants: 0 }) },
  }
  // A read. A read's answer that is lost only costs a try, so it is not a step here.
  action read(p: int): bool = all {
    s.procs.get(p).phase == "read",
    s' = { ...s, procs: updated(p, { ...s.procs.get(p), phase: "write", read: s.counter, wants: s.counter + 1 }) },
  }
  action write(p: int): bool = {
    val f = s.procs.get(p)
    all {
      f.phase == "write",
      s' = { ...s,
        procs: updated(p, { ...f, phase: "waiting" }),
        flying: s.flying.union(Set({ by: p, start: f.start, read: f.read, wants: f.wants })),
      },
    }
  }
  // The store takes a write. Its sender hears the answer only if it still waits for this write.
  action land(w: Write): bool = {
    val stored = s.mut == "NO_CONDITION" or s.counter == w.read
    val f = s.procs.get(w.by)
    val waiting = f.phase == "waiting" and f.start == w.start and f.wants == w.wants
    all {
      w.in(s.flying),
      s' = { ...s,
        flying: s.flying.exclude(Set(w)),
        counter: if (stored) w.wants else s.counter,
        late: s.late or (stored and not(waiting)),
        procs: if (waiting) updated(w.by, { ...f, phase: if (stored) "stored" else "read" }) else s.procs,
      },
    }
  }
  // The answer does not come, and the write may land later.
  action lost(p: int): bool = {
    val f = s.procs.get(p)
    all {
      f.phase == "waiting",
      s.losses < LOSS_LIMIT,
      s' = { ...s, losses: s.losses + 1, procs: updated(p, { ...f, phase: if (s.mut == "TRUST_UNKNOWN") "stored" else "read" }) },
    }
  }
  action hold(p: int): bool = {
    val f = s.procs.get(p)
    all {
      f.phase == "stored",
      s' = { ...s, procs: updated(p, { ...f, phase: "held" }), held: s.held.union(Set({ by: p, start: f.start, boot: f.wants })) },
    }
  }
  action step = any {
    nondet p = oneOf(PROCESSES)
    any { start(p), read(p), write(p), lost(p), hold(p) },
    all { s.flying != Set(), nondet w = oneOf(s.flying) land(w) },
  }

  // No two starts hold one number.
  val distinct = s.held.forall(a => s.held.forall(b => (a.boot == b.boot) implies (a == b)))
  // The counter passed every number a start holds, so a later read cannot hand one out again.
  val withinCounter = s.held.forall(a => a.boot <= s.counter)
  val rule = distinct and withinCounter

  // Witnesses, each of which TLC must break, so the run reaches what it claims to cover.
  val noThreeStartsHold = s.held.size() < 3
  val noWriteLandsLate = not(s.late)
  // A write landed late and left a number no start holds, which is harmless and is why boots can have gaps.
  val noGap = not(s.held.size() == 2 and s.flying == Set() and s.late and s.counter > 2)
}
