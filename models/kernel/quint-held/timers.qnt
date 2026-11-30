// -*- mode: Bluespec; -*-
/// The timers model: armings, fires, retries and give-ups on the shared kernel (protocol 4.2).
/// See kernel.qnt for the host it runs on and README.md for its sizes and how it is checked.
///
/// quint-held: ../quint/timers.qnt with what the second plant round found it doesn't read (Q-1,
/// Q-2): every delivery is held to its due time, not only a fire, and at a size with ARM_THIRD a
/// third timer can be live beside the first, so the wake an unload keeps must be the earliest of two.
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
  /// Whether a client may also arm `third`, so that two timers with different due times can be
  /// live at once (Q-2). Off at the default size, which it would make twenty times as large.
  const ARM_THIRD: bool

  import kernel(
    NODES = NODE_NAMES, MAX_CRASHES = CRASHES, MAX_STEALS = STEALS, MAX_TIME = TIME_LIMIT, REMOVED = RULE_REMOVED
  ).* from "./kernel"

  // The app. A client arms `first`, and may then cancel it or replace it with `second`. The
  // handler of `first` works. The handler of `second` always fails, so `second` can only end in
  // a give-up, and one workload shows a fire, a cancel, a replace, the retries and the give-up.
  // With ARM_THIRD, a client may also arm `third`, due after `first`, whose handler works, so two
  // timers with different due times can be live at once (S-WORK-02: "with one arming live it hides
  // a missing due check, and a check of that needs two"), and an unload must keep the earlier one
  // (G-WAKE).
  pure val FIRST = "first"
  pure val SECOND = "second"
  pure val THIRD = "third"
  pure val TIMERS = Set(FIRST, SECOND, THIRD)
  pure def handler_always_fails(timer: str): bool = timer == SECOND
  pure def due_of(timer: str): int = if (timer == FIRST) 1 else 2

  type ClientMove = { key: str, effect: Effect }
  val CLIENT_MOVES: Set[ClientMove] = Set(
    { key: "arm", effect: Arm({ timer: FIRST, due: due_of(FIRST) }) },
    { key: "cancel", effect: Cancel(FIRST) },
    { key: "replace", effect: Replace({ old: FIRST, timer: SECOND, due: due_of(SECOND) }) },
  ).union(if (ARM_THIRD) Set({ key: "arm-third", effect: Arm({ timer: THIRD, due: due_of(THIRD) }) }) else Set())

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
      | FireRetry(retry) =>
        if (removed("RETRY-COUNTED") or not(live.keys().contains(retry.timer))) live
        else live.setBy(retry.timer, each => { ...each, retries: each.retries + 1 })
      | GiveUp(give_up) => live.without(give_up.timer)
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
  /// the give-up named `DropArming` there). A crash before the commit uses up no retry. Each
  /// record of a delivery names the holder's clock when it was made.
  action start_fire(n: str, timer: str): bool = {
    val me = nodes.get(n)
    val live = live_timers(me.view)
    val is_live = live.keys().contains(timer)
    val is_due = is_live and now >= live.get(timer).due
    val retries_left = is_live and live.get(timer).retries < FIRE_RETRIES and not(removed("RETRIES-FIRST"))
    all {
      serving(n),
      removed("G-LIVE") or is_live,
      removed("G-DUE") or not(is_live) or is_due,
      not(removed("GIVE-UP")) or retries_left or not(handler_always_fails(timer)),
      stage(n, me, Stored({
        epoch: me.epoch,
        key: NO_KEY,
        effect:
          if (not(handler_always_fails(timer))) Fire({ timer: timer, at: now })
          else if (retries_left) FireRetry({ timer: timer, at: now })
          else GiveUp({ timer: timer, at: now }),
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

  pure def is_retry_of(commit: Commit, timer: str): bool =
    match commit.effect {
      | FireRetry(retry) => retry.timer == timer
      | _ => false
    }

  pure def is_give_up_of(commit: Commit, timer: str): bool =
    match commit.effect {
      | GiveUp(give_up) => give_up.timer == timer
      | _ => false
    }

  pure def retries_of(log: List[Commit], timer: str): int =
    log.select(commit => is_retry_of(commit, timer)).length()

  pure def gave_up(log: List[Commit], timer: str): bool =
    log.select(commit => is_give_up_of(commit, timer)).length() > 0

  /// Whether a record is a delivery of its timer, a fire, a failed delivery or a give-up, made
  /// before the timer's due time on the holder's clock.
  pure def delivered_early(commit: Commit): bool =
    match commit.effect {
      | Fire(fire) => fire.at < due_of(fire.timer)
      | FireRetry(retry) => retry.at < due_of(retry.timer)
      | GiveUp(give_up) => give_up.at < due_of(give_up.timer)
      | _ => false
    }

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
  /// replaces and the timer it arms are never live together. Each pair is the one a replace
  /// names, since other timers may now be live together.
  val a_replace_leaves_one_timer_live: bool = {
    val live = live_timers(restored).keys()
    CLIENT_MOVES.forall(move => match move.effect {
      | Replace(replace) => not(live.contains(replace.old) and live.contains(replace.timer))
      | _ => true
    })
  }

  /// S-5(a): a fire's record shows the holder's clock at or after the timer's due time.
  val no_fire_before_its_due_time: bool =
    restored.foldl(true, (holds, commit) => holds and match commit.effect {
      | Fire(fire) => fire.at >= due_of(fire.timer)
      | _ => true
    })

  /// S-WORK-02, "never before T on the log holder's clock", and S-WORK-03, "fires once T has
  /// passed or ends in a journaled give-up", for every delivery: no fire, failed delivery or
  /// give-up is made before its timer's due time. It reads the wire, which keeps every part a node
  /// ever sent (3.5), so a delivery counts from the step that made it, whether or not its part
  /// lands, passes the fence or is restored (Q-1).
  val no_delivery_before_its_due_time: bool =
    wire.forall(part => match part.entry {
      | Stored(commit) => not(delivered_early(commit))
      | Snap(_) => true
    })

  /// G-WAKE (S-WORK-03: "every commit records its actor's next due time", so an unloaded actor's
  /// due timers fire): the current holder of an unloaded actor never sleeps past a live timer of
  /// its log that has come due. The due time it kept is at or before now, so its wake can be
  /// taken. With two timers live, a holder that kept any but the earliest sleeps past it (Q-2).
  val no_unloaded_actor_sleeps_past_a_due_timer: bool = {
    val live = live_timers(restored)
    val one_is_due = live.keys().exists(timer => live.get(timer).due <= now)
    NODE_NAMES.forall(n => {
      val me = nodes.get(n)
      (me.role == Holder and not(me.loaded) and me.epoch == store_epoch and one_is_due) implies
        match me.next_due {
          | Some(due) => due <= now
          | Nothing => false
        }
    })
  }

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

  /// A give-up is recorded by a later holder than the one that journaled the retry.
  val witness_a_give_up_follows_a_takeover: bool =
    not(gave_up(restored, SECOND) and
      restored.foldl(false, (found, commit) => found or (is_retry_of(commit, SECOND)
        and restored.select(other => is_give_up_of(other, SECOND) and other.epoch > commit.epoch).length() > 0)))

  /// An unloaded actor's current holder waits on two live timers with different due times, so
  /// the due time it kept is the earlier of two, not the only one (Q-2).
  val witness_an_unloaded_actor_waits_on_two_timers: bool = {
    val live = live_timers(restored)
    not(NODE_NAMES.exists(n => {
      val me = nodes.get(n)
      me.role == Holder and not(me.loaded) and me.epoch == store_epoch and
        live.keys().exists(a => live.keys().exists(b => live.get(a).due < live.get(b).due))
    }))
  }

  /// A failed delivery is journaled with the holder's clock at or after its timer's due time,
  /// so the time on a delivery's record is read with a failing handler too (Q-1).
  val witness_a_failed_delivery_is_journaled_on_time: bool =
    not(restored.foldl(false, (found, commit) => found or match commit.effect {
      | FireRetry(retry) => retry.at >= due_of(retry.timer)
      | _ => false
    }))
}
