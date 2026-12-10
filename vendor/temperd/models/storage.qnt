// The bucket history across owners: epoch folders, change files, multi-step
// restore, old owners that keep writing, eviction, local reuse and handoff.
//
// Replaces two simplifications in ownership.qnt: the atomic restore, and the
// single "upload the whole history" object. Files hold lists of commits here;
// storage_pipeline.qnt separately covers how pages become those files.
//
// Leases are absent: any node may claim at any moment. That allows more
// behaviours than real leases do, because the design says these guarantees
// must not depend on clocks.
//
// s.mut is frozen at init. It is NONE for the protocol and otherwise removes
// one named rule, which is how the negative controls are built.
module storage {
  pure val NONE = 0
  pure val SKIP_FIRST_SNAPSHOT = 1 // checks may start before TXID 1 is stored
  pure val PREVIOUS_EPOCH_ONLY = 2 // restore reads epoch-1 instead of the newest with TXID 1
  pure val LIST_BEFORE_CLAIM = 3 // restore uses a listing taken before the claim
  pure val APPLY_ACROSS_GAP = 4 // restore applies files after a missing TXID
  pure val REBUILD_ON_RETRY = 5 // a retried upload is rebuilt with newer commits
  pure val UPLOAD_OUT_OF_ORDER = 6 // uploader skips a TXID that has not landed
  pure val REUSE_AFTER_POWER_LOSS = 7 // the reuse marker survives losing the local tail
  pure val REUSE_AFTER_OTHER_OWNER = 8 // reuse ignores claims since the eviction
  pure val DURABLE_EARLY = 9 // durable is reported before the object lands
  pure val CHECK_BEFORE_DURABLE = 10 // a check covers changes not yet durable
  pure val SKIP_CHECK = 11 // replies leave without a passing ownership check
  pure val DELETE_OLD_EPOCHS = 12 // old epochs are deleted; a restore treats a missing file as absent
  pure val STALE_LISTING = 13 // breaks the S3 assumption: a listing may miss stored objects
  pure val LONGEST_EPOCH_WINS = 14 // restore picks the epoch with the most files, not the newest
  pure val FIRST_FILE_NOT_SNAPSHOT = 15 // a new owner stores TXID 1 as a plain change file
  pure val JOIN_RUNNING_CHECK = 16 // a reply handled after a check began is released by it
  pure val CLOSE_ON_A_CHANGE_FILE = 17 // a close stores no snapshot after a plain change file

  pure val NODES = Set(1, 2, 3)
  pure val OPS = Set(1, 2, 3)
  pure val MAX_EPOCH = 4
  pure val EPOCHS = 1.to(MAX_EPOCH)
  pure val MAX_TXID = 4
  pure val TXIDS = 1.to(MAX_TXID)
  // Set folds have no defined order, so anything order-sensitive uses this list.
  pure val TXID_ORDER = range(1, MAX_TXID + 1)

  type File = { present: bool, snapshot: bool, log: List[int] }
  type Put = { epoch: int, txid: int, snapshot: bool, log: List[int] }
  // phase: 0 idle, 1 read record, 2 claim landed, 3 listing, 4 active, 5 final snapshot.
  type Node = { mode: int, phase: int, seenVersion: int, epoch: int, local: List[int],
    shipped: int, durable: int, nextTxid: int, sending: int, sendingFile: Put,
    listed: Set[(int, int)], listFloor: int, memo: int,
    checkPhase: int, checkEpoch: int, checkView: List[int], checkOps: Set[int], checkOK: bool }
  type Op = { status: int, node: int, epoch: int, write: bool,
    view: List[int], prior: Set[int], certificate: List[int], certificateEpoch: int, readyAtStart: bool }
  type State = { mut: int, owner: int, epoch: int, version: int, nodes: int -> Node,
    files: int -> int -> File, puts: Set[Put], ops: int -> Op, claims: Set[(int, int)],
    // Claim requests from dead senders, as (sender, record version it read).
    lateClaims: Set[(int, int)],
    restored: Set[(int, List[int])], servingOK: bool, recoveryOK: bool, historyOK: bool, chosenOK: bool, staleOK: bool,
    blockOK: bool,
    sameBytesOK: bool, noSkipOK: bool, reuseOK: bool, event: str }
  var s: State

  pure val noFile: File = { present: false, snapshot: false, log: [] }
  pure val noPut: Put = { epoch: 0, txid: 0, snapshot: false, log: [] }
  pure val emptyNode: Node = { mode: 0, phase: 0, seenVersion: 0, epoch: 0, local: [],
    shipped: 0, durable: 0, nextTxid: 0, sending: 0, sendingFile: noPut, listed: Set(), listFloor: 0, memo: 0,
    checkPhase: 0, checkEpoch: 0, checkView: [], checkOps: Set(), checkOK: false }
  pure val runningNode: Node = { ...emptyNode, mode: 1 }
  pure val emptyOp: Op = { status: 0, node: 0, epoch: 0, write: false,
    view: [], prior: Set(), certificate: [], certificateEpoch: 0, readyAtStart: false }

  pure def initialState(m: int): State = { mut: m, owner: 0, epoch: 0, version: 0,
    nodes: NODES.mapBy(_ => runningNode),
    files: EPOCHS.mapBy(_ => TXIDS.mapBy(_ => noFile)),
    puts: Set(), ops: OPS.mapBy(_ => emptyOp), claims: Set(), lateClaims: Set(), restored: Set(),
    servingOK: true, recoveryOK: true, historyOK: true, chosenOK: true, staleOK: true, blockOK: true,
    sameBytesOK: true, noSkipOK: true, reuseOK: true, event: "init" }
  action init = s' = initialState(NONE)
  // Reachable shortcut for harnesses: node 1 owns epoch 1 and TXID 1 is stored.
  pure val readyState: State = { ...initialState(NONE), owner: 1, epoch: 1, version: 1,
    claims: Set((1, 1)),
    files: initialState(NONE).files.setBy(1, m => m.set(1, { present: true, snapshot: true, log: [] })),
    nodes: initialState(NONE).nodes.set(1, { ...runningNode, phase: 4, epoch: 1, nextTxid: 2 }),
    event: "readyState" }
  action readyInit = s' = readyState

  pure def prefix(a: List[int], b: List[int]): bool =
    a.length() <= b.length() and a.indices().forall(i => a[i] == b[i])
  pure def maxOf(xs: Set[int]): int = xs.fold(0, (a, x) => if (x > a) x else a)
  pure def fileToPut(e: int, t: int, f: File): Put =
    { epoch: e, txid: t, snapshot: f.snapshot, log: f.log }

  // ---- Restore: what a set of listed objects produces ----
  pure def presentIn(files: int -> int -> File): Set[(int, int)] =
    tuples(EPOCHS, TXIDS).filter(x => files.get(x._1).get(x._2).present)
  // Largest k with files 1..k all listed.
  pure def contiguous(listed: Set[(int, int)], e: int): int =
    TXID_ORDER.foldl(0, (k, t) => if (k == t - 1 and listed.contains((e, t))) t else k)
  pure def newestWithFirst(listed: Set[(int, int)]): int =
    maxOf(EPOCHS.filter(e => listed.contains((e, 1))))
  // Replay epoch e through TXIDs in "usable": newest snapshot, then later changes.
  pure def replay(files: int -> int -> File, e: int, usable: Set[int]): List[int] =
    TXID_ORDER.foldl([], (acc, t) => {
      val f = files.get(e).get(t)
      if (not(usable.contains(t)) or not(f.present)) acc
      else if (f.snapshot) f.log
      else acc.concat(f.log)
    })
  pure def throughK(k: int): Set[int] = TXIDS.filter(t => t <= k)
  // The design's rule, made explicit: apply files only up to the first gap.
  pure def restoreFromListing(files: int -> int -> File, listed: Set[(int, int)]): List[int] = {
    val e = newestWithFirst(listed)
    if (e == 0) [] else replay(files, e, throughK(contiguous(listed, e)))
  }
  // LONGEST_EPOCH_WINS: the epoch with the longest run of files, newest on a tie.
  pure def longestEpoch(listed: Set[(int, int)]): int =
    range(1, MAX_EPOCH + 1).foldl(0, (best, e) =>
      if (listed.contains((e, 1)) and (best == 0 or contiguous(listed, e) >= contiguous(listed, best))) e else best)
  pure def restoreLongest(files: int -> int -> File, listed: Set[(int, int)]): List[int] = {
    val e = longestEpoch(listed)
    if (e == 0) [] else replay(files, e, throughK(contiguous(listed, e)))
  }
  pure def consistentRestore(m: int, files: int -> int -> File): List[int] =
    if (m == LONGEST_EPOCH_WINS) restoreLongest(files, presentIn(files))
    else restoreFromListing(files, presentIn(files))
  // What a restore would get from a fully consistent listing taken right now.
  val restoreNow = consistentRestore(s.mut, s.files)
  // The read-everything-listed reading of "applies the files in TXID order".
  pure def restoreAcrossGap(files: int -> int -> File, listed: Set[(int, int)]): List[int] = {
    val e = newestWithFirst(listed)
    if (e == 0) [] else replay(files, e, TXIDS.filter(t => listed.contains((e, t))))
  }
  pure def restorePrevious(files: int -> int -> File, listed: Set[(int, int)], epoch: int): List[int] = {
    val e = epoch - 1
    if (e < 1 or not(listed.contains((e, 1)))) []
    else replay(files, e, throughK(contiguous(listed, e)))
  }

  def running(n) = s.nodes.get(n).mode == 1
  def active(n) = running(n) and s.nodes.get(n).phase == 4
  val replies = s.ops.keys().filter(i => s.ops.get(i).status == 3)
  // The newest epoch with a released reply, or 0.
  val repliedEpoch = maxOf(replies.map(i => s.ops.get(i).epoch))
  // Every element is a write whose own view is exactly the list up to itself.
  def isHistory(h: List[int]): bool = h.indices().forall(k => {
    val w = s.ops.get(h[k])
    w.write and w.status >= 2 and w.view == h.slice(0, k + 1)
  })
  // The check's promise: a claim comes after any check that passed in a lower epoch,
  // and the claimant lists after its claim. So a restore at epoch e must contain
  // every reply from a lower epoch. It need not contain a reply from a higher epoch:
  // a superseded restore can finish after a newer owner has replied. See
  // supersededRestoreMissesNewerReplyTest.
  def seesLowerEpochReplies(e: int, h: List[int]): bool =
    replies.forall(i => s.ops.get(i).epoch < e implies prefix(s.ops.get(i).view, h))
  // Everything in epoch e's folder, regardless of how much a restore would use.
  def epochHistory(e: int): List[int] = replay(s.files, e, TXIDS)

  // ---- Process faults ----
  action start(n) = all { s.nodes.get(n).mode == 0,
    // Only REUSE_AFTER_POWER_LOSS leaves anything in memo or local across a restart.
    s' = { ...s, event: "start", nodes: s.nodes.setBy(n, x => { ...x, mode: 1 }) } }
  action pause(n) = all { running(n),
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...x, mode: 2 }), event: "pause" } }
  action resume(n) = all { s.nodes.get(n).mode == 2,
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...x, mode: 1 }), event: "resume" } }
  // PUTs already sent stay in s.puts and may still land. Local files survive a
  // process crash, but the reuse marker is in memory, so they are never reused.
  action crash(n) = all { s.nodes.get(n).mode != 0,
    s' = { ...s, nodes: s.nodes.set(n, emptyNode), lateClaims: sentClaim(n), event: "crash" } }
  // A node that had read the record may already have sent its claim.
  def sentClaim(n) = if (s.nodes.get(n).phase == 1)
      s.lateClaims.union(Set((n, s.nodes.get(n).seenVersion)))
    else s.lateClaims
  // Failure 8: synchronous=NORMAL can lose any suffix of recent local commits.
  // In the protocol this equals a crash. REUSE_AFTER_POWER_LOSS keeps the marker
  // on disk, which is one literal reading of the reuse rule.
  action powerLoss(n, keep) = all { s.nodes.get(n).mode != 0,
    keep >= 0, keep <= s.nodes.get(n).local.length(),
    s' = { ...s, event: "powerLoss", lateClaims: sentClaim(n), nodes: s.nodes.set(n,
      if (s.mut == REUSE_AFTER_POWER_LOSS)
        { ...emptyNode, memo: s.nodes.get(n).memo, local: s.nodes.get(n).local.slice(0, keep) }
      else emptyNode) } }

  // ---- Claiming: a read, then a compare-and-swap ----
  action readClaim(n) = all { running(n), s.nodes.get(n).phase == 0,
    s' = { ...s, event: "readClaim", nodes: s.nodes.setBy(n, x => { ...x, phase: 1, seenVersion: s.version,
      listed: if (s.mut == LIST_BEFORE_CLAIM) presentIn(s.files) else Set() }) } }
  action retryClaim(n) = all { running(n), s.nodes.get(n).phase == 1,
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...x, phase: 0 }), event: "retryClaim" } }
  // phase 2 means the write landed. A lost response is resolved by reading the
  // record; ownership.qnt checks that path, so it is one step here.
  action claimCAS(n) = all { running(n), s.nodes.get(n).phase == 1,
    s.nodes.get(n).seenVersion == s.version, s.epoch < MAX_EPOCH,
    s' = { ...s, owner: n, epoch: s.epoch + 1, version: s.version + 1,
      claims: s.claims.union(Set((s.epoch + 1, n))), event: "claimCAS",
      nodes: s.nodes.setBy(n, x => { ...x, phase: 2, epoch: s.epoch + 1 }) } }

  // A claim request lands after its sender died. The condition still holds, so the
  // record names a process that is gone. Nobody serves this epoch, and whoever reads
  // the record next treats it like any owner whose lease ran out.
  action claimLateLand(c) = all { s.lateClaims.contains(c), c._2 == s.version, s.epoch < MAX_EPOCH,
    s' = { ...s, owner: c._1, epoch: s.epoch + 1, version: s.version + 1,
      claims: s.claims.union(Set((s.epoch + 1, c._1))),
      lateClaims: s.lateClaims.exclude(Set(c)), event: "claimLateLand" } }

  // ---- Restore: list, choose, download, install ----
  // The listing starts after the claim. Anything stored before this moment must
  // appear in it; that is the design's S3 assumption.
  action listStart(n) = all { running(n), s.nodes.get(n).phase == 2,
    s' = { ...s, event: "listStart", nodes: s.nodes.setBy(n, x => { ...x, phase: 3, listFloor: repliedEpoch,
      listed: if (s.mut == LIST_BEFORE_CLAIM) x.listed else presentIn(s.files) }) } }
  // Listings are paged and not a point-in-time view, so an object that lands
  // during the listing may or may not appear: "extra" is any subset of them.
  // Downloads are folded in here: stored objects never change, so reading them
  // at any later moment gives the same bytes. DELETE_OLD_EPOCHS breaks this.
  action listFinish(n, extra, drop) = {
    val x = s.nodes.get(n)
    val e = x.epoch
    val arrived = presentIn(s.files).exclude(x.listed)
    val base = if (s.mut == STALE_LISTING) x.listed.exclude(drop) else x.listed
    val shown = if (s.mut == LIST_BEFORE_CLAIM) base else base.union(extra)
    val result =
      if (s.mut == APPLY_ACROSS_GAP) restoreAcrossGap(s.files, shown)
      else if (s.mut == PREVIOUS_EPOCH_ONLY) restorePrevious(s.files, shown, e)
      else if (s.mut == LONGEST_EPOCH_WINS) restoreLongest(s.files, shown)
      else restoreFromListing(s.files, shown)
    val chosen = if (s.mut == LONGEST_EPOCH_WINS) longestEpoch(shown) else newestWithFirst(shown)
    val first = { epoch: e, txid: 1, snapshot: s.mut != FIRST_FILE_NOT_SNAPSHOT, log: result }
    all { running(n), x.phase == 3, extra.subseteq(arrived),
      s' = { ...s, event: "listFinish",
        recoveryOK: s.recoveryOK and seesLowerEpochReplies(e, result),
        restored: s.restored.union(Set((e, result))),
        historyOK: s.historyOK and isHistory(result),
        chosenOK: s.chosenOK and chosen >= newestWithFirst(x.listed),
        // Guarantee 4: a restore that listed after a reply reads that epoch or newer.
        blockOK: s.blockOK and chosen >= x.listFloor,
        noSkipOK: s.noSkipOK and (chosen == 0 or prefix(result, epochHistory(chosen))),
        puts: s.puts.union(Set(first)),
        nodes: s.nodes.set(n, { ...x, phase: 4, local: result, shipped: result.length(), durable: 0,
          nextTxid: 2, sending: 1, sendingFile: first, listed: Set(), memo: 0 }) } }
  }
  // A node may skip the download only if its last eviction finished its final
  // snapshot and nobody has owned the actor since.
  action reuseLocal(n) = {
    val x = s.nodes.get(n)
    val first = { epoch: x.epoch, txid: 1, snapshot: true, log: x.local }
    all { running(n), x.phase == 2, x.memo != 0,
      s.mut == REUSE_AFTER_OTHER_OWNER or x.memo + 1 == x.epoch,
      s' = { ...s, event: "reuseLocal",
        reuseOK: s.reuseOK and (s.epoch != x.epoch or x.local == restoreNow), // a superseded reuse can't reply
        recoveryOK: s.recoveryOK and seesLowerEpochReplies(x.epoch, x.local),
        restored: s.restored.union(Set((x.epoch, x.local))),
        puts: s.puts.union(Set(first)),
        nodes: s.nodes.set(n, { ...x, phase: 4, shipped: x.local.length(), durable: 0,
          nextTxid: 2, sending: 1, sendingFile: first, memo: 0 }) } }
  }

  // ---- Uploader. One file at a time, TXID order, batches newer commits. ----
  action shipFile(n, asSnapshot) = {
    val x = s.nodes.get(n)
    val fresh = x.local.slice(x.shipped, x.local.length())
    val file = { epoch: x.epoch, txid: x.nextTxid, snapshot: asSnapshot,
      log: if (asSnapshot) x.local else fresh }
    all { active(n), x.sending == 0, x.nextTxid <= MAX_TXID, asSnapshot or fresh.length() > 0,
      s' = { ...s, event: "shipFile", puts: s.puts.union(Set(file)),
        nodes: s.nodes.set(n, { ...x, nextTxid: x.nextTxid + 1, sending: x.nextTxid,
          sendingFile: file, shipped: x.local.length() }) } }
  }
  // UPLOAD_OUT_OF_ORDER sends the next file while the previous is unconfirmed,
  // and its number is skipped: file nextTxid+1 goes before nextTxid.
  action shipSkippingTxid(n) = {
    val x = s.nodes.get(n)
    val fresh = x.local.slice(x.shipped, x.local.length())
    val file = { epoch: x.epoch, txid: x.nextTxid + 1, snapshot: false, log: fresh }
    all { s.mut == UPLOAD_OUT_OF_ORDER, active(n), x.sending == 0, x.nextTxid + 1 <= MAX_TXID, fresh.length() > 0,
      s' = { ...s, event: "shipSkippingTxid", puts: s.puts.union(Set(file)),
        nodes: s.nodes.set(n, { ...x, nextTxid: x.nextTxid + 2, sending: x.nextTxid + 1,
          sendingFile: file, shipped: x.local.length() }) } }
  }
  // S3 stores an object only when the whole upload succeeds with a valid checksum.
  action uploadLand(p) = {
    val old = s.files.get(p.epoch).get(p.txid)
    val updated = s.files.setBy(p.epoch, m => m.set(p.txid, { present: true, snapshot: p.snapshot, log: p.log }))
    val before = consistentRestore(s.mut, s.files)
    val after = consistentRestore(s.mut, updated)
    val newerExists = EPOCHS.exists(e => e > p.epoch and s.files.get(e).get(1).present)
    all { s.puts.contains(p),
      s' = { ...s, event: "uploadLand", files: updated, puts: s.puts.exclude(Set(p)),
        // Guarantee 4 as implemented: once a newer first snapshot is stored,
        // a late file changes nothing any later restore can return.
        staleOK: s.staleOK and (not(newerExists) or before == after),
        blockOK: s.blockOK and (p.epoch >= repliedEpoch or before == after),
        sameBytesOK: s.sameBytesOK and (not(old.present) or (old.snapshot == p.snapshot and old.log == p.log)) } }
  }
  // Failure 4 and failure 5: a failed or corrupted upload leaves nothing.
  action uploadDrop(p) = all { s.puts.contains(p),
    s' = { ...s, puts: s.puts.exclude(Set(p)), event: "uploadDrop" } }
  // After a timeout or lost response the sender cannot tell, so it retries the
  // same bytes. The first attempt may still land too.
  action uploadRetry(n) = {
    val x = s.nodes.get(n)
    val rebuilt = if (s.mut == REBUILD_ON_RETRY and not(x.sendingFile.snapshot))
        { ...x.sendingFile, log: x.sendingFile.log.concat(x.local.slice(x.shipped, x.local.length())) }
      else x.sendingFile
    all { running(n), x.sending != 0, not(s.puts.contains(rebuilt)),
      s' = { ...s, event: "uploadRetry", puts: s.puts.union(Set(rebuilt)),
        nodes: s.nodes.set(n, { ...x, sendingFile: rebuilt,
          shipped: if (s.mut == REBUILD_ON_RETRY) x.local.length() else x.shipped }) } }
  }
  action landSending(n) = uploadLand(s.nodes.get(n).sendingFile)
  // Storage reports the file durable only after S3 confirms it.
  action uploadAck(n) = {
    val x = s.nodes.get(n)
    all { running(n), x.sending != 0,
      s.mut == DURABLE_EARLY or s.files.get(x.epoch).get(x.sending).present,
      s' = { ...s, event: "uploadAck",
        nodes: s.nodes.set(n, { ...x, sending: 0, durable: x.shipped }) } }
  }

  // ---- Messages. Same meaning as ownership.qnt. ----
  action invoke(n, i, write) = all { s.ops.get(i).status == 0,
    s' = { ...s, event: "invoke", ops: s.ops.set(i, { ...emptyOp, status: 1, node: n, write: write, prior: replies }) } }
  action handle(n, i) = all {
    active(n), s.ops.get(i).status == 1, s.ops.get(i).node == n,
    val x = s.nodes.get(n)
    val view = if (s.ops.get(i).write) x.local.append(i) else x.local
    s' = { ...s, event: "handle",
      servingOK: s.servingOK and s.claims.contains((x.epoch, n)),
      nodes: s.nodes.setBy(n, v => { ...v, local: view }),
      ops: s.ops.setBy(i, o => { ...o, status: 2, epoch: x.epoch, view: view }) } }

  // A newly loaded actor releases nothing until TXID 1 is confirmed stored.
  action checkStart(n) = {
    val x = s.nodes.get(n)
    val saved = if (s.mut == CHECK_BEFORE_DURABLE) x.local
      else if (s.mut == SKIP_FIRST_SNAPSHOT and x.sending == 1) x.local.slice(0, x.shipped)
      else x.local.slice(0, x.durable)
    all { active(n), x.checkPhase == 0, s.mut == SKIP_FIRST_SNAPSHOT or x.sending != 1,
      s' = { ...s, event: "checkStart", nodes: s.nodes.set(n, { ...x, checkPhase: 1,
        checkEpoch: x.epoch, checkView: saved, checkOK: false,
        checkOps: s.ops.keys().filter(i => {
          val o = s.ops.get(i)
          o.node == n and o.epoch == x.epoch and o.status == 2 and prefix(o.view, saved)
        }) }) } }
  }
  // The GET takes effect independently of when its response is delivered.
  action checkRead(n) = all { s.nodes.get(n).checkPhase == 1,
    s' = { ...s, event: "checkRead", nodes: s.nodes.setBy(n, x => { ...x, checkPhase: 2,
      checkOK: s.owner == n and s.epoch == x.checkEpoch }) } }
  // A failed check fails held replies and unloads the actor.
  action checkResponse(n) = all { running(n), s.nodes.get(n).checkPhase == 2,
    s' = { ...s, event: "checkResponse", nodes: s.nodes.setBy(n, x =>
      if (x.checkOK) { ...x, checkPhase: 3 } else runningNode) } }
  action release(n, i) = {
    val x = s.nodes.get(n)
    val o = s.ops.get(i)
    all { active(n), o.status == 2, o.node == n, o.epoch == x.epoch,
      if (s.mut == SKIP_CHECK) prefix(o.view, x.local.slice(0, x.durable))
      else all { x.checkPhase == 3, x.checkEpoch == x.epoch,
        s.mut == JOIN_RUNNING_CHECK or x.checkOps.contains(i), prefix(o.view, x.checkView) },
      s' = { ...s, event: "release",
        // A delayed reply must also be in every restore of a later epoch that already ran.
        recoveryOK: s.recoveryOK and s.restored.forall(r => r._1 > o.epoch implies prefix(o.view, r._2)),
        ops: s.ops.setBy(i, v => { ...v, status: 3,
        certificate: x.checkView, certificateEpoch: x.checkEpoch, readyAtStart: x.checkOps.contains(i) }) } }
  }
  action finishCheck(n) = all { active(n), s.nodes.get(n).checkPhase == 3,
    s' = { ...s, nodes: s.nodes.setBy(n, x => { ...x, checkPhase: 0 }), event: "finishCheck" } }

  // ---- Eviction and handoff: both end on a stored snapshot of every commit ----
  // A close stores one, unless the newest file already is one: another would hold
  // nothing more, and whoever lists the files would take it for a commit.
  action finalSnapshot(n) = {
    val x = s.nodes.get(n)
    val file = { epoch: x.epoch, txid: x.nextTxid, snapshot: true, log: x.local }
    val newest = s.files.get(x.epoch).get(x.nextTxid - 1)
    all { active(n), x.sending == 0, x.checkPhase == 0,
      s.ops.keys().forall(i => not(s.ops.get(i).node == n and s.ops.get(i).epoch == x.epoch and s.ops.get(i).status == 2)),
      if (newest.present and (newest.snapshot or s.mut == CLOSE_ON_A_CHANGE_FILE) and x.shipped == x.local.length())
        s' = { ...s, event: "finalSnapshot", nodes: s.nodes.set(n, { ...x, phase: 5 }) }
      else all { x.nextTxid <= MAX_TXID,
        s' = { ...s, event: "finalSnapshot", puts: s.puts.union(Set(file)),
          nodes: s.nodes.set(n, { ...x, phase: 5, nextTxid: x.nextTxid + 1, sending: x.nextTxid,
            sendingFile: file, shipped: x.local.length() }) } } }
  }
  // Eviction finishes: the node stays the owner and remembers it may reuse its
  // local database at the next epoch.
  action evictFinish(n) = {
    val x = s.nodes.get(n)
    all { running(n), x.phase == 5, x.sending == 0,
      s' = { ...s, event: "evictFinish",
        nodes: s.nodes.set(n, { ...runningNode, local: x.local, memo: x.epoch }) } }
  }
  // Handoff: rewrite the record to name no owner, keeping the epoch.
  action handoff(n) = {
    val x = s.nodes.get(n)
    all { running(n), x.phase == 5, x.sending == 0, s.owner == n, s.epoch == x.epoch,
      s' = { ...s, owner: 0, version: s.version + 1, event: "handoff",
        nodes: s.nodes.set(n, runningNode) } }
  }
  // DELETE_OLD_EPOCHS only: remove every epoch older than the newest with TXID 1.
  action deleteOld = {
    val newest = newestWithFirst(presentIn(s.files))
    all { s.mut == DELETE_OLD_EPOCHS, newest > 1,
      EPOCHS.exists(e => e < newest and s.files.get(e).get(1).present),
      s' = { ...s, event: "deleteOld",
        files: EPOCHS.mapBy(e => if (e < newest) TXIDS.mapBy(_ => noFile) else s.files.get(e)) } }
  }

  // Everything that can happen to the set "ns" of nodes and "is" of messages.
  action stepOver(ns, msgs) = {
    nondet n = ns.oneOf()
    nondet i = msgs.oneOf()
    nondet w = Bool.oneOf()
    nondet asSnapshot = Bool.oneOf()
    nondet keep = 0.to(OPS.size()).oneOf()
    any {
      start(n), pause(n), resume(n), crash(n), powerLoss(n, keep),
      readClaim(n), retryClaim(n), claimCAS(n),
      all { s.lateClaims.size() > 0, { nondet c = s.lateClaims.oneOf() claimLateLand(c) } },
      listStart(n),
      {
        nondet extra = presentIn(s.files).exclude(s.nodes.get(n).listed).powerset().oneOf()
        nondet drop = (if (s.mut == STALE_LISTING) s.nodes.get(n).listed.powerset() else Set(Set())).oneOf()
        listFinish(n, extra, drop)
      },
      reuseLocal(n), shipFile(n, asSnapshot), shipSkippingTxid(n),
      all { s.puts.size() > 0, { nondet p = s.puts.oneOf() any { uploadLand(p), uploadDrop(p) } } },
      uploadRetry(n), uploadAck(n),
      invoke(n, i, w), handle(n, i), checkStart(n), checkRead(n), checkResponse(n),
      release(n, i), finishCheck(n), finalSnapshot(n), evictFinish(n), handoff(n), deleteOld,
    }
  }
  action step = stepOver(NODES, OPS)
  // The smallest setup that still has a takeover, for unrestricted exhaustive runs.
  action smallStep = stepOver(Set(1, 2), Set(1, 2))
  // Simulation-only bias: mostly forward progress, sometimes anything. With
  // claimAfterReply, a forward claim waits until the epoch it ends has a reply (or
  // has no owner), so a takeover meets a reply; claims in an empty epoch come only
  // from the 1-in-8 unrestricted pick.
  action forwardStepOver(ns, msgs, claimAfterReply) = {
    nondet choice = 0.to(7).oneOf()
    nondet n = ns.oneOf()
    nondet i = msgs.oneOf()
    nondet w = Bool.oneOf()
    nondet asSnapshot = Bool.oneOf()
    if (choice == 0) stepOver(ns, msgs) else any {
      readClaim(n),
      all { not(claimAfterReply) or s.owner == 0 or replies.exists(j => s.ops.get(j).epoch == s.epoch), claimCAS(n) },
      listStart(n),
      {
        nondet extra = presentIn(s.files).exclude(s.nodes.get(n).listed).powerset().oneOf()
        listFinish(n, extra, Set())
      },
      reuseLocal(n), shipFile(n, asSnapshot),
      all { s.puts.size() > 0, { nondet p = s.puts.oneOf() uploadLand(p) } },
      uploadAck(n), invoke(n, i, w), handle(n, i), checkStart(n), checkRead(n), checkResponse(n),
      release(n, i), finishCheck(n), finalSnapshot(n), evictFinish(n), handoff(n),
    }
  }

  action simulationStep = forwardStepOver(NODES, OPS, false)
  // Since a close after a stored snapshot stores nothing, owners close and claim
  // quickly, and simulationStep spends its MAX_EPOCH epochs before any reply. The
  // controls whose bug needs a takeover after a reply search with this step.
  action takeoverStep = forwardStepOver(NODES, OPS, true)
  // ownership.qnt has two nodes and two messages, so its replay check stays in that scope.
  action refinementStep = forwardStepOver(Set(1, 2), Set(1, 2), false)

  // Negative-control starting points. Each MUST fail the check named in scripts/storage_controls.py.
  action init_SKIP_FIRST_SNAPSHOT = s' = initialState(SKIP_FIRST_SNAPSHOT)
  action init_PREVIOUS_EPOCH_ONLY = s' = initialState(PREVIOUS_EPOCH_ONLY)
  action init_LIST_BEFORE_CLAIM = s' = initialState(LIST_BEFORE_CLAIM)
  action init_APPLY_ACROSS_GAP = s' = initialState(APPLY_ACROSS_GAP)
  action init_REBUILD_ON_RETRY = s' = initialState(REBUILD_ON_RETRY)
  action init_UPLOAD_OUT_OF_ORDER = s' = initialState(UPLOAD_OUT_OF_ORDER)
  action init_REUSE_AFTER_POWER_LOSS = s' = initialState(REUSE_AFTER_POWER_LOSS)
  action init_REUSE_AFTER_OTHER_OWNER = s' = initialState(REUSE_AFTER_OTHER_OWNER)
  action init_DURABLE_EARLY = s' = initialState(DURABLE_EARLY)
  action init_CHECK_BEFORE_DURABLE = s' = initialState(CHECK_BEFORE_DURABLE)
  action init_SKIP_CHECK = s' = initialState(SKIP_CHECK)
  action init_DELETE_OLD_EPOCHS = s' = initialState(DELETE_OLD_EPOCHS)
  action init_STALE_LISTING = s' = initialState(STALE_LISTING)
  action init_LONGEST_EPOCH_WINS = s' = initialState(LONGEST_EPOCH_WINS)
  action init_FIRST_FILE_NOT_SNAPSHOT = s' = initialState(FIRST_FILE_NOT_SNAPSHOT)
  action init_JOIN_RUNNING_CHECK = s' = initialState(JOIN_RUNNING_CHECK)
  action init_CLOSE_ON_A_CHANGE_FILE = s' = initialState(CLOSE_ON_A_CHANGE_FILE)

  // ---- The six ownership invariants. Five keep ownership.qnt's meaning; ----
  // ---- acknowledgedHistorySurvives is restated by seesLowerEpochReplies. ----
  val uniqueEpochOwner = s.claims.forall(a => s.claims.forall(b => a._1 == b._1 implies a._2 == b._2))
  val claimBeforeServing = s.servingOK
  val eligibleReplies = replies.forall(i => {
    val o = s.ops.get(i)
    o.readyAtStart and o.certificateEpoch == o.epoch and prefix(o.view, o.certificate)
  })
  val durableReplies = replies.forall(i => {
    val o = s.ops.get(i)
    s.files.get(o.epoch).get(1).present and prefix(o.view, epochHistory(o.epoch))
  })
  val acknowledgedHistorySurvives = s.recoveryOK
  val linearizable = all {
    replies.forall(i => replies.forall(j =>
      prefix(s.ops.get(i).view, s.ops.get(j).view) or prefix(s.ops.get(j).view, s.ops.get(i).view))),
    replies.forall(i => s.ops.get(i).prior.forall(j =>
      prefix(s.ops.get(j).view, s.ops.get(i).view))),
    replies.forall(i => {
      val o = s.ops.get(i)
      (not(o.write) or (o.view.length() > 0 and o.view[o.view.length() - 1] == i)) and
      o.view.indices().forall(k => {
        val w = s.ops.get(o.view[k])
        w.write and w.status >= 2 and w.view == o.view.slice(0, k + 1) and
        w.prior.forall(j => prefix(s.ops.get(j).view, o.view.slice(0, k)))
      })
    })
  }
  val ownershipSafety = uniqueEpochOwner and claimBeforeServing and eligibleReplies and
    durableReplies and acknowledgedHistorySurvives and linearizable

  // ---- Storage properties ----
  // B1 (guarantee 2): every replied change is in what a restore would return now,
  // and in the result of every restore of a later epoch, whenever each one happened.
  val repliedChangesSurvive = s.recoveryOK and replies.forall(i => prefix(s.ops.get(i).view, restoreNow))
  // B2 (guarantee 3): every restore result, and every epoch's stored history, is
  // exactly a sequence of handled messages in handling order.
  val restoredIsRealHistory = s.historyOK and EPOCHS.forall(e => isHistory(epochHistory(e)))
  // B3 (guarantee 4, failure 6): once a first snapshot is stored, older epochs can
  // no longer affect any restore. chosenOK covers restores already in progress.
  val oldOwnersCannotChangeState = s.staleOK and s.chosenOK
  // Guarantee 4 as the design words it: once an owner at epoch e has released a
  // reply, every restore that lists afterwards reads epoch e or newer, and a file
  // landing in an older epoch changes nothing it returns.
  val repliedEpochBlocksOlder = s.blockOK
  // B4 (failure 7): an epoch with no TXID 1 has no replies and nothing else stored.
  val emptyEpochIsHarmless = all {
    replies.forall(i => s.files.get(s.ops.get(i).epoch).get(1).present),
    EPOCHS.forall(e => not(s.files.get(e).get(1).present) implies
      TXIDS.forall(t => not(s.files.get(e).get(t).present))),
  }
  // B5 (uploader): folders are 1..k with no gaps and no TXID ever held two contents.
  val foldersAreWellFormed = s.sameBytesOK and EPOCHS.forall(e => TXIDS.forall(t =>
    (s.files.get(e).get(t).present and t > 1) implies s.files.get(e).get(t - 1).present))
  // B6 (restore): a restore's result is a prefix of its epoch's replay, so it never
  // applied a file across a gap.
  val restoresNeverSkip = s.noSkipOK
  // B7 (failure 8, reuse rule): while its claim is the newest, a reused database equals a restore.
  val reuseMatchesRestore = s.reuseOK
  // B8 (restore): the listing always gives an answer. listFinish has no guard on the
  // bucket's contents, so this needs only that TXID 1 is a snapshot wherever it
  // exists, and that "nothing to restore" can only mean nothing was ever replied.
  val restoreAlwaysPossible = all {
    EPOCHS.forall(e => s.files.get(e).get(1).present implies s.files.get(e).get(1).snapshot),
    newestWithFirst(presentIn(s.files)) == 0 implies replies.size() == 0,
  }
  // B9 (eviction and handoff): a close with nothing left to send leaves a stored
  // snapshot of every commit as its epoch's newest file, whether or not it stored it.
  val closesEndOnASnapshot = NODES.forall(n => {
    val x = s.nodes.get(n)
    (x.phase == 5 and x.sending == 0) implies {
      val newest = s.files.get(x.epoch).get(x.nextTxid - 1)
      newest.present and newest.snapshot and newest.log == x.local
    }
  })
  val storageSafety = repliedChangesSurvive and restoredIsRealHistory and oldOwnersCannotChangeState and repliedEpochBlocksOlder and
    emptyEpochIsHarmless and foldersAreWellFormed and restoresNeverSkip and reuseMatchesRestore and restoreAlwaysPossible and
    closesEndOnASnapshot
  val safety = ownershipSafety and storageSafety

  // Reachability witnesses: quint run reports how often each is found.
  val sawReply = replies.size() > 0
  val sawTakeover = s.epoch >= 2 and replies.exists(i => s.ops.get(i).epoch == 1)
  val sawTwoFiles = EPOCHS.exists(e => s.files.get(e).get(3).present)
  val sawLaterSnapshot = EPOCHS.exists(e => TXIDS.exists(t => t > 1 and s.files.get(e).get(t).snapshot))
  val sawEmptyEpoch = EPOCHS.exists(e => e < s.epoch and not(s.files.get(e).get(1).present)) and
    newestWithFirst(presentIn(s.files)) > 0
  val sawReuse = s.event == "reuseLocal"
  val sawLateClaim = s.event == "claimLateLand"
}
