// Each input recomputes the delay. A busy queue can cross the deadline
// without ever timing out. Drain changes admission, not outstanding work.
module busy_node {
  type S = { now: int, told: bool, draining: bool, outstanding: int, bad: bool, mut: str }
  var s: S
  pure val initial: S = { now: 0, told: false, draining: false, outstanding: 0, bad: false, mut: "" }
  action init = s' = initial
  action init_SKIP = s' = { ...initial, mut: "skip" }
  action init_ADMIT = s' = { ...initial, mut: "admit" }
  val immediate = s.now >= 1 and not(s.told) and s.mut != "skip"
  action input = all { s.now < 2, s' = { ...s, now: s.now + 1 } }
  action tick = all { immediate, s' = { ...s, told: true } }
  action drain = s' = { ...s, draining: true }
  action send(budget: bool): bool = all {
    s.outstanding < 2,
    not(s.draining) or budget or s.mut == "admit",
    s' = { ...s, outstanding: s.outstanding + 1, bad: s.draining and not(budget) }
  }
  action finish = all { s.outstanding > 0, s' = { ...s, outstanding: s.outstanding - 1 } }
  action step = any { input, tick, drain, send(true), send(false), finish }
  val safe = not(s.bad) and (s.now < 1 or s.told or immediate) and not(s.told and immediate)
}
