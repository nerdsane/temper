module execution_flow_scenarios {
  import execution_flow.* from "./execution_flow"
  action violates(p: bool): bool = all { not(p), s' = s }

  run ownA(n) = claim(n, 1).then(restore(n, 1)).then(snapshotLand(n, 1))
  run ownB(n) = claim(n, 2).then(restore(n, 2)).then(snapshotLand(n, 2))
  run saveA(n) = capture(n, 1).then(uploadLand(n, 1))
  run gateA(n) = checkStart(n, 1).then(checkRead(n, 1)).then(checkResponse(n, 1))
  run saveB(n) = capture(n, 2).then(uploadLand(n, 2))
  run gateB(n) = checkStart(n, 2).then(checkRead(n, 2)).then(checkResponse(n, 2))

  // The transfer on the actor API tab: account 1 changes, then account 2 receives the credit.
  run transferTest = init.then(ownA(1)).then(ownB(2)).then(invoke(1)).then(handle(1, 1)).then(saveA(1)).then(gateA(1))
    .then(all { s.msgs.get(3).status == "inflight", s.msgs.get(3).cause == [1], safety, s' = s })
    .then(handle(2, 3)).then(all { safety, s' = s })

  // A message waits for its change: nothing leaves before the upload and the check.
  run noSendBeforeCheckTest = init.then(ownA(1)).then(invoke(1)).then(handle(1, 1)).then(saveA(1))
    .then(all { s.msgs.get(3).status == "idle", safety, s' = s })

  // The sender crashes after its message left. A new owner still has the change.
  run senderCrashesAfterSendTest = init.then(ownA(1)).then(ownB(2)).then(invoke(1)).then(handle(1, 1)).then(saveA(1)).then(gateA(1))
    .then(crash(1)).then(claim(2, 1)).then(restore(2, 1))
    .then(all { i(2, 1).local == [1], safety, s' = s })

  // The sender crashes before its message left. The message is lost, as design failure 5 says.
  run senderCrashesBeforeSendTest = init.then(ownA(1)).then(ownB(2)).then(invoke(1)).then(handle(1, 1)).then(crash(1))
    .then(all { s.msgs.get(3).status == "idle", s.msgs.get(1).status == "failed", safety, s' = s })

  // A replaced owner's check fails, so its message never leaves.
  run replacedOwnerSendsNothingTest = init.then(ownA(1)).then(invoke(1)).then(handle(1, 1)).then(saveA(1))
    .then(claim(2, 1)).then(restore(2, 1)).then(gateA(1))
    .then(all { s.msgs.get(3).status == "idle", s.msgs.get(1).status == "failed", safety, s' = s })

  // The order the takeover witness needs: the message left, then the sender was claimed again.
  run takeoverAfterSendTest = init.then(ownA(1)).then(ownB(2)).then(invoke(1)).then(handle(1, 1)).then(saveA(1)).then(gateA(1))
    .then(all { s.msgs.get(3).sentEpoch == 1, witnessTakeoverAfterSend, s' = s })
    .then(claim(2, 1))
    .then(all { not(witnessTakeoverAfterSend), s.epoch.get(1) == 2, safety, s' = s })

  // F4: two actors send to each other at once, and both messages are handled.
  run f4MutualSendsTest = init.then(ownA(1)).then(ownB(2)).then(invoke(1)).then(invoke(2))
    .then(handle(1, 1)).then(handle(2, 2)).then(saveA(1)).then(saveB(2)).then(gateA(1)).then(gateB(2))
    .then(handle(2, 3)).then(handle(1, 4))
    .then(all { s.msgs.get(3).handled == 1, s.msgs.get(4).handled == 1, safety, s' = s })

  // ---- Rule removals ----
  run ctlSendBeforeDurableTest = initMut("SEND_BEFORE_DURABLE").then(ownA(1)).then(ownB(2)).then(invoke(1)).then(handle(1, 1))
    .then(violates(sentChangesSurvive))
  run ctlSendBeforeDurableReceiverSeesLostTest = initMut("SEND_BEFORE_DURABLE").then(ownA(1)).then(ownB(2)).then(invoke(1)).then(handle(1, 1))
    .then(crash(1)).then(handle(2, 3)).then(claim(1, 1)).then(restore(1, 1))
    .then(all { i(1, 1).local == [], s.msgs.get(3).handled == 1, not(sentChangesSurvive), s' = s })
  run ctlSendWithoutCheckTest = initMut("SEND_WITHOUT_CHECK").then(ownA(1)).then(invoke(1)).then(handle(1, 1))
    .then(claim(2, 1)).then(restore(2, 1)).then(snapshotLand(2, 1)).then(saveA(1)).then(gateA(1))
    .then(violates(sentChangesSurvive))
  run ctlResendUnknownTest = initMut("RESEND_UNKNOWN").then(ownA(1)).then(invoke(1)).then(handle(1, 1)).then(saveA(1)).then(crash(1))
    .then(resendAfterFailure(1)).then(claim(2, 1)).then(restore(2, 1)).then(handle(2, 1))
    .then(violates(atMostOnce))
  run ctlWaitForAnswerTest = initMut("WAIT_FOR_ANSWER").then(ownA(1)).then(ownB(2)).then(invoke(1)).then(invoke(2))
    .then(handle(1, 1)).then(handle(2, 2))
    .then(violates(noWaitCycle))
  // With waits, each actor's next message cannot run, so each waits on the other for good.
  run ctlWaitForAnswerStuckTest = initMut("WAIT_FOR_ANSWER").then(ownA(1)).then(ownB(2)).then(invoke(1)).then(invoke(2))
    .then(handle(1, 1)).then(handle(2, 2))
    .then(handle(2, 3).fail())
}
