// One owner in one epoch, from a handler's commit to "durable through TXID k".
//
// Models SQLite's WAL at frame level because the design's guarantees depend on
// frame-level rules: uncommitted pages can spill into the WAL, a checkpoint is
// held back only by a reader, and a WAL reset renumbers frames.
//
// A crash ends this model's story; the next activation is storage.qnt's job.
// s.mut is frozen at init. It is NONE for the protocol and otherwise removes
// one named rule, which is how the negative controls are built.
module storage_pipeline {
  pure val NONE = 0
  pure val READ_UNCOMMITTED = 1 // capturer reads past the last commit mark
  pure val CHECKPOINT_UNCOPIED = 2 // checkpoint runs with no reader holding it back
  pure val IGNORE_WAL_RESET = 3 // capturer keeps its old position after a reset
  pure val MERGE_OLDEST = 4 // a file keeps a page's oldest frame, not its newest
  pure val ACK_EARLY = 5 // durable is reported before the object lands
  pure val OUT_OF_ORDER = 6 // the uploader sends any built file, not the next one
  pure val GUESS_TXID = 7 // a reply is bound to the next file number at handling
  pure val SNAPSHOT_FROM_DB = 8 // a snapshot copies the database file and misses the WAL

  pure val PAGES = Set(1, 2)
  pure val TXNS = Set(1, 2, 3)
  pure val READ = 4 // A message that only reads.
  pure val MESSAGES = Set(1, 2, 3, READ)
  pure val MAX_FILES = 4
  pure val NO_PAGE = -1
  pure val BASE: int -> int = PAGES.mapBy(_ => 0) // database as restored
  pure val BLANK: int -> int = PAGES.mapBy(_ => NO_PAGE)

  // A page's value is the transaction that last wrote it, so a torn or
  // rolled-back transaction is visible in the page contents themselves.
  pure def txnPages(t: int): List[int] = if (t == 2) [2] else [1, 2]

  type Frame = { page: int, txn: int, commit: bool }
  // commits is bookkeeping: which commits this pass covered. Real files hold pages.
  type File = { snapshot: bool, pages: int -> int, commits: List[int] }
  type Msg = { status: int, view: List[int], bound: int } // 0 none, 1 handled, 2 bound, 3 released
  type State = {
    mut: int, alive: bool,
    db: int -> int, wal: List[Frame], gen: int, backfilled: int, lastCommit: int,
    open: int, spilled: int, used: Set[int], commitLog: List[int],
    reader: int, captured: int, capGen: int, // reader -1 means no read transaction
    files: List[File], inflight: Set[int], attempt: int, bucket: Set[int], confirmed: int,
    msgs: int -> Msg, order: List[int], nBound: int, nReleased: int,
    event: str }
  var s: State

  pure def initialState(m: int): State = {
    mut: m, alive: true,
    db: BASE, wal: [], gen: 0, backfilled: 0, lastCommit: 0,
    open: 0, spilled: 0, used: Set(), commitLog: [],
    reader: -1, captured: 0, capGen: 0,
    files: [], inflight: Set(), attempt: 0, bucket: Set(), confirmed: 0,
    msgs: MESSAGES.mapBy(_ => { status: 0, view: [], bound: 0 }), order: [], nBound: 0, nReleased: 0,
    event: "init" }
  action init = s' = initialState(NONE)

  pure def prefix(a: List[int], b: List[int]): bool =
    a.length() <= b.length() and a.indices().forall(i => a[i] == b[i])
  pure def applyFrames(m: int -> int, fs: List[Frame]): int -> int =
    fs.foldl(m, (acc, f) => acc.set(f.page, f.txn))
  pure def applyCommits(m: int -> int, ts: List[int]): int -> int =
    ts.foldl(m, (acc, t) => txnPages(t).foldl(acc, (a, p) => a.set(p, t)))
  pure def applyFile(m: int -> int, f: File): int -> int =
    PAGES.mapBy(p => if (f.pages.get(p) == NO_PAGE) m.get(p) else f.pages.get(p))
  pure def commitsIn(fs: List[Frame]): List[int] =
    fs.foldl([], (acc, f) => if (f.commit) acc.append(f.txn) else acc)
  // Only READ_UNCOMMITTED's mark can pass the WAL's end, once the WAL shrinks under
  // it; then the capturer reads the frames that are there.
  pure def between(fs: List[Frame], low: int, high: int): List[Frame] = {
    val top = if (high < fs.length()) high else fs.length()
    if (low < top) fs.slice(low, top) else []
  }
  // Commits covered by files 1..k.
  pure def commitsThrough(files: List[File], k: int): List[int] =
    files.slice(0, k).foldl([], (acc, f) => acc.concat(f.commits))
  // Apply files j..k (1-based), where file j is expected to be a snapshot.
  pure def replayFrom(files: List[File], j: int, k: int): int -> int =
    files.slice(j - 1, k).foldl(BLANK, (m, f) => applyFile(m, f))
  pure def fileNumbers(files: List[File]): Set[int] =
    if (files.length() == 0) Set() else 1.to(files.length())

  // ---- Handler and SQLite writer ----
  action begin(t) = all {
    s.alive, s.open == 0, TXNS.contains(t), not(s.used.contains(t)),
    s' = { ...s, open: t, spilled: 0, used: s.used.union(Set(t)), event: "begin" } }
  // Cache pressure can push uncommitted pages into the WAL with no commit mark.
  action spill = all {
    s.alive, s.open != 0, s.spilled + 1 < txnPages(s.open).length(),
    s' = { ...s, spilled: s.spilled + 1, event: "spill",
      wal: s.wal.append({ page: txnPages(s.open)[s.spilled], txn: s.open, commit: false }) } }
  action commit = all { s.alive, s.open != 0,
    val ps = txnPages(s.open)
    val appended = range(s.spilled, ps.length()).foldl(s.wal, (w, i) =>
      w.append({ page: ps[i], txn: s.open, commit: i == ps.length() - 1 }))
    s' = { ...s, wal: appended, lastCommit: appended.length(), open: 0, spilled: 0,
      commitLog: s.commitLog.append(s.open), order: s.order.append(s.open),
      msgs: s.msgs.setBy(s.open, m => { ...m, status: 1, view: s.commitLog.append(s.open) }),
      event: "commit" } }
  // A rollback rewinds the WAL to the last commit mark.
  action rollback = all { s.alive, s.open != 0,
    s' = { ...s, wal: s.wal.slice(0, s.lastCommit), open: 0, spilled: 0, event: "rollback" } }
  action handleRead = all { s.alive, s.open == 0, s.msgs.get(READ).status == 0,
    s' = { ...s, order: s.order.append(READ),
      msgs: s.msgs.setBy(READ, m => { ...m, status: 1, view: s.commitLog }), event: "handleRead" } }

  // ---- Capturer ----
  // To see new commits the capturer must end its read transaction and begin
  // another. These really are two steps: commits can land between them.
  action capturerRelease = all { s.alive, s.reader >= 0,
    s' = { ...s, reader: -1, event: "capturerRelease" } }
  action capturerAcquire = {
    val mark = if (s.mut == READ_UNCOMMITTED) s.wal.length() else s.lastCommit
    // SQLite gives a reader mark 0 when the WAL is fully copied into the file.
    val fullyCopied = s.backfilled == s.wal.length()
    val detected = s.mut != IGNORE_WAL_RESET
    all { s.alive, s.reader == -1,
      s' = { ...s, reader: if (fullyCopied) 0 else mark, capGen: s.gen,
        captured: if (s.capGen != s.gen and detected) 0 else s.captured, event: "capturerAcquire" } }
  }
  // One pass: one file with the pages after the capturer's position.
  action capturePass(asSnapshot) = {
    val frames = between(s.wal, s.captured, s.reader)
    val merged = if (s.mut == MERGE_OLDEST)
        frames.foldl(BLANK, (acc, f) => if (acc.get(f.page) == NO_PAGE) acc.set(f.page, f.txn) else acc)
      else applyFrames(BLANK, frames)
    val whole = if (s.mut == SNAPSHOT_FROM_DB) s.db
      else applyFrames(s.db, between(s.wal, s.backfilled, s.reader))
    all { s.alive, s.reader >= 0, s.files.length() < MAX_FILES,
      // TXID 1 of an epoch is always a snapshot, even with nothing new to copy.
      if (s.files.length() == 0) asSnapshot else (asSnapshot or frames.length() > 0),
      s' = { ...s, event: "capturePass",
        captured: if (s.reader > s.captured) s.reader else s.captured,
        files: s.files.append({ snapshot: asSnapshot, pages: if (asSnapshot) whole else merged,
          commits: commitsIn(frames) }) } }
  }
  // The capturer checkpoints only while its reader holds SQLite back to pages it
  // has copied. SQLite stops at the reader's mark; with no reader it would copy
  // up to the last commit, which is what CHECKPOINT_UNCOPIED allows.
  action checkpoint = {
    val limit = if (s.reader >= 0) s.reader else s.lastCommit
    all { s.alive, limit > s.backfilled,
      s.mut == CHECKPOINT_UNCOPIED or (s.reader >= 0 and s.captured >= s.reader),
      s' = { ...s, db: applyFrames(s.db, between(s.wal, s.backfilled, limit)), backfilled: limit,
        event: "checkpoint" } }
  }
  // SQLite's own conditions: everything copied, no reader using the WAL, no
  // transaction with spilled frames. It knows nothing about the capturer.
  action walReset = all { s.alive, s.wal.length() > 0, s.backfilled == s.wal.length(),
    s.reader <= 0, s.spilled == 0,
    s' = { ...s, wal: [], gen: s.gen + 1, backfilled: 0, lastCommit: 0, event: "walReset" } }

  // ---- Uploader. A PUT stays in the network independently of its sender. ----
  action uploadStart(t) = all { s.alive, s.attempt == 0,
    fileNumbers(s.files).contains(t), t > s.confirmed,
    s.mut == OUT_OF_ORDER or t == s.confirmed + 1,
    s' = { ...s, attempt: t, inflight: s.inflight.union(Set(t)), event: "uploadStart" } }
  action uploadLand(t) = all { s.inflight.contains(t),
    s' = { ...s, inflight: s.inflight.exclude(Set(t)), bucket: s.bucket.union(Set(t)), event: "uploadLand" } }
  // Failure 4 and failure 5: S3 stores nothing for a failed or corrupted upload.
  action uploadFail(t) = all { s.inflight.contains(t),
    s' = { ...s, inflight: s.inflight.exclude(Set(t)), event: "uploadFail" } }
  // Timeout or lost response. The PUT may still land; the retry has the same bytes.
  action uploadGiveUp = all { s.alive, s.attempt != 0, s' = { ...s, attempt: 0, event: "uploadGiveUp" } }
  action uploadAck = all { s.alive, s.attempt != 0,
    s.mut == ACK_EARLY or s.bucket.contains(s.attempt),
    s' = { ...s, confirmed: if (s.attempt > s.confirmed) s.attempt else s.confirmed, attempt: 0, event: "uploadAck" } }

  // ---- Binding replies to TXIDs, in handling order ----
  // A reply is bound once every commit it reflects is in a file, to the first
  // file that covers them. GUESS_TXID binds at once to the number the next file
  // will get, and a commit racing the capturer's pass then lands in a later file.
  pure def firstCovering(files: List[File], view: List[int]): int =
    fileNumbers(files).filter(k => prefix(view, commitsThrough(files, k)))
      .fold(files.length() + 1, (a, k) => if (k < a) k else a)
  action bind = all { s.alive, s.nBound < s.order.length(),
    val i = s.order[s.nBound]
    val view = s.msgs.get(i).view
    all {
      s.mut == GUESS_TXID or prefix(view, commitsThrough(s.files, s.files.length())),
      val bound = if (s.mut == GUESS_TXID) s.files.length() + 1
        else if (view.length() == 0) 1 else firstCovering(s.files, view)
      s' = { ...s, nBound: s.nBound + 1, event: "bind",
        msgs: s.msgs.setBy(i, m => { ...m, status: 2, bound: bound }) } } }
  action release = all { s.alive, s.nReleased < s.nBound,
    val i = s.order[s.nReleased]
    all { s.msgs.get(i).bound <= s.confirmed,
      s' = { ...s, nReleased: s.nReleased + 1, event: "release",
        msgs: s.msgs.setBy(i, m => { ...m, status: 3 }) } } }
  // Process crash or power loss. Local state is gone; PUTs in flight can still land.
  action crash = all { s.alive,
    s' = { ...s, alive: false, open: 0, spilled: 0, attempt: 0, reader: -1, event: "crash" } }

  action stepWithin(ts, maxFiles) = {
    nondet t = ts.oneOf()
    nondet f = 1.to(MAX_FILES).oneOf()
    nondet asSnapshot = Bool.oneOf()
    any { begin(t), spill, commit, rollback, handleRead,
      capturerRelease, capturerAcquire,
      all { s.files.length() < maxFiles, capturePass(asSnapshot) },
      checkpoint, walReset,
      uploadStart(f), uploadLand(f), uploadFail(f), uploadGiveUp, uploadAck,
      bind, release, crash }
  }
  action step = stepWithin(TXNS, MAX_FILES)
  // Small enough for TLC to visit every reachable state.
  action smallStep = stepWithin(Set(1, 2), 3)
  // Simulation-only scheduler bias toward capture and upload progress.
  action simulationStep = {
    nondet choice = 0.to(5).oneOf()
    nondet t = TXNS.oneOf()
    nondet f = 1.to(MAX_FILES).oneOf()
    nondet asSnapshot = Bool.oneOf()
    if (choice == 0) step else any { begin(t), spill, commit, handleRead,
      capturerRelease, capturerAcquire, capturePass(asSnapshot), checkpoint, walReset,
      uploadStart(f), uploadLand(f), uploadAck, bind, release }
  }

  // Negative-control starting points. Each MUST fail the check named in scripts/storage_controls.py.
  action init_READ_UNCOMMITTED = s' = initialState(READ_UNCOMMITTED)
  action init_CHECKPOINT_UNCOPIED = s' = initialState(CHECKPOINT_UNCOPIED)
  action init_IGNORE_WAL_RESET = s' = initialState(IGNORE_WAL_RESET)
  action init_MERGE_OLDEST = s' = initialState(MERGE_OLDEST)
  action init_ACK_EARLY = s' = initialState(ACK_EARLY)
  action init_OUT_OF_ORDER = s' = initialState(OUT_OF_ORDER)
  action init_GUESS_TXID = s' = initialState(GUESS_TXID)
  action init_SNAPSHOT_FROM_DB = s' = initialState(SNAPSHOT_FROM_DB)

  // ---- Properties ----
  val numbers = fileNumbers(s.files)
  // P1 (guarantee 1, failure 1): a file holds whole committed transactions only.
  // No value from a rolled-back or half-copied transaction can pass this.
  val filesHoldWholeTransactions = numbers.forall(k => {
    val f = s.files[k - 1]
    if (f.snapshot) f.pages == applyCommits(BASE, commitsThrough(s.files, k))
    else f.pages == applyCommits(BLANK, f.commits)
  })
  // P2 (capturer): every commit is in exactly one file or still in the WAL, in
  // commit order. A WAL reset that drops an uncopied frame breaks the equality.
  val everyCommitCaptured = {
    val position = if (s.capGen == s.gen) s.captured else 0
    commitsThrough(s.files, s.files.length()).concat(commitsIn(between(s.wal, position, s.lastCommit))) == s.commitLog
  }
  // P3 (change files): replaying files from TXID 1, or from any later snapshot,
  // gives the database as of a commit boundary.
  val replayMatchesCommits = numbers.forall(k => {
    val expected = applyCommits(BASE, commitsThrough(s.files, k))
    all {
      s.files[0].snapshot,
      replayFrom(s.files, 1, k) == expected,
      numbers.forall(j => (j <= k and s.files[j - 1].snapshot) implies replayFrom(s.files, j, k) == expected)
    }
  })
  // P4 (failures 2, 4, 5): durable through k means files 1..k are in the bucket.
  val durableIsHonest = numbers.union(Set(0)).forall(k =>
    (k > 0 and k <= s.confirmed) implies s.bucket.contains(k))
  // Files land in TXID order, so the bucket never has a hole.
  val bucketHasNoGaps = s.bucket.forall(k => k == 1 or s.bucket.contains(k - 1))
  // P5 (reply gate): a bound reply's TXID covers every change it reflects, and a
  // released reply's changes are all durable.
  val repliesCoverTheirChanges = MESSAGES.forall(i => {
    val m = s.msgs.get(i)
    all {
      (m.status >= 2 and m.bound <= s.files.length()) implies prefix(m.view, commitsThrough(s.files, m.bound)),
      m.status == 3 implies prefix(m.view, commitsThrough(s.files, s.confirmed)),
    }
  })
  val safety = filesHoldWholeTransactions and everyCommitCaptured and replayMatchesCommits
    and durableIsHonest and bucketHasNoGaps and repliesCoverTheirChanges

  // Reachability witnesses: quint run reports how often each is found.
  val sawRelease = s.nReleased > 0
  val sawReset = s.gen > 0
  val sawLaterSnapshot = s.files.length() > 1 and s.files.indices().exists(i => i > 0 and s.files[i].snapshot)
  val sawBatch = s.files.indices().exists(i => s.files[i].commits.length() > 1)
}
