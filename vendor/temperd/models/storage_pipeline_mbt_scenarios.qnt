// Fixed schedules for the Rust driver, for sequences random traces rarely line up.
// Each is exported as an ITF trace and followed by one real actor.
module storage_pipeline_mbt_scenarios {
  import storage_pipeline.* from "./storage_pipeline"
  import storage_pipeline_mbt.* from "./storage_pipeline_mbt"

  action say(name: str, t: int): bool = driver' = { ...quiet, name: name, t: t }

  // The file for one commit: reread the log, copy it, store it, reply.
  action startFile(k: int): bool = all { uploadStart(k), say("uploadStart", k) }
  action stored(k: int): bool = all { uploadLand(k), say("uploadLand", k) }
  action acked(k: int): bool = all { uploadAck, say("uploadAck", k) }

  // Everything in the log is copied and checkpointed, and the capturer holds no read,
  // so the next commit restarts the log from its first frame. A capturer that kept its
  // old position would see nothing new and that commit would never reach a file.
  run logResetTest =
    mbtInit
    .then(all { capturerAcquire, say("firstAcquire", 0) })
    .then(all { capturePass(true), say("firstPass", 0) })
    .then(startFile(1))
    .then(stored(1))
    .then(acked(1))
    .then(all { begin(1), say("begin", 1) })
    .then(all { commit, say("commit", 1) })
    .then(all { capturerRelease, say("capturerRelease", 0) })
    .then(all { capturerAcquire, say("capturerAcquire", 0) })
    .then(all { capturePass(false), say("capturePass", 0) })
    .then(startFile(2))
    .then(all { bind, say("bind", 1) })
    .then(stored(2))
    .then(acked(2))
    .then(all { release, say("release", 1) })
    .then(all { checkpoint, say("checkpoint", 0) })
    .then(all { capturerRelease, say("capturerRelease", 0) })
    .then(all { walReset, say("walReset", 0) })
    .then(all { begin(2), say("begin", 2) })
    .then(all { commit, say("commit", 2) })
    .then(all { capturerAcquire, say("capturerAcquire", 0) })
    .then(all { capturePass(false), say("capturePass", 0) })
    .then(all { assert(commitsThrough(s.files, 3) == [1, 2]), startFile(3) })
    .then(all { bind, say("bind", 2) })
    .then(stored(3))
    .then(acked(3))
    .then(all { release, say("release", 2) })
}
