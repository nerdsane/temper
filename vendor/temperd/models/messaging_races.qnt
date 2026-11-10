// Race scripts for TLC. Each starts from a prepared state and lets only the listed actions run, so
// TLC checks every order of them. Each must finish with no violation under the protocol's rules, and
// report one with the named rule removed. These do not replace the search of messaging.step. They
// show a rule is what stops a particular interleaving.
module messaging_races {
  import messaging.* from "./messaging"

  action done = s' = s

  // Node 1 holds the actor at epoch 1, and the sender has a connection and a route to it.
  pure def held(rule: str): State = { ...initial, mut: rule, owner: 1, epoch: 1, holds: initial.holds.set(1, 1),
    claims: Set((1, 1)), conn: initial.conn.set(1, true), route: 1 }
  // The record names node 1, which has unloaded the actor and has no room.
  pure def fullOwner(rule: str): State = { ...held(rule), holds: initial.holds, room: initial.room.set(1, false) }
  // Message m is on its first attempt on node 1, at this stage.
  pure def waiting(st: State, m: int, hasCaller: bool, x: Attempt): State =
    setAttempt(setSend(st, m, { ...noSend, st: "wait", hasCaller: hasCaller, target: x.node, attempt: 1 }), m, 1, x)
  pure val onWire: Attempt = { ...noAttempt, st: "wire", node: 1 }
  pure val inBox: Attempt = { ...noAttempt, st: "box", node: 1, epoch: 1 }
  pure val giving: Attempt = { ...noAttempt, st: "giving", node: 1, seen: 1 }

  // ---- A break beside a frame that was delivered. It proves nothing, so nothing gets resent. ----
  pure def breakFrameState(rule: str): State = waiting(held(rule), 1, true, onWire)
  action breakFrameInit = s' = breakFrameState("NONE")
  action breakFrameBroken = s' = breakFrameState("RESEND_AFTER_BREAK")
  action breakFrameStep = any { breakConn(1), arrive(1, 1), start(1, 1), dropWire(1, 1), transmit(1), arrive(1, 2), start(1, 2), done }

  // ---- The caller's time limit beside a live attempt. The attempt may still run. ----
  pure def limitState(rule: str): State = waiting(held(rule), 1, true, onWire)
  action limitInit = s' = limitState("NONE")
  action limitBroken = s' = limitState("RESEND_ON_LIMIT")
  action limitStep = any { waitLimit(1), arrive(1, 1), start(1, 1), finish(1, 1), release(1, 1), replyArrive(1, 1), transmit(1), done }

  // ---- A fence during a run. Execution's Unknown proves nothing, and a later owner would run it again. ----
  pure def unknownState(rule: str): State = {
    ...waiting(held(rule), 1, false, { ...inBox, st: "run", started: true }),
    handled: initial.handled.set(1, 1), order: [1] }
  action unknownInit = s' = unknownState("NONE")
  action unknownBroken = s' = unknownState("RESEND_UNKNOWN")
  action unknownStep = any { lapse(1), otherClaim(2), fence(1), unknownArrive(1, 1), transmit(1), arrive(1, 2), refusalArrive(1, 2),
    backoffEnd(1), lookup(1), arrive(1, 3), start(1, 3), done }

  // ---- A fence beside a message about to start. Only a message that has not started gets refused. ----
  pure def fenceState(rule: str): State = waiting(held(rule), 1, true, inBox)
  action fenceInit = s' = fenceState("NONE")
  action fenceBroken = s' = fenceState("REFUSE_AFTER_START")
  action fenceStep = any { start(1, 1), finish(1, 1), lapse(1), otherClaim(2), fence(1), refusalArrive(1, 1), unknownArrive(1, 1), done }

  // ---- Two messages at once. Each reply finds its own message. ----
  pure def twoState(rule: str): State = waiting(waiting(held(rule), 1, true, onWire), 2, true, onWire)
  action twoInit = s' = twoState("NONE")
  action twoBroken = s' = twoState("REUSE_ID")
  action twoStep = any { arrive(1, 1), arrive(2, 1), start(1, 1), start(2, 1), finish(1, 1), finish(2, 1),
    release(1, 1), release(2, 1), replyArrive(1, 1), replyArrive(2, 1), done }

  // ---- A break with a waiter on it. A wait on a dead connection has nothing to end it. ----
  pure def lifelineState(rule: str): State = waiting(held(rule), 1, true, onWire)
  action lifelineInit = s' = lifelineState("NONE")
  action lifelineBroken = s' = lifelineState("NO_END_ON_BREAK")
  action lifelineStep = any { breakConn(1), arrive(1, 1), start(1, 1), finish(1, 1), release(1, 1), replyArrive(1, 1), done }

  // ---- An actor that keeps moving. Three refusals end the send. ----
  pure def movingState(rule: str): State = setSend(held(rule), 1, { ...noSend, st: "open", target: 1 })
  action movingInit = s' = movingState("NONE")
  action movingBroken = s' = movingState("NO_REFUSAL_LIMIT")
  action movingStep = any { crash(1), crash(2), otherClaim(1), otherClaim(2), restart(1), restart(2), transmit(1),
    arrive(1, 1), arrive(1, 2), arrive(1, 3), arrive(1, 4),
    refusalArrive(1, 1), refusalArrive(1, 2), refusalArrive(1, 3), refusalArrive(1, 4), done }

  // ---- A message for an actor another live node owns. A node takes only what it may run. ----
  pure def anywhereState(rule: str): State = { ...waiting(held(rule), 1, true, { ...onWire, node: 2 }), conn: initial.conn.set(2, true) }
  action anywhereInit = s' = anywhereState("NONE")
  action anywhereBroken = s' = anywhereState("ACCEPT_ANYWHERE")
  action anywhereStep = any { arrive(1, 1), start(1, 1), refusalArrive(1, 1), transmit(1), arrive(1, 2), start(1, 2), done }

  // ---- A stale route with nothing moving. A refusal replaces the route, so a second cannot follow. ----
  pure def staleRouteState(rule: str): State = setSend({ ...held(rule), conn: initial.conn.set(2, true), route: 2 }, 1, { ...noSend, st: "open", target: 2 })
  action staleRouteInit = s' = staleRouteState("NONE")
  action staleRouteBroken = s' = staleRouteState("KEEP_ROUTE")
  action staleRouteStep = any { transmit(1), arrive(1, 1), refusalArrive(1, 1), arrive(1, 2), refusalArrive(1, 2), start(1, 2), done }

  // ---- A full node the record still names. It gives up the record, so nobody sends the message back. ----
  pure def bounceState(rule: str): State = waiting(fullOwner(rule), 1, true, onWire)
  action bounceInit = s' = bounceState("NONE")
  action bounceBroken = s' = bounceState("KEEP_RECORD_WHEN_FULL")
  action bounceStep = any { arrive(1, 1), giveUp(1, 1), refusalArrive(1, 1), transmit(1), arrive(1, 2), refusalArrive(1, 2), start(1, 2), done }

  // ---- A refusal that has to wait, on a send with a caller. It ends at once. ----
  pure def callerState(rule: str): State = waiting(held(rule), 1, true, inBox)
  action callerInit = s' = callerState("NONE")
  action callerBroken = s' = callerState("RETRY_WITH_CALLER")
  action callerStep = any { lapse(1), otherClaim(2), fence(1), refusalArrive(1, 1), backoffEnd(1), lookup(1), transmit(1), done }

  // ---- A partition under a send with no waiter. It stops at its budget. ----
  pure def budgetState(rule: str): State = setSend({ ...held(rule), conn: initial.conn, route: 0 }, 1, { ...noSend, st: "resolve", hasCaller: false })
  action budgetInit = s' = budgetState("NONE")
  action budgetBroken = s' = budgetState("NO_BUDGET")
  action budgetStep = any { lookup(1), openFail(1), backoffEnd(1), done }

  // ---- A full mailbox on a handler's message, beside room opening up. It ends with no budget from the helper. ----
  pure def fullState(rule: str): State = waiting(held(rule), 1, false, onWire)
  action fullInit = s' = fullState("NONE")
  action fullBroken = s' = fullState("FULL_WAITS_WITHOUT_BUDGET")
  action fullStep = any { arriveFull(1, 1), arrive(1, 1), start(1, 1), refusalArrive(1, 1), backoffEnd(1), transmit(1), arrive(1, 2), done }

  // ---- A full mailbox on the helper's send, beside a fence. It waits while the budget lasts. ----
  pure def helperState(rule: str): State = {
    val st = waiting(held(rule), 1, true, onWire)
    setSend(st, 1, { ...st.sends.get(1), helper: true }) }
  action helperInit = s' = helperState("NONE")
  action helperBroken = s' = helperState("FULL_ENDS_HELPER")
  action helperStep = any { arriveFull(1, 1), arrive(1, 1), lapse(1), otherClaim(2), fence(1), refusalArrive(1, 1), backoffEnd(1), budgetEnd(1), lookup(1), transmit(1), arrive(1, 2), refusalArrive(1, 2), done }

  // ---- A failed load on the helper's send. More time would only fail it again. ----
  pure def hookState(rule: str): State = {
    val st = waiting({ ...held(rule), owner: 0, epoch: 0, holds: initial.holds, claims: Set() }, 1, true, onWire)
    setSend(st, 1, { ...st.sends.get(1), helper: true }) }
  action hookInit = s' = hookState("NONE")
  action hookBroken = s' = hookState("HOOK_WAITS")
  action hookStep = any { arriveHook(1, 1), refusalArrive(1, 1), backoffEnd(1), transmit(1), arriveHook(1, 2), refusalArrive(1, 2), done }

  // ---- The give-up's write beside the node's own new claim. The write is conditional. ----
  pure def ownClaimState(rule: str): State = waiting(fullOwner(rule), 1, true, giving)
  action ownClaimInit = s' = ownClaimState("NONE")
  action ownClaimBroken = s' = ownClaimState("GIVE_UP_BLIND")
  action ownClaimStep = any { setRoom(1), otherClaim(1), giveUp(1, 1), arrive(1, 1), start(1, 1), done }

  // ---- A give-up followed by a claim. Only a claim raises the epoch. ----
  pure def epochState(rule: str): State = waiting(fullOwner(rule), 1, true, giving)
  action epochInit = s' = epochState("NONE")
  action epochBroken = s' = epochState("GIVE_UP_RAISES_EPOCH")
  action epochStep = any { giveUp(1, 1), refusalArrive(1, 1), transmit(1), arrive(1, 2), start(1, 2), done }

  // ---- A process replaced with its port open, beside a message waiting on it. The lookup replaces the connection, and the waiter ends. ----
  pure def addressState(rule: str): State = {
    val st = waiting(held(rule), 2, true, onWire)
    setSend(st, 1, { ...noSend, st: "open", hasCaller: false, target: 1 }) }
  action addressInit = s' = addressState("NONE")
  action addressBroken = s' = addressState("KEEP_OLD_CONNECTION")
  action addressStep = any { replaceProcess(1), transmit(1), refusalArrive(1, 1), backoffEnd(1), lookup(1), arrive(1, 2), start(1, 2),
    arrive(2, 1), start(2, 1), finish(2, 1), release(2, 1), replyArrive(2, 1), done }
}
