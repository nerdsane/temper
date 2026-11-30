// Written runs of the transfer. Each one fails if the path cannot happen or ends wrongly.
module actor_requests_scenarios {
  import actor_requests.* from "./actor_requests"

  action ok(p: bool): bool = all { assert(p), s' = s }
  pure def req(t: int, origin: int): Sent = { t: t, origin: origin }
  pure def ans(t: int, origin: int, kind: str): Answer = { label: t, origin: origin, kind: kind }

  run begin(t: int): bool = send(t).then(handleTransfer(t)).then(save1)
  def finished(t: int): bool = not(s.saved1.pending.contains(t)) and not(s.saved1.timers.contains(t)) and s.saved2.applied.contains(t)

  // Every message arrives, and nothing fails.
  run happyPathTest = init.then(begin(1)).then(arrive(req(1, 1))).then(save2).then(response(ans(1, 1, "reply"))).then(save1)
    .then(ok(finished(1) and s.saved1.balance == 10 and s.saved2.balance == 10 and s.client.get(1) == "ok"))

  // Two transfers overlap, and each Response clears only the one its label names.
  run twoTransfersKeepTheirLabelsTest = init.then(begin(1)).then(begin(2)).then(arrive(req(2, 1))).then(save2)
    .then(response(ans(2, 1, "reply"))).then(save1)
    .then(ok(s.saved1.pending == Set(1) and s.saved1.timers == Set(1) and s.saved2.applied == Set(2) and moneyConserved))
    .then(arrive(req(1, 1))).then(save2).then(response(ans(1, 1, "reply"))).then(save1)
    .then(ok(finished(1) and finished(2) and s.saved1.balance == 0 and s.saved2.balance == 20))

  // An error names its request by the label, and that transfer stays pending while the other clears.
  run errorStaysOnItsOwnTransferTest = init.then(begin(1)).then(begin(2)).then(breakLost(req(1, 1))).then(response(ans(1, 1, "unknown")))
    .then(ok(s.saved1.pending == Set(1, 2) and s.saved1.timers == Set(1, 2)))
    .then(arrive(req(2, 1))).then(save2).then(response(ans(2, 1, "reply"))).then(save1)
    .then(ok(s.saved1.pending == Set(1) and finished(2)))

  // The second handler reads the first's unsaved changes. A crash loses both together, and the money stays right.
  run secondHandlerReadsUnsavedWorkTest = init.then(send(1)).then(handleTransfer(1)).then(send(2)).then(handleTransfer(2))
    .then(ok(s.local1.balance == 0 and s.saved1.balance == 20 and s.held1.length() == 2))
    .then(save1).then(ok(s.saved1.balance == 10 and moneyConserved))
    .then(crash1).then(ok(s.local1.balance == 10 and s.saved1.pending == Set(1) and s.client.get(2) == "unknown" and moneyConserved))

  // A repeat arrives while the first credit is unsaved. The handler reads the unsaved credit and does not apply it twice.
  run repeatBehindAnUnsavedCreditTest = init.then(begin(1)).then(arrive(req(1, 1))).then(fire(1)).then(save1).then(arrive(req(1, 1)))
    .then(ok(s.held2.length() == 2 and s.held2[1].kind == "repeat"))
    .then(save2).then(save2).then(ok(s.credits.get(1) == 1 and s.repeats == 1 and s.saved2.balance == 10))

  // The request never arrives, so the timer sends it again.
  run lostRequestTest = init.then(begin(1)).then(breakLost(req(1, 1))).then(response(ans(1, 1, "unknown")))
    .then(ok(s.saved1.pending == Set(1) and s.saved1.timers == Set(1) and not(s.saved2.applied.contains(1))))
    .then(fire(1)).then(save1).then(arrive(req(1, 1))).then(save2).then(response(ans(1, 1, "reply"))).then(save1)
    .then(ok(finished(1) and s.credits.get(1) == 1))

  // The reply is lost after the credit was saved. The resend finds it applied and only replies.
  run lostReplyTest = init.then(begin(1)).then(arrive(req(1, 1))).then(save2).then(breakReply(ans(1, 1, "reply"))).then(response(ans(1, 1, "unknown")))
    .then(ok(s.saved1.pending == Set(1) and s.saved2.applied == Set(1)))
    .then(fire(1)).then(save1).then(arrive(req(1, 1))).then(ok(s.held2[0].kind == "repeat")).then(save2)
    .then(response(ans(1, 1, "reply"))).then(save1)
    .then(ok(finished(1) and s.credits.get(1) == 1 and s.repeats == 1 and s.saved2.balance == 10))

  // A frame already read still runs after the connection broke, so the error hides a credit.
  run brokenConnectionStillCreditsTest = init.then(begin(1)).then(breakStillRuns(req(1, 1))).then(response(ans(1, 1, "unknown")))
    .then(arrive(req(1, 1))).then(save2).then(ok(s.saved1.pending == Set(1) and s.saved2.applied == Set(1) and moneyConserved))
    .then(response(ans(1, 1, "reply"))).then(save1).then(ok(finished(1)))

  // A handler's failure and a refusal each reach the actor under the label, and each leaves the transfer pending.
  run handlerErrorResponseTest = init.then(begin(1)).then(creditFails(req(1, 1))).then(response(ans(1, 1, "handler")))
    .then(ok(s.saved1.pending == Set(1) and s.saved2.balance == 0 and s.sawKinds.contains("handler")))
  run neverRanResponseTest = init.then(begin(1)).then(creditRefused(req(1, 1))).then(response(ans(1, 1, "neverRan")))
    .then(ok(s.saved1.pending == Set(1) and s.saved1.timers == Set(1)))

  // Account 2's node dies before its credit is saved. The money is still pending on account 1.
  run receiverCrashTest = init.then(begin(1)).then(arrive(req(1, 1))).then(crash2).then(response(ans(1, 1, "unknown")))
    .then(ok(s.saved1.pending == Set(1) and s.saved2.balance == 0))
    .then(fire(1)).then(save1).then(arrive(req(1, 1))).then(ok(s.held2[0].kind == "credit")).then(save2)
    .then(response(ans(1, 1, "reply"))).then(save1).then(ok(finished(1) and s.credits.get(1) == 1))

  // Account 1's node dies with the reply on its way. The saved timer picks the transfer up.
  run requesterCrashTest = init.then(begin(1)).then(arrive(req(1, 1))).then(save2).then(crash1)
    .then(ok(s.answers == Set() and s.saved1.pending == Set(1) and s.saved1.timers == Set(1)))
    .then(fire(1)).then(save1).then(arrive(req(1, 2))).then(save2).then(response(ans(1, 2, "reply"))).then(save1)
    .then(ok(finished(1) and s.credits.get(1) == 1))

  // A request still on its way when its requester dies runs anyway, and nobody hears the answer.
  run answerToADeadRunGoesNowhereTest = init.then(begin(1)).then(crash1).then(arrive(req(1, 1))).then(save2)
    .then(ok(s.answers == Set() and s.saved2.applied == Set(1) and s.saved1.pending == Set(1) and moneyConserved))

  // A Response follows an actor that moved, because the sending node is still up.
  run responseFollowsAMoveTest = init.then(begin(1)).then(arrive(req(1, 1))).then(save2).then(move1)
    .then(response(ans(1, 1, "reply"))).then(save1)
    .then(ok(finished(1) and s.followed))

  // A move hands off only with everything saved, so it loses nothing.
  run moveNeedsItsWorkSavedTest = init.then(send(1)).then(handleTransfer(1)).then(save1).then(move1)
    .then(ok(s.saved1.pending == Set(1) and s.local1 == s.saved1 and moneyConserved))

  // A lost ownership drops unsaved work, and the client gets the unknown error.
  run fenceDropsUnsavedWorkTest = init.then(send(1)).then(handleTransfer(1)).then(fence1)
    .then(ok(s.saved1.balance == 20 and s.client.get(1) == "unknown" and s.held1.length() == 0 and s.wire == Set()))

  // A Response can run out of budget at a full mailbox. Only a metric sees it, and the timer covers it.
  run lostResponseTimerCoversTest = init.then(begin(1)).then(arrive(req(1, 1))).then(save2).then(responseLost(ans(1, 1, "reply")))
    .then(ok(s.saved1.pending == Set(1) and s.saved1.timers == Set(1)))
    .then(fire(1)).then(save1).then(arrive(req(1, 1))).then(save2).then(response(ans(1, 1, "reply"))).then(save1)
    .then(ok(finished(1)))

  // The node dies before the transfer is saved. No money moved, nothing left, and the client cannot tell.
  run crashBeforeSaveTest = init.then(send(1)).then(handleTransfer(1)).then(crash1)
    .then(ok(s.client.get(1) == "unknown" and s.debits.get(1) == 0 and s.wire == Set() and s.saved1.balance == 20))

  // The client's connection breaks and the handler still saves, so the client's error hides a debit.
  run unknownButSavedTest = init.then(send(1)).then(handleTransfer(1)).then(clientBreak(1)).then(save1)
    .then(ok(s.client.get(1) == "unknown" and s.debits.get(1) == 1 and s.saved1.pending == Set(1)))

  // A refusal proves nothing ran, so the client sends again and the money moves once.
  run clientRetriesNeverRanTest = init.then(send(1)).then(refuse(1)).then(ok(s.client.get(1) == "neverRan"))
    .then(send(1)).then(handleTransfer(1)).then(save1)
    .then(ok(s.debits.get(1) == 1 and s.client.get(1) == "ok" and s.clientRetried))

  // A crash after the Response started clearing leaves the transfer pending.
  run clearLostTest = init.then(begin(1)).then(arrive(req(1, 1))).then(save2).then(response(ans(1, 1, "reply"))).then(crash1)
    .then(ok(s.saved1.pending == Set(1) and s.saved1.timers == Set(1) and s.saved2.applied == Set(1)))
    .then(fire(1)).then(save1).then(arrive(req(1, 2))).then(save2).then(response(ans(1, 2, "reply"))).then(save1)
    .then(ok(finished(1) and s.credits.get(1) == 1))

  // A timer's firings fail until its retries run out. The transfer is left pending with no timer, which is failure A14.
  run strandedTransferTest = init.then(begin(1)).then(breakLost(req(1, 1))).then(fireFails(1)).then(fireFails(1))
    .then(ok(s.stranded == Set(1) and s.saved1.pending == Set(1) and s.saved1.timers == Set() and moneyConserved and pendingHasTimer))

  // Two answers for one transfer. The second finds nothing pending.
  run lateResponseTest = init.then(begin(1)).then(arrive(req(1, 1))).then(save2).then(fire(1)).then(save1).then(arrive(req(1, 1))).then(save2)
    .then(response(ans(1, 1, "reply"))).then(save1)
    .then(ok(finished(1) and s.repeats == 1 and s.answers == Set()))

  // ---- Each removed rule, shown once by hand ----
  run responseBeforeSaveLosesMoneyTest = init_RESPONSE_BEFORE_SAVE.then(begin(1)).then(arrive(req(1, 1))).then(response(ans(1, 1, "reply"))).then(save1).then(crash2)
    .then(ok(not(moneyConserved) and not(clearedMeansApplied)))
  run requestBeforeSaveMakesMoneyTest = init_REQUEST_BEFORE_SAVE.then(send(1)).then(handleTransfer(1)).then(crash1).then(arrive(req(1, 1))).then(save2)
    .then(ok(not(moneyConserved)))
  run errorClearsLosesMoneyTest = init_ERROR_CLEARS.then(begin(1)).then(breakLost(req(1, 1))).then(response(ans(1, 1, "unknown"))).then(save1)
    .then(ok(not(moneyConserved)))
  run noDedupCreditsTwiceTest = init_NO_DEDUP.then(begin(1)).then(arrive(req(1, 1))).then(save2).then(fire(1)).then(save1).then(arrive(req(1, 1))).then(save2)
    .then(ok(not(creditedOnce)))
  run timerInMemoryStrandsTest = init_TIMER_IN_MEMORY.then(begin(1)).then(crash1).then(ok(not(pendingHasTimer)))
  run earlyCancelStrandsTest = init_TIMER_CANCEL_EARLY.then(begin(1)).then(arrive(req(1, 1))).then(save2).then(response(ans(1, 1, "reply"))).then(crash1)
    .then(ok(not(pendingHasTimer)))
  run noRearmStrandsTest = init_NO_REARM.then(begin(1)).then(fire(1)).then(save1).then(ok(not(pendingHasTimer)))
  run clientRetryDebitsTwiceTest = init_CLIENT_RETRIES_UNKNOWN.then(send(1)).then(handleTransfer(1)).then(clientBreak(1)).then(save1).then(send(1)).then(handleTransfer(1)).then(save1)
    .then(ok(not(debitedOnce)))
  run wrongLabelClearsTheOtherTransferTest = init_RESPONSE_WRONG_LABEL.then(begin(1)).then(begin(2)).then(arrive(req(1, 1))).then(save2).then(response(ans(1, 1, "reply"))).then(save1)
    .then(ok(not(clearedMeansApplied) and not(responseNamesItsRequest) and not(moneyConserved)))
  run readingTheBucketCreditsTwiceTest = init_HANDLER_READS_BUCKET.then(begin(1)).then(arrive(req(1, 1))).then(fire(1)).then(save1).then(arrive(req(1, 1))).then(save2).then(save2)
    .then(ok(not(creditedOnce)))
  run laterFileFirstLosesMoneyTest = init_SAVE_LATER_FILE_FIRST.then(send(1)).then(handleTransfer(1)).then(send(2)).then(handleTransfer(2)).then(save1Late).then(save1).then(arrive(req(2, 1))).then(save2)
    .then(ok(not(moneyConserved)))
  // The handler ran and is unsaved, and the system says never-ran anyway. The client sends again and pays twice.
  run neverRanAfterARunDebitsTwiceTest = init_NEVER_RAN_AFTER_RUN.then(send(1)).then(handleTransfer(1)).then(refuse(1))
    .then(send(1)).then(handleTransfer(1)).then(save1).then(save1)
    .then(ok(not(debitedOnce)))
  run moveDroppingUnsavedWorkTest = init_MOVE_DROPS_UNSAVED.then(send(1)).then(handleTransfer(1)).then(move1)
    .then(ok(s.client.get(1) == "waiting" and s.debits.get(1) == 0))
}
