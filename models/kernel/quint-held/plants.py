#!/usr/bin/env -S python3 -I
"""The second plant round's plants on the Quint models (../stateright/plant-round-2/plants/quint.py), each aimed at this
folder's modules, run by that file's own runner (`run_plants`), which plants.py's harness loads, as the round's
quint_plants.py hands it the round's. Each plant is an edit to a scratch copy of a module compiled from this folder's Quint text
and checked in under tla/, or, for a `qnt-` plant, an edit to the text compiled where the pinned Quint and Apalache are. So no
file here changes. RESULTS.md says what each found. On a workspace, never on the laptop:

    python3 -I models/kernel/quint-held/plants.py [plant name ...]
    python3 -I models/kernel/quint-held/plants.py --list

PLANT_HARNESS names another copy of the round's harness; PLANT_STATE where scratch copies and output go.

A plant's text is the round's where this folder's module has it. Quint numbers each name it compiles, and the text here changed,
so most names carry other numbers here: those plants make the same edit with this module's numbers (`timer_531` where the round
had `timer_496`, the same parameter of `start_fire`). Where the text itself changed, a plant makes the round's change to the new
text, and its `aims` says so: a give-up is now a record with a time, and the reply's fence has a rule past epoch 3 beside it.
The round's two `+probe` rows aren't here: their probe is this folder's `no_delivery_before_its_due_time`, so the plain plant
reads it.
"""
import importlib.util
import os
import re
import socket
import sys
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
_where = os.environ.get("PLANT_HARNESS", str(HERE.parent / "stateright" / "plant-round-2" / "plants.py"))
_spec = importlib.util.spec_from_file_location("plant_round_2_harness", _where)
harness = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(harness)
# The round's plants/quint.py, for its runner. Its PLANTS aim at ../quint; this folder's are below.
runner = harness.load("quint")
runner.QUINT = HERE
runner.TLA = HERE / "tla"
# As check.py has them, with each model's witnesses: this folder's timers model has two properties and two witnesses more.
runner.MODELS = {
    "log": (
        False,
        ['NODE_NAMES={"n1","n2"}', "CRASHES=1", "STEALS=1", 'KEYS={"k1","k2"}', 'MOVES={"a","b"}'],
        "one_holder_per_actor_and_epoch an_answered_commit_survives_every_later_restore"
        " a_replaced_holders_unanswered_write_never_becomes_visible one_commit_per_key a_repeat_gets_its_first_receipt",
        "witness_two_nodes_hold_at_once witness_the_fence_holds_an_answer_back witness_a_write_lands_after_replacement"
        " witness_a_repeat_reaches_the_new_holder witness_an_answer_outlives_a_takeover",
    ),
    "timers": (
        True,
        ['NODE_NAMES={"n1","n2"}', "CRASHES=1", "STEALS=1", "TIME_LIMIT=2", "FIRE_RETRIES=1", "ARM_THIRD=FALSE"],
        "a_fire_applies_once a_cancelled_or_replaced_timer_never_fires a_replace_leaves_one_timer_live"
        " no_fire_before_its_due_time a_give_up_is_recorded_after_every_retry"
        " no_delivery_before_its_due_time no_unloaded_actor_sleeps_past_a_due_timer",
        "witness_an_unloaded_actor_has_a_due_timer witness_a_fire_is_in_flight_when_its_holder_is_replaced"
        " witness_a_cancel_stops_a_due_timer witness_a_replace_races_a_fire witness_a_second_fire_is_written_and_stays_hidden"
        " witness_a_give_up_follows_a_takeover witness_a_failed_delivery_is_journaled_on_time",
    ),
}
# Two timers with different due times are live together only with ARM_THIRD; a plant at such a size reaches for that witness too.
TWO_TIMERS = "ARM_THIRD=TRUE STEALS=0"
TWO_TIMERS_WITNESS = "witness_an_unloaded_actor_waits_on_two_timers"
plant = runner.plant

L = "log.tla"
T = "timers.tla"
# The fence at the reply, G-RECHECK, as compiled here: G-RECHECK-PAST-3 sits beside it, so the text is indented one more.
RECHECK = '(log_kernel_removed("G-RECHECK")\n              \\/ (log_kernel_me)["epoch"] = log_kernel_store_epoch)'
DUE = '((timers_kernel_removed("G-DUE") \\/ ~is_live) \\/ is_due)'
WAKE = '[ (me) EXCEPT !["view"] = timers_kernel_restored ] EXCEPT\n                        !["loaded"] = TRUE\n                    ] EXCEPT\n                      !["next_due"] = timers_kernel_Nothing\n                  ]\n            ]\n      ]'
STAGE_FIRE = "    /\\ timers_kernel_stage(n_531, (me), (timers_kernel_Stored([epoch |->"
# The round's give-up kept only in memory, with this folder's give-up record, which names the holder's clock.
GIVE_UP_IN_MEMORY = (
    '    /\\ IF handler_always_fails(timer_531) /\\ ~retries_left\n'
    '       THEN timers_kernel_state\' := [timers_kernel_state EXCEPT !["nodes"] = [(timers_kernel_nodes) EXCEPT ![n_531] ='
    ' [(me) EXCEPT !["view"] = Append((me)["view"], [epoch |-> (me)["epoch"], key |-> timers_kernel_NO_KEY,'
    ' effect |-> timers_kernel_GiveUp([timer |-> timer_531, at |-> timers_kernel_now])])]]]\n'
)

PLANTS = [
    plant("control-log", "log", [], "no plant: the log model at its default size, as check.py runs it"),
    plant("control-log-bounds-lifted", 'log MOVES={"a","b","c"} WORKERS=4', [], "lift a bound: a third fingerprint, no plant"),
    plant("control-timers", "timers PROPERTY=every_timer_ends_under_a_fair_schedule", [],
          "no plant: the timers model at its default size, with its temporal property"),
    plant("control-timers-bounds-lifted", "timers FIRE_RETRIES=2 TIME_LIMIT=3 WORKERS=4", [],
          "lift a bound: two retries, time to 3, no plant"),
    plant("control-timers-two-timers", f"timers {TWO_TIMERS} PROPERTY=every_timer_ends_under_a_fair_schedule", [],
          "no plant: two timers live at once, with no steal, as results.txt's row (Q-2)"),
    # The log model.
    plant("reply-fence-gone-past-epoch-3", "log",
          [(L, RECHECK, RECHECK[:-1] + ' \\/ (log_kernel_me)["epoch"] >= 3)')],
          "C-11's planted variant: the fence at the reply is gone for a holder at epoch 3 or later (S-CLUSTER-05); the round's"
          " edit, on the G-RECHECK test as compiled here"),
    plant("reply-fence-gone-past-epoch-3-two-steals", "log STEALS=2",
          [(L, RECHECK, RECHECK[:-1] + ' \\/ (log_kernel_me)["epoch"] >= 3)')],
          "the same, at a size that reaches epoch 4"),
    plant("recheck-passes-until-the-new-owners-snap-is-stored", "log",
          [(L, RECHECK, RECHECK[:-1] + ' \\/ ~(\\E e \\in DOMAIN log_kernel_areas: e > (log_kernel_me)["epoch"] /\\ log_kernel_starts_with_snap(log_kernel_areas[e])))')],
          "guard weakened: a replaced holder's reply passes until the new owner's Snap is stored, the 'replaced' of 2.2 read into the fence (S-CLUSTER-05, S-LOG-02)"),
    plant("dedup-reads-only-its-own-epochs-commits", "log",
          [(L, 'first_commit == log_kernel_with_key((me)["view"], key_173)',
            'first_commit == SelectSeq(log_kernel_with_key((me)["view"], key_173), LAMBDA c: c["epoch"] = (me)["epoch"])')],
          "guard weakened: a repeat is looked up only among the holder's own epoch's commits, a dedup index rebuilt at each takeover (S-COMMIT-03)"),
    plant("a-repeat-with-another-fingerprint-commits-anew", "log",
          [(L, '(IF Len((first_commit)) > 0 /\\ ~(log_kernel_removed("G-DEDUP"))',
            '(IF Len((first_commit)) > 0 /\\ ~(log_kernel_removed("G-DEDUP")) /\\ (first_commit)[(0 + 1)]["effect"] = log_kernel_Move(move_173)')],
          "guard weakened: the same key with another fingerprint is taken as a new write, not a conflict (S-COMMIT-03)"),
    plant("load-reads-only-its-own-epochs-area", "log",
          [(L, '[ me_227 EXCEPT !["view"] = log_kernel_restored ]',
            '[ me_227 EXCEPT !["view"] = log_kernel_commits_of(log_kernel_areas[me_227["epoch"]]) ]')],
          "guard weakened: a load after an unload reads its own epoch's writes, not the restore with its Snap (G-LOAD's sibling at Load, S-LOG-06)"),
    plant("crash-restarts-under-its-old-epoch", "log",
          [(L, '![log_kernel_n_1363] = log_kernel_NEW_NODE',
            '![log_kernel_n_1363] = [[log_kernel_NEW_NODE EXCEPT !["role"] = log_kernel_Recovering] EXCEPT !["epoch"] = (log_kernel_nodes)[log_kernel_n_1363]["epoch"]]')],
          "step taken out: a restarted node recovers under the epoch it held, with no new Acquire (S-CLUSTER-05, G-BUMP's sibling at a restart)"),
    plant("late-write-lands-in-the-current-area", "log",
          [(L, 'log_kernel_area == (log_kernel_areas)[log_kernel_part_1200["epoch"]]',
            'log_kernel_area == (log_kernel_areas)[IF VariantTag(log_kernel_part_1200["entry"]) = "Snap" THEN log_kernel_part_1200["epoch"] ELSE log_kernel_store_epoch]'),
           (L, '![log_kernel_part_1200["epoch"]] =',
            '![IF VariantTag(log_kernel_part_1200["entry"]) = "Snap" THEN log_kernel_part_1200["epoch"] ELSE log_kernel_store_epoch] =')],
          "reorder of where a part lands: a write lands in the current epoch's area, not its own (4.9; round 1 planted this in the Stateright log model)"),
    # The timers model.
    plant("a-failing-delivery-before-its-due-time", "timers",
          [(T, DUE, "(" + DUE + " \\/ handler_always_fails(timer_531))")],
          "guard weakened: G-DUE only for a handler that works, so a failing handler is tried, retried and given up before its due time (S-WORK-03, S-5(a))"),
    plant("give-up-records-nothing", "timers",
          [(T, STAGE_FIRE, GIVE_UP_IN_MEMORY + STAGE_FIRE.replace("    /\\ ", "       ELSE "))],
          "message dropped, SPEC's own variant for S-WORK-03: the host gives up on a timer, forgets it, and records nothing;"
          " the give-up it keeps in memory is this folder's record, with its time"),
    plant("a-late-working-timer-is-retried-and-given-up", "timers",
          [(T, "IF ~(handler_always_fails(timer_531))\n        THEN timers_kernel_Fire(",
            "IF ~(handler_always_fails(timer_531)) /\\ timers_kernel_now < 2\n        THEN timers_kernel_Fire(")],
          "guard weakened: a working timer delivered late is journaled as failed and given up, never fired (S-WORK-03; round 1's F-T1 on another checker)"),
    plant("wake-loads-an-empty-view", "timers",
          [(T, WAKE, WAKE.replace('!["view"] = timers_kernel_restored', '!["view"] = <<>>'))],
          "guard weakened: G-LOAD at the wake: a woken actor loads nothing, not the restore (S-WORK-03, S-LOG-06)"),
    plant("wake-one-tick-late", "timers",
          [(T, "__QUINT_LAMBDA64(due_615) == timers_kernel_now >= due_615", "__QUINT_LAMBDA64(due_615) == timers_kernel_now >= due_615 + 1")],
          "bound: the kept due time wakes the actor one tick after it, not at it (S-WORK-03)"),
    plant("unload-keeps-the-latest-due-time", "timers",
          [(T, 'IF live_344[timer_342]["due"] < due_340', 'IF live_344[timer_342]["due"] > due_340')],
          "guard weakened: an unload keeps the latest due time of its live timers, not the earliest (G-WAKE, WAKE_INDEX = NextDueInCommit)"),
    plant("unload-keeps-the-latest-due-time-two-timers", f"timers {TWO_TIMERS}",
          [(T, 'IF live_344[timer_342]["due"] < due_340', 'IF live_344[timer_342]["due"] > due_340')],
          "the same, where two timers can be live at once (Q-2)"),
    plant("unload-with-a-due-timer", "timers PROPERTY=every_timer_ends_under_a_fair_schedule",
          [(T, '/\\ (\\A timer_560 \\in DOMAIN live:\n      (live)[timer_560]["due"] > timers_kernel_now)', "/\\ TRUE")],
          "guard weakened: an actor unloads with a timer already due, the guard README says keeps a cycle of unloads and loads from hiding a stuck timer"),
    plant("cancel-allowed-on-a-timer-no-longer-live", "timers",
          [(T, "__QUINT_LAMBDA18(timer_291) == timer_291 \\in DOMAIN live_299", "__QUINT_LAMBDA18(timer_291) == TRUE")],
          "guard weakened: `allowed` lets a cancel commit for a timer that has fired or ended (3.2)"),
    plant("a-retry-counts-twice", "timers FIRE_RETRIES=2",
          [(T, '[ each_220 EXCEPT !["retries"] = each_220["retries"] + 1 ]', '[ each_220 EXCEPT !["retries"] = each_220["retries"] + 2 ]')],
          "bound: the fold counts a journaled retry twice, so a give-up comes a retry early (FIRE_FAILS, 3.10)"),
]

# The same plants written on the Quint text and compiled, where a machine has the pinned Quint and Apalache: each should find what
# its edit of the compiled module found, which says the edits above stand for the text. The give-up's text is this folder's.
QNT_DEDUP = ("log.qnt", "    val first_commit = me.view.with_key(key)\n",
             "    val first_commit = me.view.with_key(key).select(c => c.epoch == me.epoch)\n")
QNT_EARLY = ("timers.qnt", '      removed("G-DUE") or not(is_live) or is_due,\n',
             '      removed("G-DUE") or not(is_live) or is_due or handler_always_fails(timer),\n')
QNT_GIVE_UP = ("timers.qnt", "      stage(n, me, Stored({\n        epoch: me.epoch,\n        key: NO_KEY,\n",
               "      if (handler_always_fails(timer) and not(retries_left))\n"
               "        state' = { ...state, nodes: nodes.set(n, { ...me, view: me.view.append({ epoch: me.epoch, key: NO_KEY, effect: GiveUp({ timer: timer, at: now }) }) }) }\n"
               "      else stage(n, me, Stored({\n        epoch: me.epoch,\n        key: NO_KEY,\n")
PLANTS += [
    plant("qnt-control-log", "log", [], "no plant: log.qnt compiled here, and compared with the module checked in", qnt=[]),
    plant("qnt-control-timers", "timers", [], "no plant: timers.qnt compiled here, and compared", qnt=[]),
    plant("qnt-dedup-reads-only-its-own-epochs-commits", "log", [], "dedup-reads-only-its-own-epochs-commits, on the Quint text", qnt=[QNT_DEDUP]),
    plant("qnt-a-failing-delivery-before-its-due-time", "timers", [], "a-failing-delivery-before-its-due-time, on the Quint text", qnt=[QNT_EARLY]),
    plant("qnt-give-up-records-nothing", "timers", [], "give-up-records-nothing, on the Quint text", qnt=[QNT_GIVE_UP]),
]

if __name__ == "__main__":
    if "--list" in sys.argv:
        for p in PLANTS:
            print(f"{p.name} | {p.args} | {p.aims}")
        raise SystemExit(0)
    if not re.match(r"(workspace-)?temper-v2-\d+$", socket.gethostname()) and not os.environ.get("PLANT_ANYWHERE"):
        raise SystemExit(f"plants.py: {socket.gethostname()} is not a workspace; run it on one")
    wanted = sys.argv[1:]
    chosen = [p for p in PLANTS if not wanted or p.name in wanted]
    out_dir = harness.STATE / "out" / "quint-held"
    out_dir.mkdir(parents=True, exist_ok=True)
    timers = runner.MODELS["timers"]
    for p in chosen:
        witnesses = timers[3] + (" " + TWO_TIMERS_WITNESS if "ARM_THIRD=TRUE" in p.args else "")
        runner.MODELS["timers"] = (*timers[:3], witnesses)
        runner.run_plants([p], out_dir)
