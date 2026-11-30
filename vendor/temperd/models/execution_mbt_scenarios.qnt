// Written schedules for paths that random traces of execution_mbt.qnt rarely reach.
// Each one runs on the real engine, as a random trace does.
module execution_mbt_scenarios {
  import execution.* from "./execution"
  import execution_mbt.* from "./execution_mbt"

  // ---- One named step each, where `actorStep` would choose among them ----
  def d(name: str, a: int): Driver = { ...quiet, name: name, actor: a, msg: x(a).cur }
  action send(i: int, w: bool, sends: bool): bool = acceptOn(i, w, sends)
  // Whatever Rust does by itself comes next.
  action due: bool = {
    nondet b = dueActors.oneOf()
    forcedOn(b)
  }
  action claimed(a: int): bool = all { claimWon(a), driver' = d("claimWon", a) }
  action restoredOn(a: int): bool = all { restored(a), driver' = d("restored", a) }
  action landed(a: int): bool = all { snapshotLand(a), driver' = d("snapshotLand", a) }
  action hookDone(a: int): bool = all { built(a), driver' = d("built", a) }
  action wrote(a: int): bool = all { handlerWrite(a), driver' = d("handlerWrite", a) }
  action sentOut(a: int): bool = all { handlerSend(a), driver' = d("handlerSend", a) }
  action waits(a: int): bool = all { awaitStart(a), driver' = d("awaitStart", a) }
  action wakes(a: int): bool = all { awaitEnd(a), driver' = d("awaitEnd", a) }
  action blocks(a: int): bool = all { blockStart(a), driver' = d("blockStart", a) }
  action unblocks(a: int): bool = all { blockEnd(a), driver' = d("blockEnd", a) }
  action late(a: int): bool = all { deadline(a), driver' = d("deadline", a) }
  action cancelled(a: int): bool = all { cancelTaken(a), driver' = d("cancelTaken", a) }
  action ok(a: int): bool = all { returnOk(a), driver' = d("returnOk", a) }
  action fails(a: int): bool = all { returnFail(a), driver' = d("returnFail", a) }
  action committed(a: int): bool = all { commit(a), driver' = d("commit", a) }
  action rolled(a: int): bool = all { rollback(a), driver' = d("rollback", a) }
  action hookAgain(a: int): bool = all { rebuilt(a), driver' = d("rebuilt", a) }
  action hookFails(a: int): bool = all { buildFailed(a), driver' = d("buildFailed", a) }
  action copied(a: int): bool = all { captureDone(a), driver' = d("captureDone", a) }
  action stored(a: int): bool = all { uploadLand(a), driver' = d("uploadLand", a) }
  action reads(a: int): bool = all { checkRead(a), driver' = d("checkRead", a) }
  action answers(a: int): bool = all { checkResponse(a), driver' = d("checkResponse", a) }
  action finishes(a: int): bool = all { closeFinish(a), driver' = d("closeFinish", a) }
  action stolen(a: int): bool = all { steal(a), driver' = d("steal", a) }
  action leftoverEnds(a: int): bool = all { zombieGone(a), driver' = d("zombieGone", a) }
  action idleTimer(a: int): bool = all { closeStart(a), driver' = d("idleClose", a) }
  action timesOut(a: int): bool = all { noRoom(a), driver' = d("noRoom", a) }

  // An actor with no mail waiting comes up, and starts message `i`.
  run loadAndStart(i: int): bool = {
    val a = actorOf(i)
    send(i, true, false).then(due).then(claimed(a)).then(restoredOn(a)).then(landed(a))
      .then(hookDone(a)).then(due)
  }
  // The running handler writes twice, returns and commits. Its file lands and its reply leaves.
  run writeAndRelease(a: int): bool =
    wrote(a).then(wrote(a)).then(ok(a)).then(committed(a))
      .then(due).then(copied(a)).then(stored(a)).then(due).then(reads(a)).then(answers(a))

  // ---- The log limit ----
  // Two commits fill the log, and the next handler waits for a compaction.
  run logLimitHoldsTheNextHandlerTest = {
    mbtInit.then(send(1, true, false)).then(due).then(send(2, true, false)).then(claimed(1))
      .then(restoredOn(1)).then(landed(1)).then(hookDone(1)).then(due)
      .then(wrote(1)).then(wrote(1)).then(ok(1)).then(send(3, true, false)).then(committed(1)).then(due)
      .then(due)
      .then(wrote(1)).then(wrote(1)).then(ok(1)).then(copied(1)).then(stored(1)).then(due)
      .then(committed(1)).then(reads(1)).then(answers(1)).then(due).then(copied(1))
      .then(due).then(due)
      .then(all { assert(x(1).cur == 3 and x(1).resettable), stored(1) })
  }

  // ---- Deadlines ----
  run cancelLandsAtAnAwaitTest = {
    mbtInit.then(loadAndStart(1)).then(waits(1)).then(late(1)).then(cancelled(1)).then(rolled(1))
      .then(due).then(reads(1)).then(answers(1)).then(hookAgain(1))
      .then(all { assert(m(1).status == "released" and not(m(1).ok)), send(2, true, false) })
      .then(due)
  }
  run deadlineReachesABlockedHandlerTest = {
    mbtInit.then(loadAndStart(1)).then(blocks(1)).then(late(1)).then(unblocks(1)).then(wrote(1)).then(wrote(1)).then(ok(1)).then(rolled(1))
      .then(due).then(reads(1)).then(answers(1)).then(hookAgain(1))
  }

  // ---- Failed handlers and hooks ----
  run errorKeepsTheActorAndRebuildsTest = {
    mbtInit.then(loadAndStart(1)).then(wrote(1)).then(fails(1)).then(rolled(1))
      .then(due).then(hookAgain(1)).then(reads(1)).then(answers(1))
      .then(all { assert(x(1).saved == []), send(2, true, false) }).then(due)
      .then(writeAndRelease(1))
  }
  run rebuildThatFailsClosesTheActorTest = {
    mbtInit.then(loadAndStart(1)).then(fails(1)).then(rolled(1)).then(due)
      .then(send(2, true, false)).then(hookFails(1)).then(reads(1)).then(answers(1))
      .then(finishes(1)).then(send(3, false, false)).then(due)
  }
  run firstHookThatFailsRefusesTheMailTest = {
    mbtInit.then(send(1, true, false)).then(due).then(claimed(1)).then(restoredOn(1))
      .then(hookFails(1)).then(all { assert(m(1).status == "refused"), landed(1) }).then(finishes(1))
  }

  // ---- Closing ----
  run idleCloseWithMailReloadsTest = {
    mbtInit.then(loadAndStart(1)).then(writeAndRelease(1)).then(idleTimer(1)).then(send(2, false, false))
      .then(finishes(1)).then(due).then(claimed(1)).then(restoredOn(1)).then(landed(1)).then(hookDone(1)).then(due)
      .then(ok(1)).then(committed(1)).then(due).then(reads(1)).then(answers(1))
      .then(all { assert(m(2).status == "released" and m(2).view == [1, 1]), send(3, true, false) })
      .then(due)
  }
  run idleCloseMakesRoomForAnotherActorTest = {
    mbtInit.then(loadAndStart(1)).then(writeAndRelease(1)).then(loadAndStart(4))
      .then(idleTimer(1)).then(finishes(1))
      .then(send(5, false, false)).then(due)
  }

  // ---- Room ----
  run waitForRoomTimesOutTest = {
    mbtInit.then(loadAndStart(1)).then(loadAndStart(4)).then(send(5, false, false)).then(timesOut(3))
      .then(all { assert(m(5).status == "refused"), wrote(1) })
  }
  run waitForRoomEndsInALoadTest = {
    mbtInit.then(loadAndStart(1)).then(loadAndStart(4)).then(send(5, false, false))
      .then(wrote(2)).then(wrote(2)).then(ok(2)).then(committed(2))
      .then(due).then(copied(2)).then(stored(2)).then(due).then(reads(2)).then(answers(2)).then(due)
      .then(finishes(2)).then(due).then(claimed(3))
  }

  // ---- Fences ----
  // A rival takes the actor while its handler is out. The reload waits for the handler.
  run reloadWaitsForLeftoverHandlerTest = {
    mbtInit.then(send(1, false, false)).then(due).then(send(2, true, false)).then(claimed(1)).then(restoredOn(1))
      .then(landed(1)).then(hookDone(1)).then(due).then(ok(1)).then(committed(1)).then(due).then(due)
      .then(stolen(1)).then(reads(1)).then(answers(1))
      .then(all { assert(x(1).zombie and m(1).status == "error" and m(2).status == "error"), send(3, false, false) })
      .then(all { assert(x(1).stage == "waiting"), leftoverEnds(1) })
      .then(due).then(claimed(1)).then(restoredOn(1)).then(landed(1)).then(hookDone(1)).then(due)
  }
  // A commit lands after the fence, and no second reply comes of it.
  run commitAfterAFenceMakesNoReplyTest = {
    mbtInit.then(send(1, false, false)).then(due).then(send(2, true, false)).then(claimed(1)).then(restoredOn(1))
      .then(landed(1)).then(hookDone(1)).then(due).then(ok(1)).then(committed(1)).then(due).then(due)
      .then(wrote(1)).then(wrote(1)).then(ok(1))
      .then(stolen(1)).then(reads(1)).then(answers(1))
      .then(all { assert(x(1).zombie), leftoverEnds(1) })
  }
}
