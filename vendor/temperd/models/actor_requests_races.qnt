// Race scripts for a request and its Response. Each runs a fixed opening, then lets the racing steps interleave in
// every order, so TLC finishes. This is NOT an exhaustive check of actor_requests.step.
module actor_requests_races {
  import actor_requests.* from "./actor_requests"
  var pc: int

  action raceInit = all { init, pc' = 0 }
  action requestBeforeSaveInit = all { init_REQUEST_BEFORE_SAVE, pc' = 0 }
  action responseBeforeSaveInit = all { init_RESPONSE_BEFORE_SAVE, pc' = 0 }
  action timerCancelEarlyInit = all { init_TIMER_CANCEL_EARLY, pc' = 0 }
  action saveLaterFirstInit = all { init_SAVE_LATER_FILE_FIRST, pc' = 0 }
  action readsBucketInit = all { init_HANDLER_READS_BUCKET, pc' = 0 }
  action wrongLabelInit = all { init_RESPONSE_WRONG_LABEL, pc' = 0 }
  pure val first = { t: 1, origin: 1 }
  pure val second = { t: 2, origin: 1 }
  pure val reply = { label: 1, origin: 1, kind: "reply" }
  pure val reply2 = { label: 2, origin: 1, kind: "reply" }

  // Transfer has committed on account 1. Its save, a crash and the credit's arrival race.
  action requestAndCrashStep = any {
    all { pc == 0, send(1), pc' = 1 },
    all { pc == 1, handleTransfer(1), pc' = 2 },
    all { pc == 2, any { save1, crash1, arrive(first), arrive({ t: 1, origin: 2 }), save2 }, pc' = 2 },
  }
  // A credit has committed on account 2. Its save, a crash of its node and the Response race.
  action replyAndCrashStep = any {
    all { pc == 0, send(1), pc' = 1 },
    all { pc == 1, handleTransfer(1), pc' = 2 },
    all { pc == 2, save1, pc' = 3 },
    all { pc == 3, arrive(first), pc' = 4 },
    all { pc == 4, any { save2, crash2, response(reply), response({ ...reply, kind: "unknown" }), save1 }, pc' = 4 },
  }
  // A Response has committed, cancelling its timer. Its save and a crash race.
  action cancelAndCrashStep = any {
    all { pc == 0, send(1), pc' = 1 },
    all { pc == 1, handleTransfer(1), pc' = 2 },
    all { pc == 2, save1, pc' = 3 },
    all { pc == 3, arrive(first), pc' = 4 },
    all { pc == 4, save2, pc' = 5 },
    all { pc == 5, any { response(reply), save1, crash1 }, pc' = 5 },
  }
  // Two handlers ran, the second on the first's unsaved changes. Their files, a crash and the second credit race.
  action twoUnsavedHandlersStep = any {
    all { pc == 0, send(1), pc' = 1 },
    all { pc == 1, handleTransfer(1), pc' = 2 },
    all { pc == 2, send(2), pc' = 3 },
    all { pc == 3, handleTransfer(2), pc' = 4 },
    all { pc == 4, any { save1, save1Late, crash1, arrive(first), arrive(second), save2 }, pc' = 4 },
  }
  // A repeat arrives while the first credit has committed and is not saved.
  action repeatBehindUnsavedStep = any {
    all { pc == 0, send(1), pc' = 1 },
    all { pc == 1, handleTransfer(1), pc' = 2 },
    all { pc == 2, save1, pc' = 3 },
    all { pc == 3, arrive(first), pc' = 4 },
    all { pc == 4, fire(1), pc' = 5 },
    all { pc == 5, save1, pc' = 6 },
    all { pc == 6, any { arrive(first), save2, crash2 }, pc' = 6 },
  }
  // Two transfers are pending, and their Responses race in either order.
  action twoResponsesStep = any {
    all { pc == 0, send(1), pc' = 1 },
    all { pc == 1, handleTransfer(1), pc' = 2 },
    all { pc == 2, save1, pc' = 3 },
    all { pc == 3, send(2), pc' = 4 },
    all { pc == 4, handleTransfer(2), pc' = 5 },
    all { pc == 5, save1, pc' = 6 },
    all { pc == 6, arrive(first), pc' = 7 },
    all { pc == 7, save2, pc' = 8 },
    all { pc == 8, any { response(reply), response(reply2), save1, arrive(second), save2 }, pc' = 8 },
  }
}
