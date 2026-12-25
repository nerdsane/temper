// Named runs of firing and of each rule removal.
module timer_firing_scenarios {
  import timer_firing.* from "./timer_firing"

  // A message whose handler sets one timer, committed and stored. The core has learned of it.
  run setAndStore(m, k, d, n) = send(m).then(startMessage).then(handlerSet(k, d, n)).then(succeed).then(store).then(learn)

  // ---- The protocol ----
  run notBeforeItsDeadlineTest = init.then(setAndStore(1, 1, 2, 0)).then(startTimer(1)).fail()
  run firesAtDeadlineTest = init.then(setAndStore(1, 1, 2, 0)).then(tick).then(tick).then(startTimer(1))
    .expect(safety and s.cur.kind == "timer" and s.cur.name == 1)
    .then(succeed).expect(safety and s.saved.rows.get(1).gen == 0 and s.saved.fired == Set(1))
  run firesInDeadlineOrderTest = init.then(send(1)).then(startMessage).then(handlerSet(1, 2, 0)).then(handlerSet(2, 1, 0)).then(succeed).then(learn)
    .then(tick).then(tick).then(startTimer(1)).expect(safety and s.cur.name == 2)
    .then(succeed).then(learn).then(startTimer(1)).expect(safety and s.cur.name == 1)
  run tieBrokenByNameTest = init.then(send(1)).then(startMessage).then(handlerSet(2, 1, 0)).then(handlerSet(1, 1, 0)).then(succeed).then(learn)
    .then(tick).then(startTimer(2)).expect(safety and s.cur.name == 1)
  // F3: a failure spends one retry and waits for the backoff.
  run f3FailureSpendsRetryTest = init.then(setAndStore(1, 1, 1, 1)).then(tick).then(startTimer(1)).then(failRun).then(retryRun(1))
    .expect(safety and s.saved.rows.get(1).retries == 0 and s.saved.rows.get(1).attempt == 1 and s.saved.rows.get(1).deadline == 2)
  run f3RetryFiresAgainTest = f3FailureSpendsRetryTest.then(learn).then(tick).then(startTimer(1))
    .expect(safety and s.cur.attempt == 1).then(succeed).expect(safety and s.saved.fired == Set(1))
  // A give-up keeps the row, due now, so the actor hears of it in a run of its own.
  run f3LastFailureGivesUpTest = init.then(setAndStore(1, 1, 1, 0)).then(tick).then(startTimer(1)).then(failRun).then(retryRun(1))
    .expect(safety and s.saved.rows.get(1).gen == 1 and s.saved.rows.get(1).deadline == 1 and s.saved.gaveUp == Set(1))
  run f3GiveUpRunEndsTheTimerTest = f3LastFailureGivesUpTest.then(startTimer(1)).expect(safety and s.cur.attempt == 0)
    .then(succeed).expect(safety and s.saved.rows.get(1).gen == 0 and s.saved.fired == Set())
  // A failed give-up run spends nothing and waits for the backoff.
  run f3FailedGiveUpWaitsTest = f3LastFailureGivesUpTest.then(startTimer(1)).then(failRun).then(retryRun(1))
    .expect(safety and s.saved.rows.get(1).gen == 1 and s.saved.rows.get(1).retries == 0
      and s.saved.rows.get(1).attempt == 0 and s.saved.rows.get(1).deadline == 2)
  // F4: a crash during the handler fires it again and spends nothing.
  run f4CrashSpendsNoRetryTest = init.then(setAndStore(1, 1, 1, 1)).then(tick).then(startTimer(1)).then(crash)
    .expect(safety and s.saved.rows.get(1).retries == 1)
    .then(startTimer(1)).expect(safety and s.repeats == 1 and s.cur.attempt == 0)
  run f4CrashBeforeStoredRepeatsTest = init.then(setAndStore(1, 1, 1, 0)).then(tick).then(startTimer(1)).then(succeed).then(crash)
    .expect(safety and s.saved.rows.get(1).gen == 1).then(startTimer(1)).expect(safety and s.repeats == 1)
  run storedFiringNeverRepeatsTest = init.then(setAndStore(1, 1, 1, 0)).then(tick).then(startTimer(1)).then(succeed).then(store).then(crash)
    .expect(safety and s.saved.rows.get(1).gen == 0).then(startTimer(1)).fail()
  // G2: changes go with their handler.
  run rolledBackSetDoesNotExistTest = init.then(send(1)).then(startMessage).then(handlerSet(1, 1, 0)).then(failRun)
    .expect(safety and s.saved.rows.get(1).gen == 0)
  run rolledBackCancelKeepsTimerTest = init.then(setAndStore(1, 1, 3, 0)).then(send(2)).then(startMessage).then(handlerCancel(1)).then(failRun)
    .expect(safety and s.saved.rows.get(1).gen == 1)
  run cancelledTimerDoesNotRunTest = init.then(setAndStore(1, 1, 1, 0)).then(send(2)).then(startMessage).then(handlerCancel(1)).then(succeed).then(tick)
    .then(startTimer(1)).fail()
  run replacedTimerUsesNewDeadlineTest = init.then(setAndStore(1, 1, 1, 0)).then(send(2)).then(startMessage).then(handlerSet(1, 3, 0)).then(succeed).then(tick)
    .then(startTimer(1)).fail()
  run timerHandlerCanSetItsOwnNameTest = init.then(setAndStore(1, 1, 1, 0)).then(tick).then(startTimer(1)).then(handlerSet(1, 3, 0)).then(succeed)
    .expect(safety and s.saved.rows.get(1).gen == 2 and s.saved.fired == Set(1))
  // F7: many due timers stay out of the mailbox, which still takes messages.
  run f7BurstLeavesMailboxAloneTest = init.then(send(1)).then(startMessage).then(handlerSet(1, 1, 0)).then(handlerSet(2, 1, 0)).then(handlerSet(3, 1, 0)).then(succeed).then(learn).then(tick)
    .then(send(2)).then(send(3)).expect(safety and s.mailbox.length() == 2)
  run messagesAndTimersTakeTurnsTest = f7BurstLeavesMailboxAloneTest.then(startTimer(1)).then(succeed).then(startTimer(1)).fail()
  run messagesAndTimersTakeTurns2Test = f7BurstLeavesMailboxAloneTest.then(startTimer(1)).then(succeed).then(startMessage).expect(safety).then(succeed).then(startMessage).fail()

  // The retry is a separate run. It goes next, and a crash before it spends nothing.
  run retryGoesBeforeAnythingElseTest = init.then(setAndStore(1, 1, 1, 1)).then(send(2)).then(tick).then(startTimer(1)).then(failRun)
    .then(startMessage).fail()
  run retryBlocksTheNextFiringTest = init.then(setAndStore(1, 1, 1, 1)).then(tick).then(startTimer(1)).then(failRun)
    .then(startTimer(1)).fail()
  run crashBeforeRetryRunSpendsNothingTest = init.then(setAndStore(1, 1, 1, 1)).then(tick).then(startTimer(1)).then(failRun).then(crash)
    .expect(safety and s.saved.rows.get(1).retries == 1 and s.saved.rows.get(1).attempt == 0)
    .then(startTimer(1)).expect(safety and s.cur.attempt == 0)

  // ---- Rule removals ----
  run ctlRetryNotFirstTest = initMut("RETRY_NOT_FIRST").then(setAndStore(1, 1, 1, 1)).then(tick).then(startTimer(1)).then(failRun)
    .then(startTimer(1)).expect(not(retryRunsBeforeNextFiring))
  run ctlFireEarlyTest = initMut("FIRE_EARLY").then(setAndStore(1, 1, 2, 0)).then(startTimer(1)).expect(not(firesOnlyWhenDue))
  run ctlAnyOrderTest = initMut("ANY_ORDER").then(send(1)).then(startMessage).then(handlerSet(1, 2, 0)).then(handlerSet(2, 1, 0)).then(succeed).then(learn)
    .then(tick).then(tick).then(startTimer(1)).expect(not(firesInOrder))
  run ctlStaleRowTest = initMut("STALE_ROW").then(setAndStore(1, 1, 1, 0)).then(send(2)).then(startMessage).then(handlerCancel(1)).then(succeed).then(tick)
    .then(startTimer(1)).expect(not(firesOnlyLiveRows))
  run ctlKeepRowTest = initMut("KEEP_ROW_AFTER_FIRE").then(setAndStore(1, 1, 1, 0)).then(tick).then(startTimer(1)).then(succeed).then(store)
    .then(startTimer(1)).expect(not(storedFiringNotRepeated))
  run ctlDeleteAtStartTest = initMut("DELETE_AT_START").then(setAndStore(1, 1, 1, 0)).then(tick).then(startTimer(1)).then(crash).expect(not(noTimerLost))
  run ctlSpendAtStartTest = initMut("SPEND_AT_START").then(setAndStore(1, 1, 1, 1)).then(tick).then(startTimer(1)).then(crash).expect(not(retriesAccountedFor))
  run ctlNoRetrySpendTest = initMut("NO_RETRY_SPEND").then(setAndStore(1, 1, 1, 1)).then(tick).then(startTimer(1)).then(failRun).then(retryRun(1)).expect(not(retriesAccountedFor))
  run ctlDeleteOnGiveUpTest = initMut("DELETE_ON_GIVE_UP").then(setAndStore(1, 1, 1, 0)).then(tick).then(startTimer(1)).then(failRun).then(retryRun(1))
    .then(store).expect(not(noTimerLost))
  run ctlRetryForeverTest = initMut("RETRY_FOREVER").then(setAndStore(1, 1, 1, 0)).then(tick).then(startTimer(1)).then(failRun).then(retryRun(1)).expect(not(retriesBounded))
  run ctlNoBackoffTest = initMut("NO_BACKOFF").then(setAndStore(1, 1, 1, 1)).then(tick).then(startTimer(1)).then(failRun).then(retryRun(1)).expect(not(retryWaitsForBackoff))
  run ctlKeepFailedWritesTest = initMut("KEEP_FAILED_WRITES").then(setAndStore(1, 1, 1, 1)).then(send(2)).then(startMessage).then(handlerSet(2, 3, 0)).then(failRun).expect(not(failedWritesUndone))
  run ctlEnqueueDueTest = initMut("ENQUEUE_DUE").then(send(1)).then(startMessage).then(handlerSet(1, 1, 0)).then(succeed).then(tick).then(send(2)).then(send(3))
    .then(enqueueDue(1)).expect(not(mailboxHoldsOnlyMessages))
  run ctlTimersFirstTest = initMut("TIMERS_FIRST").then(send(1)).then(startMessage).then(handlerSet(1, 1, 0)).then(handlerSet(2, 1, 0)).then(succeed).then(learn).then(tick)
    .then(send(2)).then(startTimer(1)).then(succeed).then(startTimer(1)).expect(not(messagesNotStarved))
  run ctlMessagesFirstTest = initMut("MESSAGES_FIRST").then(send(1)).then(startMessage).then(handlerSet(1, 1, 0)).then(succeed).then(learn).then(tick)
    .then(send(2)).then(send(3)).then(startMessage).then(succeed).then(startMessage).expect(not(timersNotStarved))
}
