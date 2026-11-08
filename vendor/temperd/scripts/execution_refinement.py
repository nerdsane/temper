#!/usr/bin/env python3
"""Replay simulated execution_flow.qnt traces through ownership.qnt.

Model 2 has two actors, each with its own owner and epochs. ownership.qnt has one
actor. So each trace is replayed twice, once per actor, and the two models must agree
on the owner, epochs, stored histories, messages and local history after each step
that touches that actor, with all six ownership invariants holding.

A message maps to an operation of its target actor. Model 2's messages are not tied to
a node until one handles them, so `invoke` and `handle` are replayed together. Model 2
lets any node claim at any moment, which the replay reaches by letting the owner's lease
lapse, as the storage replay does. Crashing a node maps to `crash` and `start`. A replay
stops at the first claim past ownership.qnt's three epochs.
"""

import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
OWNERSHIP_MAX_EPOCH = 3
NODES = (1, 2)
# A message's operation in its target actor's replay.
OPS = {1: {1: 1, 4: 2}, 2: {2: 1, 3: 2}}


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


def is_empty(inst):
    return inst["phase"] == "none"


class Replay:
    """Turns one actor's view of a trace into ownership actions."""

    def __init__(self, states, actor):
        self.states = states
        self.actor = actor
        self.ops = OPS[actor]
        self.lease = {1: 2, 2: 2}
        self.steps = []  # (actions, expected state)
        self.counts = {}

    def note(self, name):
        self.counts[name] = self.counts.get(name, 0) + 1

    def claim(self, n, prev):
        """Reach the claim: n needs a live lease, and another owner's must have lapsed."""
        acts = []
        if self.lease[n] == 0:
            acts += [f"crash({n})", f"start({n})"]
            self.lease[n] = 2
        owner = prev["owner"][self.actor]
        if owner not in (0, n):
            while self.lease[owner] > 0:
                acts.append(f"renew({n})")
                self.lease[n] = 2
                acts.append("tick")
                self.lease = {m: max(0, v - 1) for m, v in self.lease.items()}
        return acts + [f"readClaim({n})", f"claimCAS({n})", f"claimResponse({n})"]

    def node_step(self, n, was, now, prev, cur):
        """Actions for one node's instance of this actor changing between two states."""
        a = self.actor
        if is_empty(now) and not is_empty(was):
            if was["checkPhase"] == 2 and not was["checkOK"]:
                self.note("failed checks")
                return [f"checkResponse({n})"]
            self.note("crashes")
            self.lease[n] = 2
            return [f"crash({n})", f"start({n})"]
        if was["phase"] == "claimed" and now["phase"] == "active":
            self.note("restores")
            return [f"restore({n})"]
        if not was["snap"] and now["snap"]:
            self.note("snapshots")
            return [f"uploadComplete({now['epoch']})"]
        if now["shipped"] > was["shipped"] and was["phase"] == now["phase"]:
            self.note("uploads started")
            return [f"uploadStart({n})"]
        if now["durable"] > was["durable"] and was["phase"] == now["phase"]:
            self.note("uploads landed")
            return [f"uploadComplete({now['epoch']})"]
        if len(now["local"]) > len(was["local"]) and was["phase"] == now["phase"]:
            k = now["local"][-1]
            self.note("handled")
            return [f"invoke({n}, {self.ops[k]}, true)", f"handle({n}, {self.ops[k]})"]
        if was["checkPhase"] == 0 and now["checkPhase"] == 1:
            self.note("checks")
            return [f"checkStart({n})"]
        if was["checkPhase"] == 1 and now["checkPhase"] == 2:
            return [f"checkRead({n})"]
        if was["checkPhase"] == 2 and now["checkPhase"] == 0:
            released = [self.ops[t["msg"]] for t in was["batch"]]
            self.note("released")
            return [f"checkResponse({n})"] + [f"release({n}, {i}, false)" for i in released] + [f"finishCheck({n})"]
        raise ValueError(f"actor {a} node {n}: unmapped change from {was} to {now}")

    def run(self):
        a = self.actor
        for t in range(1, len(self.states)):
            prev, cur = self.states[t - 1], self.states[t]
            if cur["epoch"][a] > OWNERSHIP_MAX_EPOCH:
                break
            acts = []
            for n in NODES:
                was, now = prev["insts"][(n, a)], cur["insts"][(n, a)]
                if was == now:
                    continue
                if cur["epoch"][a] > prev["epoch"][a] and is_empty(was):
                    self.note("claims")
                    acts += self.claim(n, prev)
                    continue
                acts += self.node_step(n, was, now, prev, cur)
            if acts:
                self.steps.append((acts, cur))
        return self


def view(a, ids):
    return json.dumps([OPS[a][k] for k in ids])


def expectation(a, st):
    epochs = (1, 2, 3)
    hist = ", ".join(f"{e} -> {view(a, st['store'][(a, e)]['hist'])}" for e in epochs)
    first = ", ".join(str(e) for e in epochs if st["store"][(a, e)]["snap"])
    rows = []
    for k, i in OPS[a].items():
        m = st["msgs"][k]
        status = 2 if m["status"] in ("held", "failed") else 3 if m["status"] == "released" else 0
        rows.append(f"{i} -> ({status}, {view(a, m['view'])})")
    local = []
    for n in NODES:
        inst = st["insts"][(n, a)]
        local += [view(a, inst["local"]), "true" if inst["phase"] == "active" else "false"]
    return (f"agree({st['owner'][a]}, {st['epoch'][a]}, Map({hist}), Set({first}), "
            f"Map({', '.join(rows)}), {', '.join(local)})")


AGREE = """  // The replayed ownership state must match Model 2's state for this actor. Local
  // history is compared only where the actor is loaded and restored in Model 2.
  def agree(o: int, e: int, h: int -> List[int], first: Set[int], ops: int -> (int, List[int]),
      l1: List[int], a1: bool, l2: List[int], a2: bool): bool = all {
    s.owner == o, s.epoch == e, s.version == e,
    Set(1, 2, 3).forall(x => s.epochs.get(x).snapshot == first.contains(x)),
    Set(1, 2, 3).forall(x => first.contains(x) implies s.epochs.get(x).history == h.get(x)),
    Set(1, 2).forall(i => s.ops.get(i).status == ops.get(i)._1
      and (ops.get(i)._1 == 0 or s.ops.get(i).view == ops.get(i)._2)),
    a1 implies (s.nodes.get(1).phase == 4 and s.nodes.get(1).local == l1),
    a2 implies (s.nodes.get(2).phase == 4 and s.nodes.get(2).local == l2),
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
        current.append(f".expect({expectation(replay.actor, st)})")
    parts.append(current)
    lines = []
    for i, part in enumerate(parts):
        lines.append(f"  run {name}Part{i} = {part[0]}")
        lines.extend(f"    {x}" for x in part[1:])
    chain = ".then(".join(f"{name}Part{i}" for i in range(len(parts))) + ")" * (len(parts) - 1)
    lines.append(f"  run {name}Test = {chain}")
    return "\n".join(lines)


BATCH = 60


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--traces", type=int, default=200)
    p.add_argument("--steps", type=int, default=60)
    p.add_argument("--seed", type=int, default=31)
    p.add_argument("--out", type=Path, default=ROOT / "target" / "execution-refinement")
    a = p.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="run-", dir=a.out)).resolve()
    subprocess.run(
        ["quint", "run", "models/execution_flow.qnt", "--step=simStep", "--invariant=safety",
         f"--seed={a.seed}", "--backend=rust", f"--max-steps={a.steps}", f"--n-traces={a.traces}",
         f"--max-samples={a.traces}", f"--out-itf={work}/t-{{seq}}.itf.json", "--verbosity=0"],
        cwd=ROOT, check=True, capture_output=True, text=True, timeout=3000,
    )
    traces = sorted(work.glob("t-*.itf.json"))
    if len(traces) != a.traces:
        sys.exit(f"expected {a.traces} traces, got {len(traces)}")
    tests, steps, totals, last = [], 0, {}, None
    for k, path in enumerate(traces):
        states = [plain(s["s"]) for s in json.loads(path.read_text())["states"]]
        for actor in (1, 2):
            r = Replay(states, actor).run()
            steps += len(r.steps)
            for name, n in r.counts.items():
                totals[name] = totals.get(name, 0) + n
            if r.steps:
                tests.append(to_test(f"trace{k}actor{actor}", r))
                last = r
    (work / "ownership.qnt").write_text((ROOT / "models" / "ownership.qnt").read_text())
    print(f"Artifacts: {work}")
    print(f"traces: {len(traces)}, actor replays: {len(tests)}, steps replayed: {steps}")
    print("reached: " + ", ".join(f"{n} {name}" for name, n in sorted(totals.items())))
    # Quint's time grows faster than the number of tests in a file, so this runs in batches.
    for start in range(0, len(tests), BATCH):
        batch = tests[start:start + BATCH]
        spec = work / f"replay{start}.qnt"
        spec.write_text(f'module replay{start} {{\n  import ownership.* from "./ownership"\n' + AGREE + "\n".join(batch) + "\n}\n")
        q = subprocess.run(["quint", "test", str(spec), "--max-samples=1", "--seed=1", "--verbosity=1"],
                           cwd=work, capture_output=True, text=True, timeout=3000)
        log = q.stdout + q.stderr
        (work / f"quint{start}.log").write_text(log)
        if q.returncode or f"{len(batch)} passing" not in log:
            print(log[-3000:])
            sys.exit("ownership.qnt rejected a replayed Model 2 trace")
        print(f"  accepted replays {start} to {start + len(batch) - 1}", flush=True)
    print("ownership.qnt accepted every replayed step.")
    # Negative control: a state that disagrees must be rejected.
    acts, st = last.steps[-1]
    wrong = dict(st, epoch={**st["epoch"], last.actor: st["epoch"][last.actor] + 1})
    last.steps[-1] = (acts, wrong)
    bad = work / "rejected.qnt"
    bad.write_text('module rejected {\n  import ownership.* from "./ownership"\n' + AGREE + to_test("trace", last) + "\n}\n")
    q = subprocess.run(["quint", "test", str(bad), "--max-samples=1", "--seed=1", "--verbosity=1"],
                       cwd=work, capture_output=True, text=True, timeout=600)
    if q.returncode == 0:
        sys.exit("negative control: the replay accepted a disagreeing state")
    print("Negative control: the replay rejected a disagreeing state.")


if __name__ == "__main__":
    main()
