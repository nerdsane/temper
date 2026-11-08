// Race script for firing. It runs a fixed opening, then lets a failure, the next firing, the retry
// run and a crash interleave in every order, so TLC finishes. This is NOT an exhaustive check of
// timer_firing.step.
module timer_firing_races {
  import timer_firing.* from "./timer_firing"
  var pc: int

  action raceInit = all { init, pc' = 0 }
  action retryNotFirstInit = all { init_RETRY_NOT_FIRST, pc' = 0 }

  // A timer with one retry is stored, comes due and starts. Afterwards any order can happen.
  action failureAndNextFiringStep = any {
    all { pc == 0, send(1), pc' = 1 },
    all { pc == 1, startMessage, pc' = 2 },
    all { pc == 2, handlerSet(1, 1, 1), pc' = 3 },
    all { pc == 3, succeed, pc' = 4 },
    all { pc == 4, store, pc' = 5 },
    all { pc == 5, learn, pc' = 6 },
    all { pc == 6, tick, pc' = 7 },
    all { pc == 7, startTimer(1), pc' = 8 },
    all { pc == 8, any { failRun, startTimer(1), retryRun(1), crash, learn, tick }, pc' = 8 },
  }
}
