// Picks schedules of storage_pipeline.qnt for one real actor to follow.
//
// The model's pages are not SQLite's pages, so Rust is compared with it at the level
// of commits and files. Things Rust does by itself are forced here: building TXID 1
// when the actor is installed, starting the next upload, and tying replies to files.
module storage_pipeline_mbt {
  import storage_pipeline.* from "./storage_pipeline"

  type Driver = { name: str, t: int, snapshot: bool }
  var driver: Driver
  pure val quiet: Driver = { name: "", t: 0, snapshot: false }

  action mbtInit = all { s' = initialState(NONE), driver' = { ...quiet, name: "ready" } }

  val nextFile = s.confirmed + 1
  val firstFileDue = s.alive and s.files.length() == 0
  val uploadDue = s.alive and s.attempt == 0 and nextFile <= s.files.length()
  val bindDue = s.alive and s.nBound < s.order.length() and
    prefix(s.msgs.get(s.order[s.nBound]).view, commitsThrough(s.files, s.files.length()))
  val releaseDue = s.alive and s.nReleased < s.nBound and
    s.msgs.get(s.order[s.nReleased]).bound <= s.confirmed

  action forcedStep = {
    if (firstFileDue) {
      if (s.reader == -1) all { capturerAcquire, driver' = { ...quiet, name: "firstAcquire" } }
      else all { capturePass(true), driver' = { ...quiet, name: "firstPass" } }
    } else if (uploadDue) all { uploadStart(nextFile), driver' = { ...quiet, name: "uploadStart", t: nextFile } }
    else if (bindDue) all { bind, driver' = { ...quiet, name: "bind", t: s.order[s.nBound] } }
    else all { releaseDue, release, driver' = { ...quiet, name: "release", t: s.order[s.nReleased] } }
  }
  action chosenStep = {
    nondet t = TXNS.oneOf()
    nondet f = 1.to(MAX_FILES).oneOf()
    nondet asSnapshot = Bool.oneOf()
    any {
      all { begin(t), driver' = { ...quiet, name: "begin", t: t } },
      all { spill, driver' = { ...quiet, name: "spill", t: s.open } },
      all { commit, driver' = { ...quiet, name: "commit", t: s.open } },
      all { rollback, driver' = { ...quiet, name: "rollback", t: s.open } },
      all { handleRead, driver' = { ...quiet, name: "handleRead", t: READ } },
      all { capturerRelease, driver' = { ...quiet, name: "capturerRelease" } },
      all { capturerAcquire, driver' = { ...quiet, name: "capturerAcquire" } },
      all { capturePass(asSnapshot), driver' = { ...quiet, name: "capturePass", snapshot: asSnapshot } },
      all { checkpoint, driver' = { ...quiet, name: "checkpoint" } },
      all { walReset, driver' = { ...quiet, name: "walReset" } },
      all { uploadLand(f), driver' = { ...quiet, name: "uploadLand", t: f } },
      all { uploadFail(f), driver' = { ...quiet, name: "uploadFail", t: f } },
      all { uploadGiveUp, driver' = { ...quiet, name: "uploadGiveUp", t: s.attempt } },
      all { uploadAck, driver' = { ...quiet, name: "uploadAck", t: s.attempt } },
    }
  }
  action crashStep = all { crash, driver' = { ...quiet, name: "crash" } }
  action mbtStep = {
    nondet roll = 0.to(39).oneOf()
    if (firstFileDue or uploadDue or bindDue or releaseDue) forcedStep
    else if (roll == 0) crashStep
    else chosenStep
  }
}
