// -*- mode: Bluespec; -*-
/// The log model: clients' commits on the shared kernel, and what they may rely on.
/// See kernel.qnt for the host it runs on and README.md for its sizes and how it is checked.
///
/// quint-held: ../quint/log.qnt as it is. What changes it is in kernel.qnt: the rule G-RECHECK-PAST-3,
/// C-11's fencing bug past epoch 3, which a size that reaches epoch 4 must catch (Q-3).
module log {
  const NODE_NAMES: Set[str]
  const CRASHES: int
  const STEALS: int
  const RULE_REMOVED: str
  /// Client idempotency keys (protocol 2.1, KEYS).
  const KEYS: Set[str]
  /// The moves a client may ask for. A move's name is its fingerprint (protocol 3.2, `fp`).
  const MOVES: Set[str]

  import kernel(
    NODES = NODE_NAMES, MAX_CRASHES = CRASHES, MAX_STEALS = STEALS, MAX_TIME = 0, REMOVED = RULE_REMOVED
  ).* from "./kernel"

  /// StoreReceive (protocol 4.9), noting a late write for the properties below. Protocol 2.2's
  /// words for `after_replacement` are "wrote after that `Snap`": a later `Snap` is stored.
  action store_receive_noting_late_writes: bool = {
    nondet part = wire.oneOf()
    val a_newer_snap_is_stored =
      areas.keys().exists(e => e > part.epoch and starts_with_snap(areas.get(e)))
    store_receive(part, match part.entry {
      | Snap(_) => late_writes
      | Stored(commit) => {
        after_replacement:
          if (a_newer_snap_is_stored) late_writes.after_replacement.union(Set(commit))
          else late_writes.after_replacement,
        after_takeover:
          if (store_epoch > part.epoch) late_writes.after_takeover.union(Set(commit))
          else late_writes.after_takeover,
      }
    })
  }

  /// Request (protocol 4.1) on a holder that is serving. A repeat of a key gets its first
  /// receipt if the fingerprint matches (G-FP) and commits nothing (G-DEDUP). A repeat with
  /// another fingerprint gets a conflict, which no property here reads, so it is not a step.
  /// G-RECHECK holds for a repeat as well: a holder that reloaded after it was replaced can hold
  /// a record no one answered, which a later `Snap` drops.
  action request(n: str, key: str, move: str): bool = {
    val me = nodes.get(n)
    val first_commit = me.view.with_key(key)
    all {
      serving(n),
      if (first_commit.length() > 0 and not(removed("G-DEDUP"))) all {
        removed("G-FP") or first_commit[0].effect == Move(move),
        removed("G-RECHECK-REPEAT") or me.epoch == store_epoch,
        state' = { ...state, answers: answers.union(Set({ asked: Move(move), commit: first_commit[0] })) },
      } else
        stage(n, me, Stored({ epoch: me.epoch, key: key, effect: Move(move) })),
    }
  }

  /// Unload (protocol 4.2): an idle actor leaves memory, and its node stays its holder.
  action unload(n: str): bool = all {
    serving(n),
    state' = { ...state, nodes: nodes.setBy(n, me => { ...me, view: [], loaded: false }) },
  }

  /// Load (protocol 4.2), with G-LOAD and no epoch check: a replaced holder can load a view that
  /// holds another owner's records, and a late write of its own.
  action load(n: str): bool = all {
    nodes.get(n).role == Holder,
    not(nodes.get(n).loaded),
    state' = { ...state, nodes: nodes.setBy(n, me => { ...me, view: restored, loaded: true }) },
  }

  action step: bool = any {
    store_receive_noting_late_writes,
    kernel_step,
    nondet n = NODE_NAMES.oneOf() any {
      unload(n),
      load(n),
      { nondet key = KEYS.oneOf() nondet move = MOVES.oneOf() request(n, key, move) },
    },
  }

  /// SC-1(a): two different nodes that are Recovering or Holder never share an epoch.
  val one_holder_per_actor_and_epoch: bool =
    NODE_NAMES.forall(a => NODE_NAMES.forall(b =>
      (a != b and nodes.get(a).role != Follower and nodes.get(b).role != Follower)
        implies nodes.get(a).epoch != nodes.get(b).epoch))

  /// FENCE's replacement of SC-2 and SC-5(a), first half: every answered record is in every
  /// later restore. `restored` is the restore this state gives, in every state after the answer.
  val an_answered_commit_survives_every_later_restore: bool =
    answers.forall(answer => restored.contains_commit(answer.commit))

  /// FENCE's replacement, second half: no restore that follows a later owner's first `Snap`
  /// holds a record the replaced owner wrote after that `Snap`.
  val a_replaced_holders_unanswered_write_never_becomes_visible: bool =
    late_writes.after_replacement.forall(commit => not(restored.contains_commit(commit)))

  /// SC-3, with WINDOW none: no two positions of the log share a key.
  val one_commit_per_key: bool =
    KEYS.forall(key => restored.with_key(key).length() <= 1)

  /// S-2(a): every receipt names a record with the fingerprint the client asked with.
  val a_repeat_gets_its_first_receipt: bool =
    answers.forall(answer => answer.asked == answer.commit.effect)

  // Witnesses (protocol 6): each is false in a state the check must reach. Each run below names
  // one as its only invariant, so a witness is reached when TLC reports it violated.

  /// Two nodes are Recovering or Holder at once.
  val witness_two_nodes_hold_at_once: bool =
    not(NODE_NAMES.exists(a => NODE_NAMES.exists(b =>
      a != b and nodes.get(a).role != Follower and nodes.get(b).role != Follower)))

  /// A replaced holder's part is stored, and the fence at the reply holds its answer back.
  val witness_the_fence_holds_an_answer_back: bool =
    not(NODE_NAMES.exists(n => {
      val me = nodes.get(n)
      match me.in_flight {
        | Nothing => false
        | Some(part) => me.epoch < store_epoch and part.position < areas.get(part.epoch).length()
      }
    }))

  /// An answered commit is restored by an owner of a later epoch: a takeover after a receipt.
  val witness_an_answer_outlives_a_takeover: bool =
    not(NODE_NAMES.exists(n => {
      val me = nodes.get(n)
      me.role == Holder and me.epoch == store_epoch and
      answers.exists(answer => answer.commit.epoch < me.epoch and me.view.contains_commit(answer.commit))
    }))

  /// A repeat of a committed key reaches a holder that took over.
  val witness_a_repeat_reaches_the_new_holder: bool =
    not(NODE_NAMES.exists(n => {
      val me = nodes.get(n)
      serving(n) and me.epoch == store_epoch and
      me.view.foldl(false, (found, commit) => found or commit.epoch < me.epoch)
    }))

  /// A replaced holder writes after the new owner's `Snap` is stored.
  val witness_a_write_lands_after_replacement: bool =
    late_writes.after_replacement == Set()

  /// Not a property: a write that lands after the takeover but before the new owner's `Snap` is
  /// stored can be restored, as protocol 2.2 and 4.9 say. So "replaced" means a later owner's
  /// `Snap` is stored, and this form, with "replaced" read as "the epoch moved on", is false.
  val a_write_after_the_takeover_never_becomes_visible: bool =
    late_writes.after_takeover.forall(commit => not(restored.contains_commit(commit)))
}
