// -*- mode: Bluespec; -*-
/// The timers model: armings, fires, retries and give-ups on the shared kernel (protocol 4.2).
/// See kernel.qnt for the host it runs on and README.md for its sizes and how it is checked.
module timers {
  const NODE_NAMES: Set[str]
  const CRASHES: int
  const STEALS: int
  const RULE_REMOVED: str
  /// MAX_TIME (protocol 2.1): the last true time at which a request or a fault may happen. Every
  /// due time is at or before it (5.3). Tick runs one past it, so a timer can still be stuck
  /// when nothing else can happen.
  const TIME_LIMIT: int
  /// FIRE_RETRIES (protocol 2.2, 3.10): the failed deliveries a timer gets before its give-up.
  const FIRE_RETRIES: int
  /// The app's hold (S-EVOLVE-15): it is held from HOLD_FROM until the serve at SERVE_AT, in true
  /// time, and fires none of its timers while held. Equal, as by default, the app is never held.
  const HOLD_FROM: int
  const SERVE_AT: int

  import kernel(
    NODES = NODE_NAMES, MAX_CRASHES = CRASHES, MAX_STEALS = STEALS, MAX_TIME = TIME_LIMIT, REMOVED = RULE_REMOVED
  ).* from "./kernel"

  // The app. A client arms `first`, and may then cancel it or replace it with `second`. The
  // handler of `first` works. The handler of `second` always fails, so `second` can only end in
  // a give-up, and one workload shows a fire, a cancel, a replace, the retries and the give-up.
  pure val FIRST = "first"
  pure val SECOND = "second"
  pure val TIMERS = Set(FIRST, SECOND)
  pure def handler_always_fails(timer: str): bool = timer == SECOND
  pure def due_of(timer: str): int = if (timer == FIRST) 1 else 2

  /// Whether the app is held at this true time.
  pure def held_at(time: int): bool = HOLD_FROM <= time and time < SERVE_AT

  type ClientMove = { key: str, effect: Effect }
  pure val CLIENT_MOVES: Set[ClientMove] = Set(
    { key: "arm", effect: Arm({ timer: FIRST, due: due_of(FIRST) }) },
    { key: "cancel", effect: Cancel(FIRST) },
    { key: "replace", effect: Replace({ old: FIRST, timer: SECOND, due: due_of(SECOND) }) },
  )

  /// A live timer: its due time, and the failed deliveries journaled so far (protocol 3.10).
  type LiveTimer = { due: int, retries: int }

  pure def without(live: str -> LiveTimer, timer: str): str -> LiveTimer =
    live.keys().exclude(Set(timer)).mapBy(each => live.get(each))

  /// The fold's `live` map (protocol 3.2), one commit at a time. An arming's id is here the
  /// timer's name: with WINDOW none a key commits once, so it names one position for good.
  pure def after_commit(live: str -> LiveTimer, commit: Commit): str -> LiveTimer =
    match commit.effect {
      | Arm(arm) => live.put(arm.timer, { due: arm.due, retries: 0 })
      | Cancel(timer) => if (removed("CANCEL-REMOVES")) live else live.without(timer)
      | Replace(replace) =>
        val kept = if (removed("REPLACE-CANCELS")) live else live.without(replace.old)
        kept.put(replace.timer, { due: replace.due, retries: 0 })
      | Fire(fire) => live.without(fire.timer)
      | FireRetry(timer) =>
        if (removed("RETRY-COUNTED") or not(live.keys().contains(timer))) live
        else live.setBy(timer, each => { ...each, retries: each.retries + 1 })
      | GiveUp(timer) => live.without(timer)
      | Move(_) => live
    }

  pure def live_timers(log: List[Commit]): str -> LiveTimer =
    log.foldl(Map(), (live, commit) => after_commit(live, commit))

  /// `allowed` (protocol 3.2), for client moves.
  pure def allowed(live: str -> LiveTimer, effect: Effect): bool =
    match effect {
      | Cancel(timer) => live.keys().contains(timer)
      | Replace(replace) => live.keys().contains(replace.old)
      | _ => true
    }

  pure def earliest_due(live: str -> LiveTimer): Option[int] =
    live.keys().fold(Nothing, (earliest, timer) => match earliest {
      | Nothing => Some(live.get(timer).due)
      | Some(due) => if (live.get(timer).due < due) Some(live.get(timer).due) else earliest
    })

  /// Request (protocol 4.1) with Load folded in (4.2: a request loads an unloaded actor). A
  /// client retries until its move commits; a repeat of a committed key changes nothing, and a
  /// move its rule refuses commits nothing (3.2), so neither is a step.
  action request(n: str, move: ClientMove): bool = {
    val me = nodes.get(n)
    val memory = if (me.loaded) me else { ...me, view: restored, loaded: true, next_due: Nothing }
    all {
      now <= MAX_TIME,
      me.role == Holder,
      me.in_flight == Nothing,
      memory.view.with_key(move.key).length() == 0,
      allowed(live_timers(memory.view), move.effect),
      stage(n, memory, Stored({ epoch: me.epoch, key: move.key, effect: move.effect })),
    }
  }

  /// StartFire (protocol 4.2) for a timer that is live (G-LIVE) and due (G-DUE). A failing
  /// handler rolls back and journals a retry, then a give-up (FIRE_FAILS, protocol 3.10, with
  /// the give-up named `DropArming` there). A crash before the commit uses up no retry. While the
  /// app is held nothing fires, and the arming stays live (HOLD-WAITS, S-EVOLVE-15), so the first
  /// fire once it is served is the arming's one fire.
  action start_fire(n: str, timer: str): bool = {
    val me = nodes.get(n)
    val live = live_timers(me.view)
    val is_live = live.keys().contains(timer)
    val is_due = is_live and now >= live.get(timer).due
    val retries_left = is_live and live.get(timer).retries < FIRE_RETRIES and not(removed("RETRIES-FIRST"))
    all {
      serving(n),
      removed("HOLD-WAITS") or not(held_at(now)),
      removed("G-LIVE") or is_live,
      removed("G-DUE") or not(is_live) or is_due,
      not(removed("GIVE-UP")) or retries_left or not(handler_always_fails(timer)),
      stage(n, me, Stored({
        epoch: me.epoch,
        key: NO_KEY,
        effect:
          if (not(handler_always_fails(timer))) Fire({ timer: timer, at: now })
          else if (retries_left) FireRetry(timer)
          else GiveUp(timer),
      })),
    }
  }

  /// Unload (protocol 4.2): an idle actor leaves memory, and its holder keeps its next due time
  /// (G-WAKE, WAKE_INDEX = NextDueInCommit). An actor with no live timer has nothing to wake for,
  /// and one with a timer already due would load straight back, so neither unloads: no timer's
  /// run is lost, and no cycle of unloads and loads hides a stuck timer from the quiet check.
  action unload(n: str): bool = {
    val me = nodes.get(n)
    val live = live_timers(me.view)
    all {
      serving(n),
      live != Map(),
      live.keys().forall(timer => live.get(timer).due > now),
      state' = { ...state, nodes: nodes.set(n, {
        ...me,
        view: [],
        loaded: false,
        next_due: if (removed("G-WAKE")) Nothing else earliest_due(live),
      }) },
    }
  }

  /// Load (protocol 4.2) once the kept due time has come. G-LOAD: the view comes from the store.
  action wake_for_due_timer(n: str): bool = {
    val me = nodes.get(n)
    all {
      me.role == Holder,
      not(me.loaded),
      match me.next_due {
        | Some(due) => now >= due
        | Nothing => false
      },
      state' = { ...state, nodes: nodes.set(n, { ...me, view: restored, loaded: true, next_due: Nothing }) },
    }
  }

  /// Tick (protocol 4.1), one past MAX_TIME: no clock wait outlasts it here (2.1).
  action tick: bool = all {
    now <= MAX_TIME,
    state' = { ...state, now: now + 1 },
  }

  /// The only step of a quiet state that is allowed to be quiet: L-3 as quiescence (protocol
  /// 5.3). Any other state with no enabled step is a deadlock, which TLC reports: a live timer
  /// has come due, and nothing is left that can fire it or record its give-up.
  action nothing_left_to_do: bool = all {
    now > MAX_TIME,
    live_timers(restored) == Map(),
    state' = state,
  }

  /// StoreReceive (protocol 4.9), of any part on the wire. Only the log model notes late writes.
  action a_part_lands: bool = {
    nondet part = wire.oneOf()
    store_receive(part, late_writes)
  }

  action step: bool = any {
    a_part_lands,
    kernel_step,
    tick,
    nothing_left_to_do,
    nondet n = NODE_NAMES.oneOf() any {
      unload(n),
      wake_for_due_timer(n),
      { nondet move = CLIENT_MOVES.oneOf() request(n, move) },
      { nondet timer = TIMERS.oneOf() start_fire(n, timer) },
    },
  }

  pure def fired(commit: Commit, timer: str): bool =
    match commit.effect {
      | Fire(fire) => fire.timer == timer
      | _ => false
    }

  /// Whether this commit is a client's cancel or replace of the timer.
  pure def stopped_by_client(commit: Commit, timer: str): bool =
    match commit.effect {
      | Cancel(cancelled) => cancelled == timer
      | Replace(replace) => replace.old == timer
      | _ => false
    }

  pure def retries_of(log: List[Commit], timer: str): int =
    log.select(commit => commit.effect == FireRetry(timer)).length()

  pure def gave_up(log: List[Commit], timer: str): bool =
    log.select(commit => commit.effect == GiveUp(timer)).length() > 0

  /// SC-4: every `Fire` found its timer live at the position it fills, so no timer fires twice.
  pure def every_fire_found_its_timer_live(log: List[Commit]): bool =
    log.foldl({ live: Map(), holds: true }, (so_far, commit) => {
      live: after_commit(so_far.live, commit),
      holds: so_far.holds and match commit.effect {
        | Fire(fire) => so_far.live.keys().contains(fire.timer)
        | _ => true
      },
    }).holds

  /// SC-4 and TIMER_FIRE = AtMostOncePerArming: a timer has one fire in any restore, and at
  /// most one fire ever passes the fence at the reply, so its follow-ons leave once.
  val a_fire_applies_once: bool = all {
    every_fire_found_its_timer_live(restored),
    TIMERS.forall(timer => answers.filter(answer => fired(answer.commit, timer)).size() <= 1),
  }

  /// SC-4's second half: a timer that a commit cancelled or replaced never fires.
  val a_cancelled_or_replaced_timer_never_fires: bool =
    TIMERS.forall(timer =>
      restored.select(commit => stopped_by_client(commit, timer)).length() == 0
        or restored.select(commit => fired(commit, timer)).length() == 0)

  /// A replace is one commit (protocol 3.1: a Cancel and an Arm in one move), so the timer it
  /// replaces and the timer it arms are never live together.
  val a_replace_leaves_one_timer_live: bool = {
    val live = live_timers(restored).keys()
    not(live.contains(FIRST) and live.contains(SECOND))
  }

  /// S-5(a): a fire's record shows the holder's clock at or after the timer's due time.
  val no_fire_before_its_due_time: bool =
    restored.foldl(true, (holds, commit) => holds and match commit.effect {
      | Fire(fire) => fire.at >= due_of(fire.timer)
      | _ => true
    })

  /// S-EVOLVE-15: no fire is recorded at a time its app was held. With the serve, each arming that
  /// came due while held fires once (`a_fire_applies_once`, and the fair schedule's ending).
  val no_fire_while_held: bool =
    restored.foldl(true, (holds, commit) => holds and match commit.effect {
      | Fire(fire) => not(held_at(fire.at))
      | _ => true
    })

  /// FIRE_FAILS' promise (protocol 2.2): a timer has at most FIRE_RETRIES retries, and a
  /// give-up in the log comes only once they are spent. L-3's third ending, the give-up itself,
  /// is the quiet check of `nothing_left_to_do`: the timer's ending is in the log, or TLC stops.
  val a_give_up_is_recorded_after_every_retry: bool =
    TIMERS.forall(timer =>
      retries_of(restored, timer) <= FIRE_RETRIES
        and (not(gave_up(restored, timer)) or retries_of(restored, timer) == FIRE_RETRIES))

  /// L-3 with its fairness: under weak fairness of `step` alone, every run ends with no timer
  /// live. So no cycle of steps can keep a due timer waiting, which the quiet check cannot see.
  temporal every_timer_ends_under_a_fair_schedule =
    weakFair(step, state).implies(eventually(now > MAX_TIME and live_timers(restored) == Map()))

  // Witnesses (protocol 6): each is false in a state the check must reach. Each run below names
  // one as its only invariant, so a witness is reached when TLC reports it violated.

  /// An unloaded actor's holder has a timer due, and only the kept due time can wake it.
  val witness_an_unloaded_actor_has_a_due_timer: bool =
    not(NODE_NAMES.exists(n => {
      val me = nodes.get(n)
      me.role == Holder and not(me.loaded) and match me.next_due {
        | Some(due) => now >= due
        | Nothing => false
      }
    }))

  /// A fire is in flight when its holder is replaced.
  val witness_a_fire_is_in_flight_when_its_holder_is_replaced: bool =
    not(NODE_NAMES.exists(n => {
      val me = nodes.get(n)
      me.epoch < store_epoch and match me.in_flight {
        | Nothing => false
        | Some(part) => match part.entry {
          | Stored(commit) => fired(commit, FIRST)
          | Snap(_) => false
        }
      }
    }))

  /// A replaced holder's fire is stored, the new holder fires too, and only one is visible.
  val witness_a_second_fire_is_written_and_stays_hidden: bool =
    not(areas.keys().exists(old_epoch =>
      commits_of(areas.get(old_epoch)).select(commit => fired(commit, FIRST)).length() > 0
        and restored.select(commit => fired(commit, FIRST) and commit.epoch > old_epoch).length() > 0))

  /// A cancel commits, and the timer it stopped had come due.
  val witness_a_cancel_stops_a_due_timer: bool =
    not(now >= due_of(FIRST) and restored.select(commit => commit.effect == Cancel(FIRST)).length() > 0)

  /// A replace commits while its old timer has a fire on the wire.
  val witness_a_replace_races_a_fire: bool =
    not(restored.select(commit => stopped_by_client(commit, FIRST)).length() > 0 and
      wire.exists(part => match part.entry {
        | Stored(commit) => fired(commit, FIRST)
        | Snap(_) => false
      }))

  /// A timer that came due while its app was held fires once the app is served.
  val witness_a_timer_due_while_held_fires_once_served: bool =
    not(restored.select(commit => match commit.effect {
      | Fire(fire) => held_at(due_of(fire.timer)) and fire.at >= SERVE_AT
      | _ => false
    }).length() > 0)

  /// A give-up is recorded by a later holder than the one that journaled the retry.
  val witness_a_give_up_follows_a_takeover: bool =
    not(gave_up(restored, SECOND) and
      restored.foldl(false, (found, commit) => found or (commit.effect == FireRetry(SECOND)
        and restored.select(other => other.effect == GiveUp(SECOND) and other.epoch > commit.epoch).length() > 0)))
}
