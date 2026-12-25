// Race scripts for TLC. Each starts from a prepared state and lets only the listed
// actions run, so TLC checks every order of them. Each must finish with no violation
// under the protocol's rules, and report one with the named rule removed. These are not
// an exhaustive check of execution.step.
module execution_races {
  import execution.* from "./execution"

  action done = s' = s

  pure val readyActor: Actor = { ...emptyActor, stage: "ready", epoch: 1, instance: true, snapshot: true }
  pure val written: Actor = { ...readyActor, saved: [1, 1], memory: [1, 1], log: 2, produced: [1] }
  pure val stored: Actor = { ...written, shipped: 2, durable: 2 }
  pure val ticket1: Ticket = { msg: 1, ok: true, view: [1, 1], sends: false }
  pure val queued: Msg = { ...emptyMsg, status: "queued", write: true }
  pure val running: Msg = { ...emptyMsg, status: "running", write: true, ran: 1 }
  pure val held1: Msg = { ...emptyMsg, status: "held", write: true, ran: 1, view: [1, 1], ok: true }

  // Actor 1, owned at epoch 1, with these messages.
  pure def setup(rule: str, a: Actor, ms: List[(int, Msg)]): State = {
    ...initial, mut: rule,
    owner: initial.owner.set(1, 1),
    history: initial.history.set(1, a.saved.slice(0, a.durable)),
    actors: initial.actors.set(1, a),
    msgs: ms.foldl(initial.msgs, (acc, p) => acc.set(p._1, p._2)),
  }

  // ---- Fence during an await. A running handler ends with an unknown outcome. ----
  pure def fenceAwaitState(rule: str): State = setup(rule,
    { ...stored, gate: [ticket1], cur: 2, phase: "awaiting", txn: [2], memory: [1, 1, 2] },
    [(1, held1), (2, running)])
  action fenceAwaitInit = s' = fenceAwaitState("NONE")
  action fenceAwaitBroken = s' = fenceAwaitState("REFUSE_RAN_MESSAGE")
  action fenceAwaitStep = any {
    deadline(1), cancelTaken(1), awaitEnd(1), steal(1),
    checkStart(1), checkRead(1), checkResponse(1), leaseStop, done,
  }

  // ---- Ticket added during a check. A check cannot release a commit it started before. ----
  pure def lateTicketState(rule: str): State = setup(rule,
    { ...stored, gate: [ticket1], cur: 2, phase: "returnedOk", txn: [2, 2], memory: [1, 1, 2, 2] },
    [(1, held1), (2, { ...running, status: "running" })])
  action lateTicketInit = s' = lateTicketState("NONE")
  action lateTicketBroken = s' = lateTicketState("JOIN_RUNNING_CHECK")
  action lateTicketStep = any { commit(1), checkStart(1), checkRead(1), steal(1), checkResponse(1), done }

  // ---- Message during closing. It starts the next load, and is neither lost nor run on a closed database. ----
  pure def closingState(rule: str): State = setup(rule, stored,
    [(1, { ...held1, status: "released" })])
  action closingInit = s' = closingState("NONE")
  action closingBroken = s' = closingState("EVICT_WITH_MAILBOX")
  action closingStep = any { accept(2, true, false), closeStart(1), closeFinish(1), beginLoad(1), done }

  // ---- Reload beside leftover work. A reload waits until the leftover work ends. ----
  pure def reloadState(rule: str): State = setup(rule,
    { ...stored, gate: [ticket1], cur: 2, phase: "blocked", txn: [2], memory: [1, 1, 2] },
    [(1, held1), (2, running)])
  action reloadInit = s' = reloadState("NONE")
  action reloadBroken = s' = reloadState("RELOAD_OVER_ZOMBIE")
  action reloadStep = any {
    steal(1), checkStart(1), checkRead(1), checkResponse(1), accept(3, true, false), beginLoad(1),
    claimWon(1), restored(1), built(1), zombieGone(1), startHandler(1), done,
  }

  // ---- Error behind an upload. An error leaves only after the changes it could reveal. ----
  pure def errorState(rule: str): State = setup(rule,
    { ...written, gate: [ticket1], cur: 2, phase: "returnedFail" },
    [(1, held1), (2, { ...running, write: false })])
  action errorInit = s' = errorState("NONE")
  action errorBroken = s' = errorState("ERROR_SKIPS_GATE")
  action errorStep = any {
    rollback(1), captureStart(1), captureDone(1), uploadLand(1),
    checkStart(1), checkRead(1), checkResponse(1), done,
  }

  // ---- Lost claim during a load. Waiting messages get refused, and none is left behind. ----
  pure def lostClaimState(rule: str): State = setup(rule,
    { ...emptyActor, stage: "claiming", mailbox: [1, 2] }, [(1, queued), (2, queued)])
  action lostClaimInit = s' = lostClaimState("NONE")
  action lostClaimBroken = s' = lostClaimState("ROUTE_DROPS_MAILBOX")
  action lostClaimStep = any { claimRouted(1), accept(3, true, false), noRoom(1), shutdown, done }

  // ---- A handler fails with a capture beside it. Nothing it wrote reaches saved state. ----
  pure def failedWriteState(rule: str): State = setup(rule,
    { ...written, shipped: 2, durable: 2, cur: 2, phase: "running", txn: [2], memory: [1, 1, 2] },
    [(1, { ...held1, status: "released" }), (2, running)])
  action failedWriteInit = s' = failedWriteState("NONE")
  action failedWriteBroken = s' = failedWriteState("COMMIT_ON_FAILURE")
  action failedWriteStep = any {
    returnFail(1), rollback(1), rebuilt(1), captureStart(1), captureDone(1), uploadLand(1), done,
  }

  // ---- Commits against captures and checkpoints. The log stays under its limit. ----
  pure def logState(rule: str): State = setup(rule,
    { ...written, gate: [ticket1], mailbox: [2, 3] }, [(1, held1), (2, queued), (3, queued)])
  action logInit = s' = logState("NONE")
  action logBroken = s' = logState("NO_LOG_LIMIT")
  action logStep = any {
    startHandler(1), handlerWrite(1), returnOk(1), commit(1),
    captureStart(1), captureDone(1), checkpoint(1), uploadLand(1), done,
  }

  // ---- An activation hook beside another actor's load. The hook holds no load place. ----
  pure def hookState(rule: str): State = {
    val st = setup(rule, { ...emptyActor, stage: "building", epoch: 1, mailbox: [1] }, [(1, queued), (4, queued)])
    { ...st, actors: st.actors.set(2, { ...emptyActor, stage: "waiting", mailbox: [4] }) }
  }
  action hookInit = s' = hookState("NONE")
  action hookBroken = s' = hookState("HOOK_HOLDS_PLACE")
  action hookStep = any { beginLoad(2), claimWon(2), restored(2), built(1), built(2), buildFailed(1), done }

  // ---- Two wakes beside a message that arrives at any time. A wake's load goes after a message's and leaves it a
  // place. ----
  pure def wakeState(rule: str): State = {
    val st = { ...initial, mut: rule }
    { ...st, actors: st.actors.set(2, { ...emptyActor, stage: "waiting" }).set(3, { ...emptyActor, stage: "waiting" }) }
  }
  action wakeInit = s' = wakeState("NONE")
  action wakeTakesAll = s' = wakeState("WAKES_TAKE_ALL")
  action wakeGoesFirst = s' = wakeState("WAKES_GO_FIRST")
  action wakeStep = {
    nondet a = ACTORS.oneOf()
    any { accept(1, true, false), beginLoad(a), claimWon(a), restored(a), built(a), done }
  }
}
