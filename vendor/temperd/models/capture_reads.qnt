// A pinned commit and two reads: the WAL and a page needed for a snapshot.
// A failed read must leave the previous baseline and the pending commit intact.
module capture_reads {
  type S = { committed: int, captured: int, image: int, lost: bool, ignore: bool }
  var s: S
  pure val initial: S = { committed: 0, captured: 0, image: 0, lost: false, ignore: false }
  action init = s' = initial
  action init_IGNORE = s' = { ...initial, ignore: true }
  action commit = all {
    s.committed < 2,
    s' = { ...s, committed: s.committed + 1 }
  }
  action capture(logOk: bool, pageOk: bool): bool = {
    val readable = logOk and pageOk
    s' = if (readable or s.ignore)
      { ...s, captured: s.committed, image: if (readable) s.committed else 0, lost: not(readable) }
    else s
  }
  action step = any { commit, capture(true, true), capture(false, true), capture(true, false) }
  val complete = not(s.lost) and s.image == s.captured and s.captured <= s.committed
}
