// Picks schedules of storage.qnt for the real Rust cluster to follow.
//
// Every action here is a storage.qnt action plus a record of what happened, which
// the Rust driver turns into real requests. Two things are forced because Rust does
// them on its own with no scheduler in between: an ownership check starts the moment
// a held reply becomes durable, and a passing check releases its whole batch at once.
module storage_mbt {
  import storage.* from "./storage"

  type Driver = { name: str, node: int, op: int, write: bool, snapshot: bool, keep: int,
    put: Put, hidden: Set[(int, int)] }
  var driver: Driver
  pure val quiet: Driver = { name: "", node: 0, op: 0, write: false, snapshot: false, keep: 0,
    put: noPut, hidden: Set() }

  action mbtInit = all { s' = initialState(NONE), driver' = { ...quiet, name: "init" } }

  // ---- What Rust does by itself ----
  def checkDue(n: int): bool = {
    val x = s.nodes.get(n)
    val saved = x.local.slice(0, x.durable)
    all { active(n), x.checkPhase == 0, x.sending != 1,
      s.ops.keys().exists(i => {
        val o = s.ops.get(i)
        o.node == n and o.epoch == x.epoch and o.status == 2 and prefix(o.view, saved)
      }) }
  }
  def releasing(n: int): bool = s.nodes.get(n).checkPhase == 3
  def unreleased(n: int): Set[int] = s.nodes.get(n).checkOps.filter(i => s.ops.get(i).status == 2)
  val forced = NODES.filter(n => checkDue(n) or releasing(n))

  action forcedOn(n: int): bool =
    if (releasing(n)) {
      if (unreleased(n).size() > 0) {
        nondet i = unreleased(n).oneOf()
        all { release(n, i), driver' = { ...quiet, name: "release", node: n, op: i } }
      } else all { finishCheck(n), driver' = { ...quiet, name: "finishCheck", node: n } }
    } else all { checkStart(n), driver' = { ...quiet, name: "checkStart", node: n } }

  // ---- Choices the world makes ----
  def isReuse(n: int): bool = {
    val x = s.nodes.get(n)
    x.memo != 0 and x.memo + 1 == x.epoch
  }
  // A response cannot reach a paused sender, so a failure it would be told of waits.
  def senderPaused(p: Put): bool =
    s.claims.exists(c => c._1 == p.epoch and s.nodes.get(c._2).mode == 2)

  // Claims against a working owner would use up the model's epochs in a few steps,
  // so they are rare unless nobody owns the actor or this node does.
  action claimOn(n: int, roll: int): bool = all {
    s.owner == 0 or s.owner == n or roll <= 1,
    readClaim(n), driver' = { ...quiet, name: "readClaim", node: n },
  }
  action opOn(n: int, i: int, w: bool): bool = any {
    all { invoke(n, i, w), driver' = { ...quiet, name: "invoke", node: n, op: i, write: w } },
    all { handle(n, i), driver' = { ...quiet, name: "handle", node: n, op: i } },
  }
  action progressOn(n: int, roll: int): bool = {
    nondet w = Bool.oneOf()
    val asSnapshot = roll == 2
    any {
      claimOn(n, roll),
      all { claimCAS(n), driver' = { ...quiet, name: "claimCAS", node: n } },
      all { s.nodes.get(n).phase == 1, s.nodes.get(n).seenVersion != s.version, retryClaim(n),
        driver' = { ...quiet, name: "retryClaim", node: n } },
      all { not(isReuse(n)), listStart(n), driver' = { ...quiet, name: "listStart", node: n } },
      all { s.nodes.get(n).phase == 3, {
        val arrived = presentIn(s.files).exclude(s.nodes.get(n).listed)
        nondet extra = arrived.powerset().oneOf()
        all { listFinish(n, extra, Set()),
          driver' = { ...quiet, name: "listFinish", node: n, hidden: arrived.exclude(extra) } }
      } },
      all { reuseLocal(n), driver' = { ...quiet, name: "reuseLocal", node: n } },
      all { shipFile(n, asSnapshot), driver' = { ...quiet, name: "shipFile", node: n, snapshot: asSnapshot } },
      all { uploadAck(n), driver' = { ...quiet, name: "uploadAck", node: n } },
      opOn(n, 1, w), opOn(n, 2, w), opOn(n, 3, w),
      all { checkRead(n), driver' = { ...quiet, name: "checkRead", node: n } },
      all { checkResponse(n), driver' = { ...quiet, name: "checkResponse", node: n } },
      all { finalSnapshot(n), driver' = { ...quiet, name: "finalSnapshot", node: n } },
      all { evictFinish(n), driver' = { ...quiet, name: "evictFinish", node: n } },
      all { handoff(n), driver' = { ...quiet, name: "handoff", node: n } },
      all { start(n), driver' = { ...quiet, name: "start", node: n } },
      all { resume(n), driver' = { ...quiet, name: "resume", node: n } },
    }
  }
  action faultOn(n: int): bool = {
    nondet keep = 0.to(3).oneOf()
    any {
      all { crash(n), driver' = { ...quiet, name: "crash", node: n } },
      all { keep <= s.nodes.get(n).local.length(), powerLoss(n, keep),
        driver' = { ...quiet, name: "powerLoss", node: n, keep: keep } },
      all { pause(n), driver' = { ...quiet, name: "pause", node: n } },
      all { uploadRetry(n), driver' = { ...quiet, name: "uploadRetry", node: n } },
    }
  }
  action landSome = all { s.puts.size() > 0, {
    nondet p = s.puts.oneOf()
    all { uploadLand(p), driver' = { ...quiet, name: "uploadLand", put: p } }
  } }
  action dropSome = all { s.puts.size() > 0, {
    nondet p = s.puts.oneOf()
    all { not(senderPaused(p)), uploadDrop(p), driver' = { ...quiet, name: "uploadDrop", put: p } }
  } }
  action progress(roll: int): bool =
    any { landSome, progressOn(1, roll), progressOn(2, roll), progressOn(3, roll) }
  action fault = any { dropSome, faultOn(1), faultOn(2), faultOn(3) }
  action mbtStep = {
    nondet roll = 0.to(15).oneOf()
    if (forced.size() > 0) {
      nondet m = forced.oneOf()
      forcedOn(m)
    } else if (roll == 0) fault
    else progress(roll)
  }
}
