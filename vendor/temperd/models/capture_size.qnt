// The last page of a database, through commits folded into one delta.
// Truncation invalidates earlier writes even if the page later regrows.
module capture_size {
  type S = { present: bool, page: int, delta: int, keep: bool }
  var s: S
  pure val initial: S = { present: true, page: 1, delta: 1, keep: false }
  action init = s' = initial
  action init_KEEP = s' = { ...initial, keep: true }
  action shrink = s' = { ...s, present: false, page: 0, delta: if (s.keep) s.delta else 0 }
  action grow = all { not(s.present), s' = { ...s, present: true } }
  action write = all { s.present, s' = { ...s, page: 2, delta: 2 } }
  action step = any { shrink, grow, write }
  val exact = not(s.present) or s.page == s.delta
}
