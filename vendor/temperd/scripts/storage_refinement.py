#!/usr/bin/env python3
"""Replay simulated storage.qnt traces through ownership.qnt.

ownership.qnt summarizes storage as one history per epoch and an atomic restore.
This measures whether that summary is fair: every storage step must map to
ownership actions, and the two models must agree on the owner, epochs, histories,
messages and all six ownership invariants after each step.

A multi-step restore maps to the atomic `restore` placed at some moment during its
listing when the atomic read would give the same answer. A restore with no such
moment cannot be expressed in ownership.qnt: the replay stops there and counts it.
A claim landing after its sender died cannot be expressed either, because a claim in
ownership.qnt needs a running sender, and it is counted the same way. Anything else
that disagrees is a failure.
"""

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
TXIDS = [1, 2, 3, 4]
OWNERSHIP_MAX_EPOCH = 3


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


def history(st, e):
    acc = []
    for t in TXIDS:
        f = st["files"][e][t]
        if f["present"]:
            acc = list(f["log"]) if f["snapshot"] else acc + list(f["log"])
    return acc


def restore_now(st):
    """The atomic read: newest epoch with TXID 1, through its contiguous files."""
    epochs = [e for e in st["files"] if st["files"][e][1]["present"]]
    return history(st, max(epochs)) if epochs else []


def actor(prev, cur):
    changed = [n for n in cur["nodes"] if cur["nodes"][n] != prev["nodes"][n]]
    if len(changed) != 1:
        raise ValueError(f"expected one changed node at {cur['event']}, got {changed}")
    return changed[0]


def changed_op(prev, cur):
    changed = [i for i in cur["ops"] if cur["ops"][i] != prev["ops"][i]]
    if len(changed) != 1:
        raise ValueError(f"expected one changed message at {cur['event']}, got {changed}")
    return changed[0]


class Replay:
    """Turns one trace into ownership actions, tracking the lease countdown."""

    def __init__(self, states):
        self.states = states
        self.lease = {1: 2, 2: 2}
        self.steps = []  # (actions, expectation-state or None)
        self.restores = dict(total=0, at_end=0, earlier=0, hidden=0, reused=0, late_claims=0)
        self.hidden_example = None

    def tick(self):
        self.lease = {n: max(0, v - 1) for n, v in self.lease.items()}
        return "tick"

    def before_read(self, n, st):
        acts = []
        if self.lease[n] == 0:
            acts += [f"crash({n})", f"start({n})"]
            self.lease[n] = 2
        owner = st["owner"]
        if owner not in (0, n):
            # The storage model lets anyone claim at any time. Reach the same
            # state in ownership.qnt by letting the current owner's lease lapse.
            while self.lease[owner] > 0:
                acts.append(f"renew({n})")
                self.lease[n] = 2
                acts.append(self.tick())
        return acts

    def map_event(self, i):
        prev, cur = self.states[i - 1], self.states[i]
        ev = cur["event"]
        if ev in ("start", "pause", "resume"):
            n = actor(prev, cur)
            if ev == "start":
                self.lease[n] = 2
            return [f"{ev}({n})"]
        if ev in ("crash", "powerLoss"):
            return [f"crash({actor(prev, cur)})"]
        if ev == "readClaim":
            n = actor(prev, cur)
            return self.before_read(n, prev) + [f"readClaim({n})"]
        if ev == "retryClaim":
            return [f"retryClaim({actor(prev, cur)})"]
        if ev == "claimCAS":
            n = actor(prev, cur)
            return [f"claimCAS({n})", f"claimResponse({n})"]
        if ev == "claimLateLand":
            self.restores["late_claims"] += 1
            return None
        if ev == "listStart":
            return []
        if ev == "listFinish":
            return self.restore_step(i)
        if ev == "reuseLocal":
            self.restores["reused"] += 1
            return [f"restore({actor(prev, cur)})"]
        if ev in ("shipFile", "finalSnapshot"):
            n = actor(prev, cur)
            e = cur["nodes"][n]["epoch"]
            # A snapshot adding nothing new leaves the summarized history unchanged.
            return [f"uploadStart({n})"] if cur["nodes"][n]["local"] != history(cur, e) else []
        if ev == "uploadLand":
            new = [
                (e, t)
                for e in cur["files"]
                for t in TXIDS
                if cur["files"][e][t]["present"] and not prev["files"][e][t]["present"]
            ]
            if not new:
                return []  # A retry landing the same bytes again.
            e, _ = new[0]
            if history(cur, e) == history(prev, e) and prev["files"][e][1]["present"]:
                return []  # A snapshot that adds nothing, matching the case above.
            return [f"uploadComplete({e})"]
        if ev in ("uploadDrop", "uploadRetry", "uploadAck"):
            return []
        if ev == "invoke":
            i_ = changed_op(prev, cur)
            o = cur["ops"][i_]
            return [f"invoke({o['node']}, {i_}, {str(o['write']).lower()})"]
        if ev == "handle":
            i_ = changed_op(prev, cur)
            return [f"handle({cur['ops'][i_]['node']}, {i_})"]
        if ev in ("checkStart", "checkRead", "checkResponse", "finishCheck"):
            return [f"{ev}({actor(prev, cur)})"]
        if ev == "release":
            i_ = changed_op(prev, cur)
            return [f"release({cur['ops'][i_]['node']}, {i_}, false)"]
        if ev == "evictFinish":
            n = actor(prev, cur)
            self.lease[n] = 2  # ownership.qnt's start resets the countdown.
            return [f"crash({n})", f"start({n})"]  # Unloads the actor.
        if ev == "handoff":
            return [f"handoff({actor(prev, cur)})"]
        raise ValueError(f"unmapped storage event {ev}")

    def restore_step(self, i):
        cur = self.states[i]
        n = actor(self.states[i - 1], cur)
        result = cur["nodes"][n]["local"]
        begin = max(j for j in range(i) if self.states[j]["event"] == "listStart" and n == actor(self.states[j - 1], self.states[j]))
        self.restores["total"] += 1
        if restore_now(self.states[i - 1]) == result and self.states[i - 1]["nodes"][n]["mode"] == 1:
            self.restores["at_end"] += 1
            return [f"restore({n})"]
        for j in range(begin, i):
            if restore_now(self.states[j]) == result and self.states[j]["nodes"][n]["mode"] == 1:
                self.restores["earlier"] += 1
                self.steps[j - 1][0].append(f"restore({n})")
                return []
        self.restores["hidden"] += 1
        self.hidden_example = dict(
            node=n, result=result,
            atomic_reads=[restore_now(self.states[j]) for j in range(begin, i)],
            events=[self.states[j]["event"] for j in range(begin, i + 1)],
        )
        return None

    def run(self):
        for i in range(1, len(self.states)):
            cur = self.states[i]
            if cur["epoch"] > OWNERSHIP_MAX_EPOCH:
                break
            if cur["event"] == "deleteOld":
                raise ValueError("control action in a protocol trace")
            acts = self.map_event(i)
            if acts is None:
                break
            self.steps.append((acts, cur))
        return self


def expectation(st):
    hist = ", ".join(f"{e} -> {json.dumps(history(st, e))}" for e in (1, 2, 3))
    first = ", ".join(str(e) for e in (1, 2, 3) if st["files"][e][1]["present"])
    ops = ", ".join(f"{i} -> ({o['status']}, {json.dumps(o['view'])})" for i, o in st["ops"].items() if i in (1, 2))
    return (
        f"agree({st['owner']}, {st['epoch']}, {st['version']}, Map({hist}), Set({first}), "
        f"Map({ops}), {json.dumps(st['nodes'][1]['local'])}, {st['nodes'][1]['phase']}, "
        f"{json.dumps(st['nodes'][2]['local'])}, {st['nodes'][2]['phase']})"
    )


AGREE = """  // Replayed ownership state must match the storage state it summarizes. Local
  // history is compared only where the actor is loaded in both models.
  def agree(o: int, e: int, v: int, h: int -> List[int], first: Set[int],
      ops: int -> (int, List[int]), l1: List[int], p1: int, l2: List[int], p2: int): bool = all {
    s.owner == o, s.epoch == e, s.version == v,
    Set(1, 2, 3).forall(x => s.epochs.get(x).snapshot == first.contains(x)),
    Set(1, 2, 3).forall(x => first.contains(x) implies s.epochs.get(x).history == h.get(x)),
    Set(1, 2).forall(i => s.ops.get(i).status == ops.get(i)._1 and s.ops.get(i).view == ops.get(i)._2),
    p1 == 4 implies (s.nodes.get(1).phase == 4 and s.nodes.get(1).local == l1),
    p2 == 4 implies (s.nodes.get(2).phase == 4 and s.nodes.get(2).local == l2),
    safety,
  }
"""


def to_test(name, replay, part_size=12):
    # The evaluator limits nesting depth, so long chains become short named parts.
    parts, current = [], ["init", ".then(start(1))", ".then(start(2))"]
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


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--traces", type=int, default=200)
    p.add_argument("--steps", type=int, default=60)
    p.add_argument("--seed", type=int, default=31)
    p.add_argument("--out", type=Path, default=ROOT / "target" / "storage-refinement")
    a = p.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="run-", dir=a.out)).resolve()
    subprocess.run(
        ["quint", "run", "models/storage.qnt", "--step=refinementStep", "--invariant=safety",
         f"--seed={a.seed}", "--backend=rust", f"--max-steps={a.steps}", f"--n-traces={a.traces}",
         f"--max-samples={a.traces}", f"--out-itf={work}/t-{{seq}}.itf.json", "--verbosity=0"],
        cwd=ROOT, check=True, capture_output=True, text=True, timeout=3000,
    )
    traces = sorted(work.glob("t-*.itf.json"))
    if len(traces) != a.traces:
        sys.exit(f"expected {a.traces} traces, got {len(traces)}")
    totals = dict(total=0, at_end=0, earlier=0, hidden=0, reused=0, late_claims=0)
    tests, steps, hidden = [], 0, None
    for k, path in enumerate(traces):
        states = [plain(s["s"]) for s in json.loads(path.read_text())["states"]]
        last_states = states
        r = Replay(states).run()
        for key in totals:
            totals[key] += r.restores[key]
        hidden = hidden or r.hidden_example
        steps += len(r.steps)
        tests.append(to_test(f"trace{k}", r))
    (work / "ownership.qnt").write_text((ROOT / "models" / "ownership.qnt").read_text())
    spec = work / "replay.qnt"
    spec.write_text('module replay {\n  import ownership.* from "./ownership"\n' + AGREE + "\n".join(tests) + "\n}\n")
    q = subprocess.run(["quint", "test", str(spec), "--max-samples=1", "--seed=1", "--verbosity=1"],
                       cwd=work, capture_output=True, text=True, timeout=3000)
    log = q.stdout + q.stderr
    (work / "quint.log").write_text(log)
    print(f"Artifacts: {work}")
    print(f"traces: {len(traces)}, storage steps replayed: {steps}")
    print(f"restores: {totals['total']} listed, {totals['reused']} reused local state")
    print(f"  equal to an atomic read at the end of the listing: {totals['at_end']}")
    print(f"  equal to an atomic read earlier in the listing: {totals['earlier']}")
    print(f"  equal to no atomic read (not expressible in ownership.qnt): {totals['hidden']}")
    if hidden:
        print(f"  example: {json.dumps(hidden)}")
    print(f"replays stopped at a claim landing after its sender died: {totals['late_claims']}")
    if q.returncode or f"{len(traces)} passing" not in log:
        print(log[-3000:])
        sys.exit("ownership.qnt rejected a replayed storage trace")
    print("ownership.qnt accepted every replayed step.")
    # Negative control: a storage state that disagrees must be rejected. Claim the
    # history of a trace's last state is wrong and expect the replay to fail.
    r = Replay(last_states).run()
    wrong = dict(r.steps[-1][1], version=r.steps[-1][1]["version"] + 1)
    r.steps[-1] = (r.steps[-1][0], wrong)
    bad_spec = work / "rejected.qnt"
    bad_spec.write_text('module rejected {\n  import ownership.* from "./ownership"\n' + AGREE + to_test("trace", r) + "\n}\n")
    q = subprocess.run(["quint", "test", str(bad_spec), "--max-samples=1", "--seed=1", "--verbosity=1"],
                       cwd=work, capture_output=True, text=True, timeout=600)
    if q.returncode == 0:
        sys.exit("negative control: the replay accepted a disagreeing state")
    print("Negative control: the replay rejected a disagreeing state.")


if __name__ == "__main__":
    main()
