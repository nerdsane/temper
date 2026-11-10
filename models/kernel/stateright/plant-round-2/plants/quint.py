"""The Quint models of the log and the timers (models/kernel/quint), under TLC, as checks/85-quint-models-on-tlc runs them.

TLC reads the modules compiled from the Quint text and checked in under models/kernel/quint/tla. `quint compile` needs
Apalache, which the workspaces don't have, so each plant here is an edit to the compiled module in a scratch copy, not to the
`.qnt` text: the plant's words name the Quint step it stands for. `run_plants` is this file's own runner, which plants.py
hands the plants to (the one change to plants.py: a plants file with a `run_plants` runs its plants itself).

A plant's arguments: the model (`log` or `timers`), then settings as check 85 takes them: a constant (`STEALS=2`),
`INVARIANT=a b` in place of the model's properties, `PROPERTY=<temporal>` to check one as well, and `WORKERS=n` for the
complete search (default 1). For each plant:

- the properties, on one TLC worker, so the search is breadth-first exactly and each trace a shortest one. TLC stops at its
  first violation, so each property it breaks is taken out of the list and the search runs again, until a complete pass. For the
  timers model a deadlock is the quiet check (L-3 as quiescence, 5.3), and once found it is turned off and the search goes on;
- a temporal property, if the plant names one, on four workers: the loop TLC prints is not a shortest one, so only what breaks
  is said;
- the model's witnesses, each an invariant false where it is reached, in the same way: one not reached is a witness a plant
  made vacuous, as check 85 would fail.

A length here is steps: the states of TLC's trace, less the initial one.
"""
import os
import re
import resource
import shutil
import subprocess
import tempfile
import time
from pathlib import Path

QUINT = Path(__file__).resolve().parents[3] / "quint"
TLA = QUINT / "tla"
LIMIT = int(os.environ.get("PLANT_TIMEOUT", "1200"))
MEM_GB = int(os.environ.get("MEM_GB", "10"))
HEAP = os.environ.get("TLC_HEAP", "-Xmx4g")
TLC_VERSION = "TLC2 Version 2026.10.26.231022 (rev: fad899c)"

# As checks/85-quint-models-on-tlc has them: whether a state with no step is an error, the default constants, the properties.
MODELS = {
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
        ['NODE_NAMES={"n1","n2"}', "CRASHES=1", "STEALS=1", "TIME_LIMIT=2", "FIRE_RETRIES=1"],
        "a_fire_applies_once a_cancelled_or_replaced_timer_never_fires a_replace_leaves_one_timer_live"
        " no_fire_before_its_due_time a_give_up_is_recorded_after_every_retry",
        "witness_an_unloaded_actor_has_a_due_timer witness_a_fire_is_in_flight_when_its_holder_is_replaced"
        " witness_a_cancel_stops_a_due_timer witness_a_replace_races_a_fire witness_a_second_fire_is_written_and_stays_hidden"
        " witness_a_give_up_follows_a_takeover",
    ),
}


def cap():
    limit = MEM_GB * 1024**3
    resource.setrlimit(resource.RLIMIT_AS, (limit, limit))


def prepare(model, edits, scratch):
    run = Path(tempfile.mkdtemp(dir=scratch))
    for name in [f"{model}.tla", "Apalache.tla", "Variants.tla"]:
        shutil.copy(TLA / name, run / name)
    for file, text, replacement in edits:
        path = run / file
        body = path.read_text()
        n = body.count(text)
        if n != 1:
            raise SystemExit(f"plant text occurs {n} times in {file}, not once:\n{text}")
        if text == "====END====":
            raise SystemExit("use APPEND to add a definition")
        path.write_text(body.replace(text, replacement))
    return run


LOOPBACK_UP = (
    "import fcntl, os, socket, struct, sys\n"
    "s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)\n"
    "flags = struct.unpack('16sh', fcntl.ioctl(s, 0x8913, struct.pack('16sh', b'lo', 0)))[1]\n"
    "fcntl.ioctl(s, 0x8914, struct.pack('16sh', b'lo', flags | 1))\n"
    "os.execvp(sys.argv[1], sys.argv[1:])\n"
)


def prepare_from_quint(model, qnt_edits, scratch):
    """A plant on the Quint text: the text edited in a scratch copy and compiled here, as check 85's --compile does (offline,
    in a network namespace with its own loopback), where the pinned Quint and its Apalache are on the machine. Returns the run
    folder and whether the compiled module, with no edit, is the one checked in, or (None, why not)."""
    quint = shutil.which("quint")
    if not quint or not (Path.home() / ".quint").is_dir():
        return None, "no Quint with its Apalache on this machine"
    work = Path(tempfile.mkdtemp(dir=scratch))
    for qnt in QUINT.glob("*.qnt"):
        shutil.copy(qnt, work / qnt.name)
    for file, text, replacement in qnt_edits:
        body = (work / file).read_text()
        if body.count(text) != 1:
            raise SystemExit(f"plant text occurs {body.count(text)} times in {file}, not once:\n{text}")
        (work / file).write_text(body.replace(text, replacement))
    import sys
    out = subprocess.run(["unshare", "-rn", sys.executable, "-I", "-c", LOOPBACK_UP, quint, "compile", "--target", "tlaplus",
                          str(work / f"{model}.qnt")], cwd=work, capture_output=True, text=True, timeout=LIMIT,
                         env=dict(os.environ, TMPDIR=str(work), JAVA_TOOL_OPTIONS="-Xmx3g"))
    found = re.search(r"^-{4,} *MODULE ", out.stdout, re.M)
    if out.returncode != 0 or not found:
        return None, f"does not compile: {(out.stderr or out.stdout)[-400:]}"
    text = out.stdout[found.start():]
    run = Path(tempfile.mkdtemp(dir=scratch))
    (run / f"{model}.tla").write_text(text)
    for name in ["Apalache.tla", "Variants.tla"]:
        shutil.copy(TLA / name, run / name)
    shutil.rmtree(work, ignore_errors=True)
    same = text == (TLA / f"{model}.tla").read_text()
    return run, same


def append_definitions(run, model, definitions):
    """A probe's property, written in TLA+ over the compiled names, put before the module's last line."""
    path = run / f"{model}.tla"
    body = path.read_text()
    end = body.rstrip().rfind("\n")
    path.write_text(body[:end] + "\n\n" + definitions.strip() + "\n" + body[end:])


def tlc(run, model, constants, invariants, temporal, deadlock, workers):
    config = ["INIT q_init", "NEXT q_step"]
    if invariants:
        config.append("INVARIANT " + " ".join(invariants))
    if temporal:
        config.append(f"PROPERTY {temporal}")
    config.append('CONSTANT RULE_REMOVED = "none"')
    last = dict(setting.split("=", 1) for setting in constants)
    config += [f"CONSTANT {name} = {value}" for name, value in last.items()]
    (run / f"{model}.cfg").write_text("\n".join(config) + "\n")
    meta = Path(tempfile.mkdtemp(dir=run))
    command = ["tlc", "-workers", str(workers), "-noGenerateSpecTE", "-metadir", str(meta)]
    command += [] if deadlock else ["-deadlock"]
    command += ["-config", f"{model}.cfg", f"{model}.tla"]
    started = time.monotonic()
    try:
        out = subprocess.run(command, cwd=run, capture_output=True, text=True, timeout=LIMIT, preexec_fn=cap,
                             env=dict(os.environ, JAVA_TOOL_OPTIONS=f"{HEAP} -Djava.io.tmpdir={meta}"))
        code, text = out.returncode, out.stdout + out.stderr
    except subprocess.TimeoutExpired as e:
        code, text = 124, (e.stdout or b"").decode() if isinstance(e.stdout, bytes) else (e.stdout or "")
    shutil.rmtree(meta, ignore_errors=True)
    seconds = time.monotonic() - started
    return code, text, seconds


def read(code, text):
    """('pass', states, depth) | ('invariant', name, steps) | ('deadlock', None, steps) | ('temporal', name, steps)
    | ('none', why, None)."""
    banner = re.search(r"^TLC2 Version .*$", text, re.M)
    if not banner or banner[0].strip() != TLC_VERSION:
        return ("none", f"TLC is {banner[0] if banner else 'unknown'}, not the pinned one", None)
    steps = len(re.findall(r"^State \d+:", text, re.M)) - 1
    if code == 0 and "Model checking completed. No error has been found." in text:
        states = re.findall(r"([\d,]+) distinct states found, 0 states left on queue", text)
        depth = re.search(r"depth of the complete state graph search is (\d+)", text)
        return ("pass", int(states[-1].replace(",", "")) if states else None, int(depth[1]) if depth else None)
    m = re.search(r"^Error: Invariant (\S+) is violated", text, re.M)
    if m and code in (11, 12, 13):
        return ("invariant", m[1], steps)
    if re.search(r"^Error: Deadlock reached", text, re.M) and code in (11, 12, 13):
        return ("deadlock", None, steps)
    m = re.search(r"^Error: Temporal propert(?:y (\S+) was|ies were) violated", text, re.M)
    if m and code in (11, 12, 13):
        return ("temporal", m[1], steps)
    if code == 124:
        return ("none", f"stopped at the {LIMIT} s limit", None)
    tail = " ".join(text.strip().splitlines()[-3:])[-300:]
    return ("none", f"exit {code}: {tail}", None)


def search(run, model, constants, invariants, deadlock, workers, log):
    """Breaks as many of `invariants` (and the quiet check, if `deadlock`) as the plant breaks, each by a shortest trace."""
    broken, left, states = [], list(invariants), None
    while True:
        code, text, seconds = tlc(run, model, constants, left, None, deadlock, workers)
        log.append(f"--- INVARIANT {' '.join(left)} deadlock={'on' if deadlock else 'off'} workers={workers} ({seconds:.0f} s)\n{text}")
        kind, what, n = read(code, text)
        if kind == "pass":
            return broken, left, (what, n), None
        if kind == "invariant":
            broken.append((what, n))
            left.remove(what)
        elif kind == "deadlock":
            broken.append(("deadlock (the quiet check)", n))
            deadlock = False
        else:
            return broken, left, None, what
        if not left and not deadlock:
            return broken, left, None, None


def run_plants(plants, out_dir):
    scratch = Path(os.environ.get("PLANT_STATE", Path.home() / ".local/state/plant-round-2")) / "copy" / "quint"
    scratch.mkdir(parents=True, exist_ok=True)
    for p in plants:
        words = p.args.split()
        model = words[0]
        deadlock, constants, invariants, witnesses = MODELS[model]
        constants, invariants, witnesses = list(constants), invariants.split(), witnesses.split()
        temporal, workers = None, 1
        for setting in words[1:]:
            name, value = setting.split("=", 1)
            if name == "INVARIANT":
                invariants = value.split(",")
            elif name == "PROPERTY":
                temporal = value
            elif name == "WORKERS":
                workers = int(value)
            else:
                constants.append(setting)
        probes = getattr(p, "probe", None)
        qnt = getattr(p, "qnt", None)
        words_out = []
        if qnt is not None:
            run, same = prepare_from_quint(model, qnt, scratch)
            if run is None:
                line = f"{p.name} | {p.args} | no result: {same}"
                print(line, flush=True)
                with open(out_dir / "summary.txt", "a") as f:
                    f.write(line + "\n")
                continue
            if not qnt:
                words_out.append("compiles to the checked-in module" if same else "COMPILES TO ANOTHER MODULE than the one checked in")
        else:
            run = prepare(model, p.edits, scratch)
        if probes:
            append_definitions(run, model, probes[1])
            invariants = invariants + probes[0].split()
        log = []
        broken, held, passed, stopped = search(run, model, constants, invariants, deadlock, workers, log)
        if broken:
            words_out.append(", ".join(f"{name} ({n})" for name, n in broken))
        if stopped:
            words_out.append(f"no result: {stopped}")
        elif not broken:
            words_out.append(f"NOT CAUGHT ({passed[0]} states, depth {passed[1]}, every property holds)")
        if temporal and not stopped:
            code, text, seconds = tlc(run, model, constants, [], temporal, False, 4)
            log.append(f"--- PROPERTY {temporal} workers=4 ({seconds:.0f} s)\n{text}")
            kind, what, n = read(code, text)
            words_out.append({"pass": f"{temporal} holds", "temporal": f"{temporal} BROKEN (a loop of {n}, not a shortest)"}
                             .get(kind, f"{temporal}: no result, {what}"))
        if not stopped:
            reached, unreached, _, wstop = search(run, model, constants, witnesses, False, 1, log)
            if wstop:
                words_out.append(f"witnesses: no result, {wstop}")
            elif unreached:
                words_out.append("witnesses not reached: " + ", ".join(unreached))
        shutil.rmtree(run, ignore_errors=True)
        (out_dir / f"{p.name}.txt").write_text("\n".join(log))
        line = f"{p.name} | {p.args} | {'; '.join(words_out)}"
        print(line, flush=True)
        with open(out_dir / "summary.txt", "a") as f:
            f.write(line + "\n")


L = "log.tla"
T = "timers.tla"
RECHECK = '(log_kernel_removed("G-RECHECK")\n            \\/ (log_kernel_me)["epoch"] = log_kernel_store_epoch)'
DUE = '((timers_kernel_removed("G-DUE") \\/ ~is_live) \\/ is_due)'
WAKE = '[ (me) EXCEPT !["view"] = timers_kernel_restored ] EXCEPT\n                        !["loaded"] = TRUE\n                    ] EXCEPT\n                      !["next_due"] = timers_kernel_Nothing\n                  ]\n            ]\n      ]'
STAGE_FIRE = "    /\\ timers_kernel_stage(n_496, (me), (timers_kernel_Stored([epoch |->"


GIVE_UP_IN_MEMORY = (
    '    /\\ IF handler_always_fails(timer_496) /\\ ~retries_left\n'
    '       THEN timers_kernel_state\' := [timers_kernel_state EXCEPT !["nodes"] = [(timers_kernel_nodes) EXCEPT ![n_496] ='
    ' [(me) EXCEPT !["view"] = Append((me)["view"], [epoch |-> (me)["epoch"], key |-> timers_kernel_NO_KEY,'
    ' effect |-> timers_kernel_GiveUp(timer_496)])]]]\n'
)


def plant(name, args, edits, aims, probe=None, qnt=None):
    p = Plant(name, args, edits, aims)
    p.probe = probe
    p.qnt = qnt
    return p


PROBE_EARLY = (
    "probe_no_delivery_before_its_due_time",
    """
probe_no_delivery_before_its_due_time ==
  \\A t \\in {FIRST, SECOND}:
    timers_kernel_now < due_of(t)
      => \\A i \\in DOMAIN timers_kernel_restored:
        timers_kernel_restored[i]["effect"] /= timers_kernel_FireRetry(t)
          /\\ timers_kernel_restored[i]["effect"] /= timers_kernel_GiveUp(t)
""",
)

PLANTS = [
    plant("control-log", "log", [], "no plant: the log model at its default size, as check 85 runs it"),
    plant("control-log-bounds-lifted", 'log MOVES={"a","b","c"} WORKERS=4', [],
          "lift a bound: a third fingerprint, no plant"),
    plant("control-timers", "timers PROPERTY=every_timer_ends_under_a_fair_schedule", [],
          "no plant: the timers model at its default size, with its temporal property"),
    plant("control-timers-bounds-lifted", "timers FIRE_RETRIES=2 TIME_LIMIT=3 WORKERS=4", [],
          "lift a bound: two retries, time to 3, no plant"),
    plant("control-timers-probe-holds", "timers", [], "the probe property below, with no plant", PROBE_EARLY),
    # The log model.
    plant("reply-fence-gone-past-epoch-3", "log",
          [(L, RECHECK, RECHECK[:-1] + ' \\/ (log_kernel_me)["epoch"] >= 3)')],
          "C-11's planted variant: the fence at the reply is gone for a holder at epoch 3 or later (S-CLUSTER-05)"),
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
          [(L, '![log_kernel_n_1350] = log_kernel_NEW_NODE',
            '![log_kernel_n_1350] = [[log_kernel_NEW_NODE EXCEPT !["role"] = log_kernel_Recovering] EXCEPT !["epoch"] = (log_kernel_nodes)[log_kernel_n_1350]["epoch"]]')],
          "step taken out: a restarted node recovers under the epoch it held, with no new Acquire (S-CLUSTER-05, G-BUMP's sibling at a restart)"),
    plant("late-write-lands-in-the-current-area", "log",
          [(L, 'log_kernel_area == (log_kernel_areas)[log_kernel_part_1196["epoch"]]',
            'log_kernel_area == (log_kernel_areas)[IF VariantTag(log_kernel_part_1196["entry"]) = "Snap" THEN log_kernel_part_1196["epoch"] ELSE log_kernel_store_epoch]'),
           (L, '![log_kernel_part_1196["epoch"]] =',
            '![IF VariantTag(log_kernel_part_1196["entry"]) = "Snap" THEN log_kernel_part_1196["epoch"] ELSE log_kernel_store_epoch] =')],
          "reorder of where a part lands: a write lands in the current epoch's area, not its own (4.9; round 1 planted this in the Stateright log model)"),
    # The timers model.
    plant("a-failing-delivery-before-its-due-time", "timers",
          [(T, DUE, "(" + DUE + " \\/ handler_always_fails(timer_496))")],
          "guard weakened: G-DUE only for a handler that works, so a failing handler is tried, retried and given up before its due time (S-WORK-03, S-5(a))"),
    plant("a-failing-delivery-before-its-due-time+probe", "timers",
          [(T, DUE, "(" + DUE + " \\/ handler_always_fails(timer_496))")],
          "the same, with the probe: no retry or give-up of a timer is in the log before its due time", PROBE_EARLY),
    plant("give-up-records-nothing", "timers",
          [(T, STAGE_FIRE, GIVE_UP_IN_MEMORY + STAGE_FIRE.replace("    /\\ ", "       ELSE "))],
          "message dropped, SPEC's own variant for S-WORK-03: the host gives up on a timer, forgets it, and records nothing"),
    plant("a-late-working-timer-is-retried-and-given-up", "timers",
          [(T, "IF ~(handler_always_fails(timer_496))\n        THEN timers_kernel_Fire(",
            "IF ~(handler_always_fails(timer_496)) /\\ timers_kernel_now < 2\n        THEN timers_kernel_Fire(")],
          "guard weakened: a working timer delivered late is journaled as failed and given up, never fired (S-WORK-03; round 1's F-T1 on another checker)"),
    plant("wake-loads-an-empty-view", "timers",
          [(T, WAKE, WAKE.replace('!["view"] = timers_kernel_restored', '!["view"] = <<>>'))],
          "guard weakened: G-LOAD at the wake: a woken actor loads nothing, not the restore (S-WORK-03, S-LOG-06)"),
    plant("wake-one-tick-late", "timers",
          [(T, "__QUINT_LAMBDA59(due_580) == timers_kernel_now >= due_580", "__QUINT_LAMBDA59(due_580) == timers_kernel_now >= due_580 + 1")],
          "bound: the kept due time wakes the actor one tick after it, not at it (S-WORK-03)"),
    plant("unload-keeps-the-latest-due-time", "timers",
          [(T, 'IF live_317[timer_315]["due"] < due_313', 'IF live_317[timer_315]["due"] > due_313')],
          "guard weakened: an unload keeps the latest due time of its live timers, not the earliest (G-WAKE, WAKE_INDEX = NextDueInCommit)"),
    plant("unload-with-a-due-timer", "timers PROPERTY=every_timer_ends_under_a_fair_schedule",
          [(T, '/\\ (\\A timer_525 \\in DOMAIN live:\n      (live)[timer_525]["due"] > timers_kernel_now)', "/\\ TRUE")],
          "guard weakened: an actor unloads with a timer already due, the guard README says keeps a cycle of unloads and loads from hiding a stuck timer"),
    plant("cancel-allowed-on-a-timer-no-longer-live", "timers",
          [(T, "__QUINT_LAMBDA12(timer_264) == timer_264 \\in DOMAIN live_272", "__QUINT_LAMBDA12(timer_264) == TRUE")],
          "guard weakened: `allowed` lets a cancel commit for a timer that has fired or ended (3.2)"),
    plant("a-retry-counts-twice", "timers FIRE_RETRIES=2",
          [(T, '[ each_195 EXCEPT !["retries"] = each_195["retries"] + 1 ]', '[ each_195 EXCEPT !["retries"] = each_195["retries"] + 2 ]')],
          "bound: the fold counts a journaled retry twice, so a give-up comes a retry early (FIRE_FAILS, 3.10)"),
]

# The same plants written on the Quint text and compiled, where a machine has the pinned Quint and Apalache (workspace 4 on
# 9 November): each should find what its edit of the compiled module found, which says the edits above stand for the text.
QNT_DEDUP = ("log.qnt", "    val first_commit = me.view.with_key(key)\n",
             "    val first_commit = me.view.with_key(key).select(c => c.epoch == me.epoch)\n")
QNT_EARLY = ("timers.qnt", '      removed("G-DUE") or not(is_live) or is_due,\n',
             '      removed("G-DUE") or not(is_live) or is_due or handler_always_fails(timer),\n')
QNT_GIVE_UP = ("timers.qnt", "      stage(n, me, Stored({\n        epoch: me.epoch,\n        key: NO_KEY,\n",
               "      if (handler_always_fails(timer) and not(retries_left))\n"
               "        state' = { ...state, nodes: nodes.set(n, { ...me, view: me.view.append({ epoch: me.epoch, key: NO_KEY, effect: GiveUp(timer) }) }) }\n"
               "      else stage(n, me, Stored({\n        epoch: me.epoch,\n        key: NO_KEY,\n")
PLANTS += [
    plant("qnt-control-log", "log", [], "no plant: log.qnt compiled here, and compared with the module checked in", qnt=[]),
    plant("qnt-control-timers", "timers", [], "no plant: timers.qnt compiled here, and compared", qnt=[]),
    plant("qnt-dedup-reads-only-its-own-epochs-commits", "log", [], "dedup-reads-only-its-own-epochs-commits, on the Quint text", qnt=[QNT_DEDUP]),
    plant("qnt-a-failing-delivery-before-its-due-time", "timers", [], "a-failing-delivery-before-its-due-time, on the Quint text", qnt=[QNT_EARLY]),
    plant("qnt-give-up-records-nothing", "timers", [], "give-up-records-nothing, on the Quint text", qnt=[QNT_GIVE_UP]),
]
