// Replays an observed Rust run through the actions of timer_entries.qnt. A fact the model does not
// allow, or whose values differ from the model's, rejects the journal.
//
// A claim, a restore and a file each take several requests in Rust and one step here. The journal
// puts each at the moment its effect happens: a claim at the write of the owner record, a restore
// when the database is ready, and a file when the bucket holds it.
module timer_entries_observations {
  import timer_entries.* from "./timer_entries"

  type Fact = { kind: str, n: int, k: int, d: int, id: int, epoch: int, passed: bool, count: int,
    timers: Set[(int, int)] }

  action startJournal = s' = initial

  pure def timersOf(t: Table): Set[(int, int)] =
    NAMES.filter(k => t.timers.get(k) != 0).map(k => (k, t.timers.get(k)))

  action observed(f: Fact): bool = {
    val k = f.kind
    val n = f.n
    if (k == "tick") tick
    else if (k == "claim") claim(n)
    else if (k == "restore") restore(n)
    else if (k == "snapshot_land") snapshotLand(n)
    else if (k == "set") setTimer(n, f.k, f.d)
    else if (k == "cancel") cancelTimer(n, f.k)
    else if (k == "fire") fire(n, f.k)
    else if (k == "reconcile") reconcile(n)
    else if (k == "commit") commit(n)
    else if (k == "rollback") rollback(n)
    else if (k == "wake_stale") wakeStale(n, f.id)
    else if (k == "capture") capture(n)
    else if (k == "upload_land") uploadLand(n)
    else if (k == "check_start") checkStart(n)
    else if (k == "check_read") checkRead(n)
    else if (k == "check_response") checkResponse(n)
    else if (k == "put_land") putLand(f.id)
    else if (k == "put_lost") putLost(f.id)
    // Two tickets can name one entry, so Rust can send two deletes where the model holds one
    // request. The second finds nothing, and changes nothing.
    else if (k == "del_land") {
      if (s.dels.contains(f.id)) delLand(f.id) else all { not(s.bucket.contains(f.id)), s' = s }
    }
    else if (k == "del_lost") delLost(f.id)
    else if (k == "crash") crash(n)
    else if (k == "unload") unload(n)
    else if (k == "late_land") {
      nondet g = s.late.filter(x => x.epoch == f.epoch).oneOf()
      lateLand(g)
    }
    else if (k == "late_lost") {
      nondet g = s.late.filter(x => x.epoch == f.epoch).oneOf()
      lateLost(g)
    }
    else all { false, s' = s }
  }
  def agrees(f: Fact): bool = {
    val k = f.kind
    val n = f.n
    if (k == "tick") s.clock == f.d
    else if (k == "claim") all { s.epoch == f.epoch, s.owner == n }
    else if (k == "restore") timersOf(lastOf(i(n).local)) == f.timers
    else if (k == "set" or k == "cancel" or k == "fire" or k == "reconcile") i(n).open.entry == f.id
    else if (k == "check_start") i(n).batch.length() == f.count
    else if (k == "check_read" or k == "check_response") k == "check_response" or i(n).checkOK == f.passed
    else true
  }
  action checked(f: Fact): bool = observed(f).expect(agrees(f) and safety)
}
