// Two starts of one node, racing a legacy lease after a clock regression.
// The counter CAS is atomic here. boot_counter covers lost answers to that CAS.
module lease_start {
  pure val starts = Set(1, 2)
  type S = { counter: int, lease: int, revision: int, boot: int -> int,
             tag: int -> int, bad: bool, mut: str }
  var s: S
  pure val initial: S = { counter: 0, lease: 4, revision: 1,
    boot: starts.mapBy(_ => 0), tag: starts.mapBy(_ => 0), bad: false, mut: "" }
  action init = s' = initial
  action init_NO_FLOOR = s' = { ...initial, mut: "floor" }
  action init_NO_FENCE = s' = { ...initial, mut: "fence" }
  action allocate(p: int): bool = {
    val n = if (s.counter < s.lease and s.mut != "floor") s.lease + 1 else s.counter + 1
    all {
      s.boot.get(p) == 0,
      s' = { ...s, counter: n, boot: s.boot.set(p, n), bad: n <= s.lease }
    }
  }
  action read(p: int): bool = all {
    s.boot.get(p) > 0, s.tag.get(p) == 0,
    s.boot.get(p) > s.lease or s.mut == "fence",
    s' = { ...s, tag: s.tag.set(p, s.revision) }
  }
  action replace(p: int): bool = all {
    s.tag.get(p) == s.revision,
    s' = { ...s, revision: s.revision + 1, lease: s.boot.get(p), bad: s.boot.get(p) <= s.lease }
  }
  action step = {
    nondet p = starts.oneOf()
    any { allocate(p), read(p), replace(p), s' = s }
  }
  val ordered = not(s.bad)
}
