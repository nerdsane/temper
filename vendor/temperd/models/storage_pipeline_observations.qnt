// Replays an observed Rust execution through the actions of storage_pipeline.qnt. A fact
// the model does not allow, or whose values differ from the model's, rejects the journal.
//
// The model's pages are not SQLite's pages, so a file is compared by what it holds when
// read through SQLite: the commits the bytes on the wire rebuild to.
//
// Four facts can be no-ops. The model keeps one copy of a file in flight where a real
// retry can leave several, so a landing or failure of a copy it no longer holds changes
// nothing. A checkpoint with nothing to copy also changes nothing, but it still has to
// be one the capturer was allowed to run. Installing an actor writes log frames the model
// does not have, so SQLite can restart a log the model holds as empty. That changes
// nothing either, under the same conditions as any other restart.
module storage_pipeline_observations {
  import storage_pipeline.* from "./storage_pipeline"

  type Fact = { kind: str, t: int, snapshot: bool, seq: int, view: List[int], bound: int }

  action startJournal = s' = initialState(NONE)

  action observed(f: Fact): bool = {
    val k = f.kind
    if (k == "begin") begin(f.t)
    else if (k == "spill") all { s.open == f.t, spill }
    else if (k == "commit") all { s.open == f.t, commit }
    else if (k == "rollback") all { s.open == f.t, rollback }
    else if (k == "handle_read") handleRead
    else if (k == "capturer_release") capturerRelease
    else if (k == "capturer_acquire") capturerAcquire
    else if (k == "capture_pass") capturePass(f.snapshot)
    else if (k == "checkpoint") {
      if (s.reader > s.backfilled) checkpoint
      else all { s.alive, s.reader >= 0, s.captured >= s.reader, s' = s }
    }
    else if (k == "wal_reset") {
      if (s.wal.length() > 0) walReset
      else all { s.alive, s.reader <= 0, s.spilled == 0, s' = s }
    }
    else if (k == "upload_start") uploadStart(f.t)
    else if (k == "upload_land") {
      if (s.inflight.contains(f.t)) uploadLand(f.t) else all { s.bucket.contains(f.t), s' = s }
    }
    else if (k == "upload_fail") {
      if (s.inflight.contains(f.t)) uploadFail(f.t) else s' = s
    }
    else if (k == "give_up") uploadGiveUp
    else if (k == "ack") all { s.attempt == f.t, uploadAck }
    else if (k == "bind") all { s.nBound < s.order.length(), s.order[s.nBound] == f.t, bind }
    else if (k == "release") all { s.nReleased < s.nBound, s.order[s.nReleased] == f.t, release }
    else if (k == "crash") crash
    else all { false, s' = s }
  }
  def agrees(f: Fact): bool = {
    val k = f.kind
    if (k == "commit") s.commitLog == f.view and s.msgs.get(f.t).view == f.view
    else if (k == "handle_read") s.msgs.get(READ).view == f.view
    else if (k == "capture_pass") all {
      s.files[s.files.length() - 1].snapshot == f.snapshot,
      commitsThrough(s.files, s.files.length()).length() == f.seq,
    }
    else if (k == "upload_start") commitsThrough(s.files, f.t) == f.view
    // A file that is confirmed is forgotten, so a reply it covered binds to the newest
    // confirmed file, which is also stored.
    else if (k == "bind") {
      val b = s.msgs.get(f.t).bound
      b == f.bound or (f.bound > b and f.bound <= s.confirmed)
    }
    else true
  }
  action checked(f: Fact): bool = observed(f).expect(agrees(f) and safety)
}
