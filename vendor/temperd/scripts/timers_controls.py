#!/usr/bin/env python3
"""Search the timer models without a script: rule removals, the protocol, and coverage witnesses.

Each rule removal has a scripted failure in the scenario files, which `quint test` runs. This script
adds an unscripted search. Starting from the broken rule, random simulation must find a violation of
the named property by itself. Bias in `simStep` can hide a removal, so every search runs on several
seeds and the result is a rate per switch. A protocol run must find no violation on any seed. A
witness claims a path is never taken, so a search that breaks one reached that path.

A switch found on fewer than all seeds is printed and fails the run with --strict.
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
import sys
import time

sys.dont_write_bytecode = True
import timers_seeds

ROOT = Path(__file__).resolve().parents[1]
FIRING = "models/timer_firing.qnt"
ENTRIES = "models/timer_entries.qnt"
# (model, switch, property expected to fail, rule that was removed)
SWITCHES = [
    (ENTRIES, "ENTRY_WITH_FILE", "entryCoversEveryTimer", "an entry is stored before the commit that relies on it"),
    (ENTRIES, "SKIP_ENTRY_ON_EARLIER", "entryCoversEveryTimer", "an earlier deadline gets a new entry"),
    (ENTRIES, "ENTRY_ROUNDS_UP", "entryCoversEveryTimer", "the entry's minute rounds down"),
    (ENTRIES, "DELETE_AT_COMMIT", "entryCoversEveryTimer", "a replaced entry outlasts its commit"),
    (ENTRIES, "DELETE_WHEN_SAVED", "entryCoversEveryTimer", "an entry is retired only after a passing check"),
    (ENTRIES, "WAKE_DELETES_AT_ONCE", "entryCoversEveryTimer", "a wake from an old entry retires it only after a check"),
    (ENTRIES, "REUSE_NAME_AFTER_ROLLBACK", "namedEntryStored", "entry names do not repeat"),
    (ENTRIES, "CLEANUP_ON_ARRIVAL", "entryCoversEveryTimer", "a cleanup decides at run start"),
    (ENTRIES, "SKIP_CHECK", "releasedChangesSurvive", "a ticket waits for a passing check"),
    (FIRING, "FIRE_EARLY", "firesOnlyWhenDue", "a timer runs only once its deadline has passed"),
    (FIRING, "ANY_ORDER", "firesInOrder", "the earliest deadline runs first"),
    (FIRING, "STALE_ROW", "firesOnlyLiveRows", "the row is read inside the transaction"),
    (FIRING, "KEEP_ROW_AFTER_FIRE", "storedFiringNotRepeated", "a success deletes the row in its commit"),
    (FIRING, "DELETE_AT_START", "noTimerLost", "the row stays until the handler commits"),
    (FIRING, "SPEND_AT_START", "retriesAccountedFor", "a retry is spent after a failure, and a crash spends none"),
    (FIRING, "NO_RETRY_SPEND", "retriesAccountedFor", "a failure spends one retry"),
    (FIRING, "RETRY_FOREVER", "retriesBounded", "no retries left means giving up"),
    (FIRING, "DELETE_ON_GIVE_UP", "noTimerLost", "a give-up keeps the row until its actor has heard of it"),
    (FIRING, "RETRY_NOT_FIRST", "retryRunsBeforeNextFiring", "the retry run goes before anything else"),
    (FIRING, "NO_BACKOFF", "retryWaitsForBackoff", "a retry waits for its backoff"),
    (FIRING, "KEEP_FAILED_WRITES", "failedWritesUndone", "a failure undoes the handler's writes"),
    (FIRING, "ENQUEUE_DUE", "mailboxHoldsOnlyMessages", "due timers stay out of the mailbox"),
    (FIRING, "TIMERS_FIRST", "messagesNotStarved", "a timer gives way to a waiting message after each run"),
    (FIRING, "MESSAGES_FIRST", "timersNotStarved", "a message gives way to a due timer after each run"),
]
WITNESSES = [
    (FIRING, "witnessFired"), (FIRING, "witnessRetried"), (FIRING, "witnessGaveUp"), (FIRING, "witnessRepeatAfterCrash"),
    (FIRING, "witnessReplaced"), (FIRING, "witnessCancelled"), (FIRING, "witnessTwoInOrder"),
    (FIRING, "witnessTimerTookTurn"), (FIRING, "witnessMessageTookTurn"),
    (ENTRIES, "witnessReleasedTimer"), (ENTRIES, "witnessReplaced"), (ENTRIES, "witnessTakeover"),
    (ENTRIES, "witnessKeptAcrossOwners"), (ENTRIES, "witnessDeleted"), (ENTRIES, "witnessOrphan"),
    (ENTRIES, "witnessLateFile"), (ENTRIES, "witnessFencedAfterSave"),
]
STEPS = {FIRING: 50, ENTRIES: 60}


def search(model, init, prop, seed, samples, limit, threads=1):
    began = time.time()
    try:
        r = subprocess.run(
            ["quint", "run", model, f"--init={init}", "--step=simStep", f"--invariant={prop}",
             f"--max-samples={samples}", f"--max-steps={STEPS[model]}", f"--seed={seed}", "--backend=rust",
             f"--n-threads={threads}", "--verbosity=0"],
            cwd=ROOT, capture_output=True, text=True, timeout=limit)
    except subprocess.TimeoutExpired:
        return "limit", time.time() - began
    log = r.stdout + r.stderr
    if r.returncode and "Invariant violated" in log:
        return "found", time.time() - began
    if r.returncode == 0:
        return "clean", time.time() - began
    sys.exit(f"{model} {init} {prop}: quint failed:\n{log[-1500:]}")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--seeds", default=",".join(timers_seeds.seeds("timers_controls", 6)),
                   help="comma-separated, far apart: see timers_seeds.py")
    p.add_argument("--samples", type=int, default=20000, help="traces per search")
    p.add_argument("--limit", type=int, default=300, help="seconds per search")
    p.add_argument("--workers", type=int, default=14)
    p.add_argument("--protocol-samples", type=int, default=800, help="traces per seed in the protocol runs")
    p.add_argument("--protocol-threads", type=int, default=1)
    p.add_argument("--skip-protocol", action="store_true")
    p.add_argument("--skip-witnesses", action="store_true")
    p.add_argument("--strict", action="store_true", help="fail if any switch is missed on any seed")
    p.add_argument("--json", type=Path, help="write every result here")
    a = p.parse_args()
    seeds = a.seeds.split(",")
    results = {"switches": [], "witnesses": [], "protocol": []}

    with ThreadPoolExecutor(a.workers) as pool:
        print(f"Rule switches, {len(seeds)} seeds, {a.samples} traces, {a.limit} s limit", flush=True)
        jobs = {(m, n): [pool.submit(search, m, f"init_{n}", prop, s, a.samples, a.limit) for s in seeds]
                for m, n, prop, _ in SWITCHES}
        missed = 0
        for m, n, prop, rule in SWITCHES:
            got = [j.result() for j in jobs[(m, n)]]
            found = [t for o, t in got if o == "found"]
            missed += len(got) - len(found)
            results["switches"].append(dict(switch=n, property=prop, found=len(found), seeds=len(got),
                                            seconds=[round(t, 1) for _, t in got], outcomes=[o for o, _ in got]))
            slowest = f"{max(found):6.1f}s" if found else "    -  "
            print(f"{n:28} {prop:28} {len(found)}/{len(got)}  slowest {slowest}  {rule}", flush=True)
        total = len(SWITCHES) * len(seeds)
        print(f"{total - missed} of {total} switch and seed pairs found a violation", flush=True)

        if not a.skip_witnesses:
            print(f"Coverage witnesses, {len(seeds)} seeds under the protocol", flush=True)
            jobs = {(m, w): [pool.submit(search, m, "init", w, s, a.samples, a.limit) for s in seeds] for m, w in WITNESSES}
            for m, w in WITNESSES:
                got = [j.result() for j in jobs[(m, w)]]
                found = [t for o, t in got if o == "found"]
                results["witnesses"].append(dict(model=m, witness=w, reached=len(found), seeds=len(got),
                                                 seconds=[round(t, 1) for _, t in got]))
                slowest = f"{max(found):6.1f}s" if found else "    -  "
                print(f"{m.split('/')[1]:20} {w:28} {len(found)}/{len(got)}  slowest {slowest}", flush=True)

        failed = False
        if not a.skip_protocol:
            print(f"Protocol under simStep, {len(seeds)} seeds, {a.protocol_samples} traces each", flush=True)
            jobs = {(m, s): pool.submit(search, m, "init", "safety", s, a.protocol_samples, 7200, a.protocol_threads)
                    for m in (FIRING, ENTRIES) for s in seeds}
            for (m, s), j in jobs.items():
                outcome, t = j.result()
                results["protocol"].append(dict(model=m, seed=s, outcome=outcome, seconds=round(t, 1)))
                print(f"{m.split('/')[1]:20} seed {s:18} {outcome:6} {t:7.1f}s", flush=True)
                failed = failed or outcome != "clean"
    if a.json:
        a.json.write_text(json.dumps(results, indent=1))
    if failed:
        sys.exit("a protocol search did not end clean")
    if a.strict and missed:
        sys.exit(f"{missed} switch and seed pairs missed")


if __name__ == "__main__":
    main()
