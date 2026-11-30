// Written schedules for paths that random traces of actor_requests_mbt.qnt rarely reach. Each one runs on the real cluster, as a
// random trace does, and fails here if the model cannot take it.
module actor_requests_mbt_scenarios {
  import actor_requests.* from "./actor_requests"
  import actor_requests_mbt.* from "./actor_requests_mbt"

  pure def req(t: int, origin: int): Sent = { t: t, origin: origin }
  pure def ans(t: int, origin: int, kind: str): Answer = { label: t, origin: origin, kind: kind }
  // A driver compares a state only when it knows what comes next, so a schedule's last state needs a step after it.
  action last = all { s' = s, driver' = { ...quiet, name: "init" }, same }
  run begin(t: int): bool = sendOn(t).then(handleOn(t)).then(save1On)
  run credited(t: int, o: int): bool = arriveOn(req(t, o)).then(save2On)

  run happyPathTest = mbtInit.then(begin(1)).then(credited(1, 1)).then(responseOn(ans(1, 1, "reply"))).then(save1On)
    .then(last)

  run twoTransfersKeepTheirLabelsTest = mbtInit.then(begin(1)).then(begin(2)).then(arriveOn(req(1, 1))).then(save2On)
    .then(responseOn(ans(1, 1, "reply"))).then(save1On)
    .then(arriveOn(req(2, 1))).then(save2On).then(responseOn(ans(2, 1, "reply"))).then(save1On).then(last)

  // The second handler reads the first's unsaved changes, and a crash loses both.
  run secondHandlerReadsUnsavedWorkTest = mbtInit.then(sendOn(1)).then(handleOn(1)).then(sendOn(2)).then(handleOn(2))
    .then(save1On).then(crash1On).then(last)

  // A repeat arrives behind an unsaved credit, and shares its check.
  run repeatBehindAnUnsavedCreditTest = mbtInit.then(begin(1)).then(arriveOn(req(1, 1))).then(fireOn(1)).then(save1On)
    .then(save2On).then(arriveOn(req(1, 1))).then(save2On).then(responseOn(ans(1, 1, "reply"))).then(save1On).then(last)
  run repeatsShareACheckTest = mbtInit.then(begin(1)).then(breakLostOn(req(1, 1))).then(fireOn(1)).then(save1On)
    .then(arriveOn(req(1, 1))).then(responseOn(ans(1, 1, "unknown"))).then(save2On).then(last)

  // The request never arrives. The timer sends it again.
  run lostRequestTest = mbtInit.then(begin(1)).then(breakLostOn(req(1, 1))).then(responseOn(ans(1, 1, "unknown")))
    .then(fireOn(1)).then(save1On).then(credited(1, 1)).then(responseOn(ans(1, 1, "reply"))).then(save1On).then(last)

  // The reply is lost, and the repeat finds the credit applied.
  run lostReplyTest = mbtInit.then(begin(1)).then(credited(1, 1)).then(breakReplyOn(ans(1, 1, "reply")))
    .then(responseOn(ans(1, 1, "unknown"))).then(fireOn(1)).then(save1On).then(credited(1, 1))
    .then(responseOn(ans(1, 1, "reply"))).then(save1On).then(last)
  run lostReplyWithALateResponseTest = mbtInit.then(begin(1)).then(credited(1, 1)).then(breakReplyOn(ans(1, 1, "reply")))
    .then(responseLostOn(ans(1, 1, "unknown"))).then(fireOn(1)).then(save1On).then(credited(1, 1))
    .then(breakReplyOn(ans(1, 1, "reply"))).then(responseOn(ans(1, 1, "unknown"))).then(last)

  // A frame already read still runs after the connection broke, and its reply reaches nobody.
  run brokenConnectionStillCreditsTest = mbtInit.then(begin(1)).then(breakStillRunsOn(req(1, 1)))
    .then(responseOn(ans(1, 1, "unknown"))).then(arriveOn(req(1, 1))).then(save2On)
    .then(ghostOn(req(1, 1))).then(last)

  run handlerErrorResponseTest = mbtInit.then(begin(1)).then(creditFailsOn(req(1, 1))).then(responseOn(ans(1, 1, "handler")))
    .then(fireOn(1)).then(save1On).then(credited(1, 1)).then(responseOn(ans(1, 1, "reply"))).then(save1On).then(last)
  run neverRanResponseTest = mbtInit.then(begin(1)).then(creditRefusedOn(req(1, 1))).then(responseOn(ans(1, 1, "neverRan")))
    .then(fireOn(1)).then(save1On).then(credited(1, 1)).then(responseOn(ans(1, 1, "reply"))).then(save1On).then(last)

  // Account 2's node dies with one credit unsaved, then with two, and then with a repeat.
  run receiverCrashTest = mbtInit.then(begin(1)).then(arriveOn(req(1, 1))).then(crash2On).then(responseOn(ans(1, 1, "unknown")))
    .then(fireOn(1)).then(save1On).then(credited(1, 1)).then(responseOn(ans(1, 1, "reply"))).then(save1On).then(last)
  run receiverCrashWithTwoUnsavedTest = mbtInit.then(begin(1)).then(begin(2)).then(arriveOn(req(1, 1))).then(arriveOn(req(2, 1)))
    .then(crash2On).then(responseOn(ans(2, 1, "unknown"))).then(responseOn(ans(1, 1, "unknown"))).then(last)
  run receiverCrashAfterARepeatTest = mbtInit.then(begin(1)).then(credited(1, 1)).then(responseLostOn(ans(1, 1, "reply")))
    .then(fireOn(1)).then(save1On).then(arriveOn(req(1, 1))).then(crash2On).then(responseOn(ans(1, 1, "unknown"))).then(last)

  // Account 1's node dies with the reply on its way, and the timer finishes the transfer.
  run requesterCrashTest = mbtInit.then(begin(1)).then(credited(1, 1)).then(crash1On)
    .then(fireOn(1)).then(save1On).then(credited(1, 2)).then(responseOn(ans(1, 2, "reply"))).then(save1On).then(last)
  // A request on its way when its requester dies runs anyway, or never arrives.
  run answerToADeadRunGoesNowhereTest = mbtInit.then(begin(1)).then(crash1On).then(credited(1, 1)).then(last)
  run frameOfADeadRunIsLostTest = mbtInit.then(begin(1)).then(crash1On).then(breakLostOn(req(1, 1))).then(last)
  run deadRunsCreditFailsAndIsRefusedTest = mbtInit.then(begin(1)).then(begin(2)).then(crash1On)
    .then(creditFailsOn(req(1, 1))).then(creditRefusedOn(req(2, 1))).then(last)

  // A Response follows an actor that moved, and a move loses nothing.
  run responseFollowsAMoveTest = mbtInit.then(begin(1)).then(credited(1, 1)).then(move1On)
    .then(responseOn(ans(1, 1, "reply"))).then(save1On).then(last)
  run timerFiresAfterAMoveTest = mbtInit.then(begin(1)).then(move1On).then(fireOn(1)).then(save1On).then(credited(1, 2))
    .then(responseOn(ans(1, 2, "reply"))).then(save1On).then(last)
  run clientFollowsAMoveTest = mbtInit.then(begin(1)).then(move1On).then(sendOn(2)).then(handleOn(2)).then(save1On).then(last)

  // A lost ownership drops unsaved work, and the client gets the unknown error.
  run fenceDropsUnsavedWorkTest = mbtInit.then(sendOn(1)).then(handleOn(1)).then(fence1On).then(last)
  run fenceWithNothingUnsavedTest = mbtInit.then(begin(1)).then(fence1On).then(fireOn(1)).then(save1On).then(credited(1, 2))
    .then(responseOn(ans(1, 2, "reply"))).then(save1On).then(last)
  run responseReachesAFencedActorsNewOwnerTest = mbtInit.then(begin(1)).then(credited(1, 1)).then(fence1On)
    .then(responseOn(ans(1, 1, "reply"))).then(save1On).then(last)

  // The client's connection breaks, and the handler runs and saves anyway.
  run unknownButSavedTest = mbtInit.then(sendOn(1)).then(handleOn(1)).then(clientBreakOn(1)).then(save1On).then(last)
  run brokenClientFrameStillRunsTest = mbtInit.then(sendOn(1)).then(clientBreakOn(1)).then(handleOn(1)).then(save1On).then(last)

  // A refusal proves nothing ran, so the client sends again and the money moves once.
  run clientRetriesNeverRanTest = mbtInit.then(sendOn(1)).then(refuseOn(1)).then(sendOn(1)).then(handleOn(1)).then(save1On).then(last)

  // A crash after the Response started clearing leaves the transfer pending, and an overdue timer fires.
  run clearLostTest = mbtInit.then(begin(1)).then(credited(1, 1)).then(responseOn(ans(1, 1, "reply"))).then(crash1On)
    .then(fireOn(1)).then(save1On).then(credited(1, 2)).then(responseOn(ans(1, 2, "reply"))).then(save1On).then(last)
  run crashUndoesAFiringTest = mbtInit.then(begin(1)).then(fireOn(1)).then(crash1On).then(overdueOn(1)).then(save1On).then(last)

  // A timer's firings fail until its retries run out, which is failure A14.
  run strandedTransferTest = mbtInit.then(begin(1)).then(breakLostOn(req(1, 1))).then(fireFailsOn(1)).then(fireFailsOn(1))
    .then(responseOn(ans(1, 1, "unknown"))).then(last)
  run failedFiringThenAGoodOneTest = mbtInit.then(begin(1)).then(breakLostOn(req(1, 1))).then(fireFailsOn(1)).then(fireOn(1))
    .then(save1On).then(fireFailsOn(1)).then(last)

  // A Response can be lost, and the timer covers it.
  run lostResponseTimerCoversTest = mbtInit.then(begin(1)).then(credited(1, 1)).then(responseLostOn(ans(1, 1, "reply")))
    .then(fireOn(1)).then(save1On).then(credited(1, 1)).then(responseOn(ans(1, 1, "reply"))).then(save1On).then(last)

  // Two answers for one transfer, and the second finds nothing pending.
  run lateResponseTest = mbtInit.then(begin(1)).then(credited(1, 1)).then(fireOn(1)).then(save1On)
    .then(responseOn(ans(1, 1, "reply"))).then(arriveOn(req(1, 1))).then(save2On).then(responseOn(ans(1, 1, "reply"))).then(save1On)
    .then(last)

  // Two answers with one label on their way at once, which the model's set cannot tell apart.
  run twoAnswersFoldTest = mbtInit.then(begin(1)).then(credited(1, 1)).then(fireOn(1)).then(save1On).then(credited(1, 1))
    .then(responseOn(ans(1, 1, "reply"))).then(save1On).then(last)
}
