#!/usr/bin/env python3
"""Replay simulated timer_entries.qnt traces through ownership.qnt.

timer_entries.qnt treats a claim as one step and a file as one saved table. This measures whether that
summary is fair: every step must map to ownership actions, and the two models must agree on the owner,
epochs, claims, what a restore returns, which changes were replied to, each node's phase and each
check's answer, with all six ownership invariants holding after each step.

ownership.qnt's constants are smaller than Model 2's, so the replay runs against a copy with 3 nodes,
4 epochs and 6 operations. Nothing else in the copy changes. A rollback, an entry request and a tick map
to nothing, because ownership has no such things. Anything else that disagrees is a failure.

Two controls show the replay can fail: a false expected state, and traces from the SKIP_CHECK model.
"""

import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
import timers_seeds

ROOT = Path(__file__).resolve().parents[1]
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
if not TARGET.is_absolute():
    TARGET = ROOT / TARGET
NODES = [1, 2, 3]
PHASES = {"none": 0, "claimed": 3, "active": 4}
LEASE = 2
CONSTANTS = [
    ("pure val NODES = Set(1, 2)\n", "pure val NODES = Set(1, 2, 3)\n"),
    ("pure val MAX_EPOCH = 3\n", "pure val MAX_EPOCH = 4\n"),
    ("pure val OPS = Set(1, 2)\n", "pure val OPS = Set(1, 2, 3, 4, 5, 6)\n"),
]
NO_OWNERSHIP_ACTION = {"tick", "setTimer", "cancelTimer", "fire", "reconcile", "rollback", "wakeStale",
                       "putLand", "putLost", "delLand", "delLost", "lateLost"}


def plain(x):
    if isinstance(x, dict):
        if "#bigint" in x:
            return int(x["#bigint"])
        if "#set" in x:
            return [plain(i) for i in x["#set"]]
        if "#tup" in x:
            return tuple(plain(i) for i in x["#tup"])
        if "#map" in x:
            return {plain(k): plain(v) for k, v in x["#map"]}
        return {k: plain(v) for k, v in x.items()}
    if isinstance(x, list):
        return [plain(i) for i in x]
    return x


class Replay:
    """Turns one trace into ownership actions, tracking the lease countdown."""

    def __init__(self, states):
        self.states = states
        self.lease = {n: LEASE for n in NODES}
        self.steps = []  # (actions, expected state)
        self.counts = Counter()

    def tick(self):
        self.lease = {n: max(0, v - 1) for n, v in self.lease.items()}
        return "tick"

    def claim(self, n, prev):
        acts = []
        if self.lease[n] == 0:
            acts += [f"crash({n})", f"start({n})"]
            self.lease[n] = LEASE
        owner = prev["owner"]
        if owner not in (0, n):
            if prev["insts"][owner]["phase"] != "none":
                self.counts["claims while the old owner runs"] += 1
            # Model 2 lets any node claim at any moment. Reach the same state in ownership.qnt by
            # letting the current owner's lease lapse while the claimant renews.
            while self.lease[owner] > 0:
                acts.append(f"renew({n})")
                self.lease[n] = LEASE
                acts.append(self.tick())
        self.counts["claims"] += 1
        return acts + [f"readClaim({n})", f"claimCAS({n})", f"claimResponse({n})"]

    def map_step(self, prev, cur):
        action = cur["mbt::actionTaken"]
        picks = cur["mbt::nondetPicks"]
        pick = lambda name: picks[name]["value"]
        self.counts[action] += 1
        if action in NO_OWNERSHIP_ACTION:
            return []
        if action == "lateLand":
            return [f"uploadComplete({pick('f')['epoch']})"]
        n = pick("n")
        y = prev["s"]["insts"][n]
        if action == "claim":
            return self.claim(n, prev["s"])
        if action == "restore":
            return [f"restore({n})"]
        if action in ("snapshotLand", "uploadLand"):
            return [f"uploadComplete({y['epoch']})"]
        if action in ("crash", "unload"):
            self.lease[n] = LEASE
            return [f"crash({n})", f"start({n})"]
        if action == "commit":
            op = y["open"]["op"]
            return [f"invoke({n}, {op}, true)", f"handle({n}, {op})"]
        if action == "capture":
            return [f"uploadStart({n})"]
        if action in ("checkStart", "checkRead"):
            return [f"{action}({n})"]
        if action == "checkResponse":
            if not y["checkOK"]:
                self.counts["checks that failed"] += 1
                return [f"checkResponse({n})"]
            ops = [t["op"] for t in y["batch"] if t["op"] != 0]
            self.counts["checks that passed"] += 1
            if not ops:
                self.counts["checks with only a cleanup"] += 1
            return [f"checkResponse({n})"] + [f"release({n}, {op}, false)" for op in ops] + [f"finishCheck({n})"]
        raise ValueError(f"unmapped timer_entries action {action}")

    def run(self):
        for prev, cur in zip(self.states, self.states[1:]):
            self.steps.append((self.map_step(prev, cur), cur["s"]))
        return self


def latest_epoch(st):
    return max(e for e, v in st["store"].items() if v["snap"])


def expectation(st, released=None):
    latest = latest_epoch(st)
    hist = st["store"][latest]["table"]["hist"]
    claims = ", ".join(f"({e}, {n})" for e, n in st["claims"])
    ops = ", ".join(str(o) for o in (st["released"] if released is None else released))
    nodes = []
    for n in NODES:
        y = st["insts"][n]
        local = y["local"][-1]["hist"] if y["phase"] == "active" else []
        checked = str(y["checkOK"]).lower()
        nodes.append(f"{n} -> ({PHASES[y['phase']]}, {y['epoch']}, {json.dumps(local)}, {y['checkPhase']}, {checked})")
    return (f"agree({st['owner']}, {st['epoch']}, Set({claims}), {latest}, {json.dumps(hist)}, Set({ops}), "
            f"Map({', '.join(nodes)}))")


AGREE = """  // Replayed ownership state must match the timer_entries state it summarizes. Local history and
  // the epoch are compared where the actor is loaded, and a check's answer once it has been read.
  def agree(o: int, e: int, c: Set[(int, int)], l: int, h: List[int], released: Set[int],
      nodes: int -> (int, int, List[int], int, bool)): bool = all {
    s.owner == o, s.epoch == e, s.claims == c, latest == l, s.epochs.get(l).history == h,
    replies == released,
    NODES.forall(n => {
      val want = nodes.get(n)
      val have = s.nodes.get(n)
      all {
        have.phase == want._1,
        want._1 >= 3 implies have.epoch == want._2,
        want._1 == 4 implies have.local == want._3,
        have.checkPhase == want._4,
        want._4 == 2 implies have.checkOK == want._5,
      }
    }),
    safety,
  }
"""


def to_test(name, replay, part_size=12):
    # The evaluator limits nesting depth, so long chains become short named parts.
    parts, current = [], ["init"] + [f".then(start({n}))" for n in NODES]
    count = 0
    for acts, st in replay.steps:
        for a in acts:
            if count >= part_size:
                parts.append(current)
                current, count = [a], 0
            else:
                current.append(f".then({a})")
            count += 1
        current.append(f".expect({expectation(st)})")
    parts.append(current)
    lines = []
    for i, part in enumerate(parts):
        lines.append(f"  run {name}Part{i} = {part[0]}")
        lines.extend(f"    {x}" for x in part[1:])
    chain = ".then(".join(f"{name}Part{i}" for i in range(len(parts))) + ")" * (len(parts) - 1)
    lines.append(f"  run {name}Test = {chain}")
    return "\n".join(lines)


def ownership_copy():
    text = (ROOT / "models" / "ownership.qnt").read_text()
    for old, new in CONSTANTS:
        if text.count(old) != 1:
            sys.exit(f"ownership.qnt no longer has exactly one {old!r}")
        text = text.replace(old, new)
    return text


def traces(work, prefix, count, steps, seed, flags):
    r = subprocess.run(
        ["quint", "run", "models/timer_entries.qnt", "--step=simStep", *flags, "--mbt",
         f"--seed={seed}", "--backend=rust", f"--max-steps={steps}", f"--n-traces={count}", "--n-threads=4",
         f"--max-samples={count}", f"--out-itf={work}/{prefix}-{{seq}}.itf.json", "--verbosity=0"],
        cwd=ROOT, capture_output=True, text=True, timeout=3000)
    if r.returncode:
        sys.exit(f"quint run failed:\n{r.stdout}{r.stderr}"[-3000:])
    return sorted(work.glob(f"{prefix}-*.itf.json"))


def load(path):
    return [plain(s) for s in json.loads(path.read_text())["states"]]


def quint_test(work, name, body):
    spec = work / f"{name}.qnt"
    spec.write_text(f'module {name} {{\n  import ownership.* from "./ownership"\n{AGREE}{body}\n}}\n')
    return subprocess.run(["quint", "test", str(spec), "--max-samples=1", "--seed=1", "--verbosity=1"],
                          cwd=work, capture_output=True, text=True, timeout=3000)


def run_batches(work, name, tests, workers, size=20):
    """Type checking grows faster than the module, so traces run in small modules."""
    batches = [tests[i:i + size] for i in range(0, len(tests), size)]

    def one(i):
        q = quint_test(work, f"{name}{i}", "\n".join(batches[i]))
        log = q.stdout + q.stderr
        found = re.search(r"(\d+) passing", log)
        return (int(found.group(1)) if found else 0), log

    with ThreadPoolExecutor(workers) as pool:
        results = list(pool.map(one, range(len(batches))))
    return sum(r[0] for r in results), "".join(r[1] for r in results)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--workers", type=int, default=8)
    p.add_argument("--traces", type=int, default=200)
    p.add_argument("--steps", type=int, default=60)
    p.add_argument("--seed", default=timers_seeds.seed("timers_refinement"))
    p.add_argument("--out", type=Path, default=TARGET / "timer-refinement")
    a = p.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="run-", dir=a.out)).resolve()
    (work / "ownership.qnt").write_text(ownership_copy())

    paths = traces(work, "t", a.traces, a.steps, a.seed, ["--invariant=safety"])
    if len(paths) != a.traces:
        sys.exit(f"expected {a.traces} traces, got {len(paths)}")
    counts, tests, steps, last = Counter(), [], 0, None
    for k, path in enumerate(paths):
        last = Replay(load(path)).run()
        counts.update(last.counts)
        steps += len(last.steps)
        tests.append(to_test(f"trace{k}", last))
    passing, log = run_batches(work, "replay", tests, a.workers)
    (work / "quint.log").write_text(log)
    print(f"Artifacts: {work}")
    print(f"traces: {len(paths)}, timer_entries steps replayed: {steps}")
    for key in sorted(counts):
        print(f"  {key}: {counts[key]}")
    if passing != len(paths):
        print(f"{passing} of {len(paths)} traces passed")
        print(log[-3000:])
        sys.exit("ownership.qnt rejected a replayed timer_entries trace")
    print("ownership.qnt accepted every replayed step.")

    # Control 1: claim a false set of replies at the last step of a trace.
    wrong = Replay(last.states).run()
    acts, st = wrong.steps[-1]
    replies = st["released"]
    false_state = dict(st, released=replies[:-1] if replies else [1])
    wrong.steps[-1] = (acts, false_state)
    q = quint_test(work, "rejected", to_test("trace", wrong))
    if q.returncode == 0:
        sys.exit("control: the replay accepted a false state")
    print("Control: the replay rejected a false state.")

    # Control 2: a model that releases without a real check must disagree with ownership.qnt.
    paths = traces(work, "skip", a.traces, a.steps, a.seed, ["--init=init_SKIP_CHECK"])
    tests = [to_test(f"trace{k}", Replay(load(path)).run()) for k, path in enumerate(paths)]
    passing, _ = run_batches(work, "skipped", tests, a.workers)
    if passing == len(paths):
        sys.exit(f"control: ownership.qnt accepted {passing} SKIP_CHECK traces")
    print(f"Control: ownership.qnt rejected {len(paths) - passing} of {len(paths)} SKIP_CHECK traces.")


if __name__ == "__main__":
    main()
