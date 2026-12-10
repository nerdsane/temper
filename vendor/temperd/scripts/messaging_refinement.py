#!/usr/bin/env python3
"""Model 3: replay simulated messaging.qnt traces through ownership.qnt and execution.qnt.

Model 1 leans on the layers below for two things: a claim is one ownership allows, and a refused
message never started a handler. So each trace is replayed twice.

Through ownership.qnt, once per trace. Each change of the record and each claim, eviction, give-up,
handler start and release becomes ownership's own steps, and the two models must agree on the owner,
the epoch, each node's loaded actor and each message after each step, with ownership's six invariants
holding. A copy of ownership.qnt gets Model 1's three nodes and its cap on epochs.

Through execution.qnt, once per receiving node. execution.qnt is one node's view, so a claim on
another node is its `steal`. A refusal must be its `claimRouted`, `noRoom` or a stopped node's
`accept`, and each attempt must have the status Model 1 gives it. A copy of execution.qnt gets a
single actor, and enough room for every attempt.

Model 1 allows more than Execution does in three ways, on purpose, because more freedom in the model
means a stronger check of Messaging's rules: a second handler can start before the first ends, messages
in a mailbox can start in any order, and an attempt can wait while another for the same actor gets
refused. execution.qnt cannot express those, so a node's replay stops at the first one, and this
script counts them by reason. Ownership's replay has no such limit, and any other mismatch fails.

Negative controls: a trace from Model 1 with a rule removed must be rejected by the layer the rule
stands for, and an expected state that disagrees must be rejected.

    python3 scripts/messaging_refinement.py [--traces N] [--steps N] [--seed N]
"""

import argparse
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from gate_jobs import cores, in_parallel

ROOT = Path(__file__).resolve().parents[1]
NODES = (1, 2, 3)
LOOP_CAP = 7
BATCH = 60
# Attempts come first, and background messages after.
FIRST_BACKGROUND = 2 * LOOP_CAP + 1
BACKGROUND_COUNT = 8
OWNERSHIP_EDITS = {"NODES": "Set(1, 2, 3)", "MAX_EPOCH": "6"}
EXECUTION_EDITS = {"ACTORS": "Set(1)", "MSGS": f"1.to({FIRST_BACKGROUND + BACKGROUND_COUNT})", "MAILBOX_LIMIT": "40",
                   "MAX_EPOCH": "6", "MAX_STEALS": "6", "LOG_LIMIT": "1000"}
# (rule removed, property to search for, the layer that must reject it)
BROKEN = [
    ("RESEND_AFTER_BREAK", "atMostOnce", "ownership"),
    ("ACCEPT_ANYWHERE", "ranOnOwner", "ownership"),
    ("GIVE_UP_BLIND", "recordOutlivesHolder", "ownership"),
    ("REFUSE_AFTER_START", "refusedNeverRan", "execution"),
]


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


def changes(prev, cur):
    return [(key, prev["attempts"][key], cur["attempts"][key]) for key in cur["attempts"]
            if prev["attempts"][key] != cur["attempts"][key]]


class Ownership:
    """Turns one trace into ownership steps."""

    def __init__(self):
        self.lease = {n: 2 for n in NODES}
        self.steps = []
        self.released = set()
        self.local = {n: 0 for n in NODES}
        self.durable = {n: 0 for n in NODES}
        self.counts = {}

    def note(self, name):
        self.counts[name] = self.counts.get(name, 0) + 1

    def run_out(self, n, cur):
        """Tick until n's lease is out, renewing each node Model 1 still gives a lease."""
        acts = []
        while self.lease[n] > 0:
            for q in NODES:
                if q != n and cur["leased"][q] and self.lease[q] > 0:
                    acts.append(f"renew({q})")
                    self.lease[q] = 2
            acts.append("tick")
            self.lease = {q: max(0, v - 1) for q, v in self.lease.items()}
        return acts

    def claim(self, n, epoch):
        self.note("claims")
        self.local[n] = self.durable[n] = 0
        return [f"readClaim({n})", f"claimCAS({n})", f"claimResponse({n})", f"restore({n})", f"uploadComplete({epoch})"]

    def step(self, prev, cur):
        acts = []
        for n in NODES:
            if prev["up"][n] and not cur["up"][n]:
                self.note("crashes")
                acts.append(f"crash({n})")
                acts += self.run_out(n, cur)
            elif not prev["up"][n] and cur["up"][n]:
                acts.append(f"start({n})")
                self.lease[n] = 2
            elif prev["leased"][n] and not cur["leased"][n]:
                self.note("lapses")
                acts += self.run_out(n, cur)
        for n in NODES:
            was, now = prev["holds"][n], cur["holds"][n]
            # A crash has already taken what the node held.
            if now == was or not cur["up"][n]:
                continue
            if now != 0:
                acts += self.claim(n, now)
            elif prev["owner"] == n and prev["epoch"] == was:
                self.note("evictions")
                if self.local[n] > self.durable[n]:
                    acts += [f"uploadStart({n})", f"uploadComplete({was})"]
                acts.append(f"evict({n})")
            else:
                self.note("fences")
                acts += [f"checkStart({n})", f"checkRead({n})", f"checkResponse({n})"]
        if prev["owner"] != 0 and cur["owner"] == 0:
            self.note("give-ups")
            acts.append(f"giveUp({prev['owner']})")
        for (m, a), x, y in changes(prev, cur):
            if x["st"] != "run" and y["st"] == "run":
                self.note("handlers")
                acts += [f"invoke({y['node']}, {m}, true)", f"handle({y['node']}, {m})"]
                self.local[y["node"]] += 1
            elif x["st"] == "held" and y["st"] == "reply":
                self.note("releases")
                n = y["node"]
                if self.local[n] > self.durable[n]:
                    acts += [f"uploadStart({n})", f"uploadComplete({y['epoch']})"]
                    self.durable[n] = self.local[n]
                acts += [f"checkStart({n})", f"checkRead({n})", f"checkResponse({n})", f"release({n}, {m}, false)", f"finishCheck({n})"]
                self.released.add(m)
        if acts:
            self.steps.append((acts, self.expectation(cur)))

    def expectation(self, st):
        handled = ", ".join(f"{m} -> {st['handled'][m]}" for m in (1, 2))
        holds = ", ".join(f"{n} -> {st['holds'][n]}" for n in NODES)
        released = ", ".join(str(m) for m in sorted(self.released))
        return f"agree({st['owner']}, {st['epoch']}, Map({handled}), Map({holds}), Set({released}))"


OWNERSHIP_AGREE = """  // The replayed state must match Model 1's record, each node's loaded actor and each message.
  def agree(o: int, e: int, handled: int -> int, holds: int -> int, released: Set[int]): bool = all {
    s.owner == o, s.epoch == e,
    OPS.forall(i => (s.ops.get(i).status >= 2) == (handled.get(i) >= 1)),
    OPS.forall(i => (s.ops.get(i).status == 3) == released.contains(i)),
    NODES.forall(n => if (holds.get(n) != 0) active(n) and s.nodes.get(n).epoch == holds.get(n) else not(active(n))),
    safety,
  }
"""


class Stop(Exception):
    """A step of Model 1 that execution.qnt cannot express on purpose."""


def attempt_id(m, a):
    return (m - 1) * LOOP_CAP + a


class Execution:
    """Turns one trace into execution steps on node n."""

    def __init__(self, n):
        self.n = n
        self.steps = []
        self.box = []
        self.cur = None
        self.gate = []
        self.accepted = set()
        self.stage = "unloaded"
        self.stopped = False
        self.zombie = False
        self.background = FIRST_BACKGROUND
        self.saved = 0
        self.shipped = 0
        self.counts = {}
        self.stop = None

    def note(self, name):
        self.counts[name] = self.counts.get(name, 0) + 1

    def accept(self, i):
        if i in self.accepted:
            return []
        self.accepted.add(i)
        if self.stopped:
            return [f"accept({i}, true, false)"]
        self.box.append(i)
        if self.stage == "unloaded":
            self.stage = "waiting"
        return [f"accept({i}, true, false)"]

    def only(self, i):
        if self.box != [i]:
            raise Stop("a refusal shared with a waiting message")

    def load(self):
        self.stage = "ready"
        self.saved = self.shipped = 0
        return ["beginLoad(1)", "claimWon(1)", "restored(1)", "snapshotLand(1)", "built(1)"]

    def claim(self):
        """This node claims. With nothing waiting it is another sender's message, or a timer."""
        if self.box:
            return self.load()
        if self.background >= FIRST_BACKGROUND + BACKGROUND_COUNT:
            raise Stop("more claims than background messages")
        b = self.background
        self.background += 1
        self.accepted.add(b)
        self.stage = "waiting"
        return ([f"accept({b}, false, false)"] + self.load() +
                ["startHandler(1)", "returnOk(1)", "commit(1)", "checkStart(1)", "checkRead(1)", "checkResponse(1)"])

    def fence(self, cur):
        acts = ["leaseStop"]
        if self.cur is not None:
            self.zombie = True
        self.box, self.gate, self.cur = [], [], None
        self.stage = "unloaded"
        self.stopped = True
        if self.zombie:
            acts.append("zombieGone(1)")
            self.zombie = False
        if cur["leased"][self.n]:
            acts.append("rejoin")
            self.stopped = False
        return acts

    def refused(self, why, i, x):
        self.note(f"refused {why}")
        # Turned away at the authorizer. Neither reason changes what the lower models hold, and the limit
        # this replay gives the mailbox is too high to fill, so they take no step here.
        if why in ("full", "hook"):
            return []
        if why == "moved":
            acts = self.accept(i)
            self.only(i)
            self.box, self.stage = [], "unloaded"
            return acts + ["beginLoad(1)", "claimRouted(1)"]
        if x["st"] == "wire" and why == "fenced":
            # This node's lease is gone, and it holds nothing.
            acts = []
            if not self.stopped:
                if self.box and self.box != [i]:
                    raise Stop("a refusal shared with a waiting message")
                acts = self.fence_for_lease()
            return acts + self.accept(i)
        acts = self.accept(i)
        self.only(i)
        self.box, self.stage = [], "unloaded"
        return acts + ["noRoom(1)"]

    def fence_for_lease(self):
        self.box, self.gate, self.cur = [], [], None
        self.stage = "unloaded"
        self.stopped = True
        return ["leaseStop"]

    def attempt(self, m, a, x, y, prev, cur):
        i = attempt_id(m, a)
        was, now = x["st"], y["st"]
        if now == "box":
            acts = self.accept(i)
            if prev["holds"][self.n] == 0 and cur["holds"][self.n] != 0:
                self.note("claims with a message")
                acts += self.load()
            return acts
        if now == "giving" or now == "roomwait" and was == "wire":
            return self.accept(i)
        if now == "refused" and was != "box" and not (was in ("run", "held")):
            return self.refused(y["why"], i, x)
        if now == "run":
            if self.cur is not None:
                raise Stop("a second handler before the first ended")
            if not self.box or self.box[0] != i:
                raise Stop("a message started out of mailbox order")
            self.box.pop(0)
            self.cur = i
            self.note("handlers")
            return ["startHandler(1)"]
        if now == "held":
            self.cur = None
            self.gate.append(i)
            self.saved += 2
            return ["handlerWrite(1)", "handlerWrite(1)", "returnOk(1)", "commit(1)"]
        if now == "reply":
            if i not in self.gate:
                return []
            if self.gate[0] != i:
                raise Stop("a reply released out of order")
            acts = []
            if self.saved > self.shipped:
                acts += ["captureStart(1)", "captureDone(1)", "uploadLand(1)"]
                self.shipped = self.saved
            self.gate = []
            self.note("releases")
            return acts + ["checkStart(1)", "checkRead(1)", "checkResponse(1)"]
        if now == "gone" and was == "wire" and i in self.accepted:
            raise Stop("a frame dropped after it reached a mailbox")
        return []

    def status(self, st):
        """What each attempt on this node must be in execution.qnt."""
        table = {"box": "queued", "giving": "queued", "roomwait": "queued", "run": "running", "held": "held",
                 "reply": "released", "unknown": "error", "refused": "refused"}
        rows = []
        for (m, a), x in st["attempts"].items():
            i = attempt_id(m, a)
            if x["node"] != self.n or i not in self.accepted or x["st"] == "gone":
                continue
            want = "queued" if x["st"] == "wire" else table[x["st"]]
            # A released ticket can go out with an earlier one's check.
            if x["st"] == "held" and i not in self.gate:
                want = "released"
            rows.append(f'{i} -> "{want}"')
        return rows

    def step(self, prev, cur):
        n = self.n
        acts = []
        if prev["up"][n] and not cur["up"][n]:
            self.note("crashes")
            self.box, self.gate, self.cur, self.accepted = [], [], None, set()
            self.stage, self.stopped, self.zombie = "unloaded", False, False
            self.steps.append((["crash"], self.expectation(cur)))
            return
        epoch_up = cur["epoch"] > prev["epoch"]
        was, now = prev["holds"][n], cur["holds"][n]
        here = [c for c in changes(prev, cur) if c[2]["node"] == n]
        if was != 0 and now == 0:
            if prev["owner"] == n and prev["epoch"] == was:
                self.note("evictions")
                if self.box or self.gate or self.cur is not None:
                    raise Stop("an eviction with work Model 1 did not count")
                self.stage = "unloaded"
                acts += ["closeStart(1)", "closeFinish(1)"]
            else:
                self.note("fences")
                acts += self.fence(cur)
        elif was == 0 and now != 0 and not any(c[2]["st"] == "box" for c in here):
            self.note("claims with no message")
            acts += self.claim()
        elif epoch_up and now == was:
            acts.append("steal(1)")
        if not (was != 0 and now == 0):
            for (m, a), x, y in here:
                acts += self.attempt(m, a, x, y, prev, cur)
        if acts:
            self.steps.append((acts, self.expectation(cur)))

    def expectation(self, st):
        rows = self.status(st)
        return f"agree({st['epoch']}, {'true' if st['holds'][self.n] != 0 else 'false'}, Map({', '.join(rows)}))"


EXECUTION_AGREE = """  // Each attempt must have the status Model 1 gives it, and a refused one must have run no handler.
  def agree(claims: int, ready: bool, st: int -> str): bool = all {
    s.owner.get(1) == claims,
    (x(1).stage == "ready") == ready,
    st.keys().forall(i => m(i).status == st.get(i)),
    st.keys().forall(i => st.get(i) != "refused" or m(i).ran == 0),
    safety,
  }
"""


def to_test(name, steps, opening, part_size=12):
    # The evaluator limits nesting depth, so long chains become short named parts.
    parts, current = [], [opening[0]] + [f".then({a})" for a in opening[1:]]
    count = 0
    for acts, expect in steps:
        for a in acts:
            if count >= part_size:
                parts.append(current)
                current, count = [a], 0
            else:
                current.append(f".then({a})")
            count += 1
        current.append(f".expect({expect})")
    parts.append(current)
    lines = []
    for i, part in enumerate(parts):
        lines.append(f"  run {name}Part{i} = {part[0]}")
        lines.extend(f"    {x}" for x in part[1:])
    chain = ".then(".join(f"{name}Part{i}" for i in range(len(parts))) + ")" * (len(parts) - 1)
    lines.append(f"  run {name}Test = {chain}")
    return "\n".join(lines)


OWN_OPENING = ["init", "start(1)", "start(2)", "start(3)"]


def edited(path, edits, extra=None):
    text = path.read_text()
    for name, value in edits.items():
        text, n = re.subn(rf"pure val {name} = [^\n]+", f"pure val {name} = {value}", text)
        if n != 1:
            sys.exit(f"{path.name}: expected one line for {name}, found {n}")
    if extra:
        text = extra(text)
    return text


def write_models(work):
    (work / "ownership.qnt").write_text(edited(ROOT / "models" / "ownership.qnt", OWNERSHIP_EDITS))

    def one_actor(text):
        text, n = re.subn(r"pure def actorOf\(m: int\): int = [^\n]+", "pure def actorOf(m: int): int = 1", text)
        if n != 1:
            sys.exit("execution.qnt: expected one actorOf")
        return text
    (work / "execution.qnt").write_text(edited(ROOT / "models" / "execution.qnt", EXECUTION_EDITS, one_actor))


def replay_trace(states):
    own = Ownership()
    nodes = {n: Execution(n) for n in NODES}
    for t in range(1, len(states)):
        own.step(states[t - 1], states[t])
        for n, e in nodes.items():
            if e.stop:
                continue
            try:
                e.step(states[t - 1], states[t])
            except Stop as why:
                e.stop = str(why)
    return own, nodes


def quint_test(work, module, layer, agree, tests):
    spec = work / f"{module}.qnt"
    spec.write_text(f'module {module} {{\n  import {layer}.* from "./{layer}"\n' + agree + "\n".join(tests) + "\n}\n")
    with cores(1):
        q = subprocess.run(["quint", "test", str(spec), "--max-samples=1", "--seed=1", "--verbosity=1"],
                           cwd=work, capture_output=True, text=True, timeout=3000)
    log = q.stdout + q.stderr
    (work / f"{module}.log").write_text(log)
    return q.returncode, log


def run_batches(work, layer, agree, tests):
    # Quint's time grows faster than the number of tests in a file, so this runs in batches.
    def one(start):
        batch = tests[start:start + BATCH]
        code, log = quint_test(work, f"replay{layer}{start}", layer, agree, batch)
        if code or f"{len(batch)} passing" not in log:
            print(log[-3000:])
            sys.exit(f"{layer}.qnt rejected a replayed Model 1 trace")
        return f"  {layer}: accepted replays {start} to {start + len(batch) - 1}"

    for line in in_parallel(one, range(0, len(tests), BATCH)):
        print(line, flush=True)


def controls(a, work, last_own):
    """A trace that broke a rule must be rejected by the layer below."""
    def control(broken):
        rule, prop, layer = broken
        out = work / f"broken-{rule}.itf.json"
        with cores(1):
            r = subprocess.run(
                ["quint", "run", "models/messaging.qnt", f"--init=init_{rule}", "--step=simStep", f"--invariant={prop}",
                 f"--seed={a.seed}", "--backend=rust", "--max-steps=100", "--max-samples=20000", f"--out-itf={out}", "--verbosity=0"],
                cwd=ROOT, capture_output=True, text=True, timeout=1800)
        if r.returncode == 0 or not out.exists():
            sys.exit(f"control {rule}: search found no violation of {prop}")
        states = [plain(s["s"]) for s in json.loads(out.read_text())["states"]]
        own, nodes = replay_trace(states)
        if layer == "ownership":
            tests = [to_test("broken", own.steps, OWN_OPENING)]
            code, _ = quint_test(work, f"broken{rule}", "ownership", OWNERSHIP_AGREE, tests)
        else:
            tests = [to_test(f"node{n}", e.steps, ["init"]) for n, e in nodes.items() if e.steps]
            code, _ = quint_test(work, f"broken{rule}", "execution", EXECUTION_AGREE, tests)
        if code == 0:
            sys.exit(f"control {rule}: {layer}.qnt accepted a trace with the rule removed")
        return f"Negative control: {layer}.qnt rejected a trace of {rule}."

    for line in in_parallel(control, BROKEN):
        print(line, flush=True)
    acts, expect = last_own.steps[-1]
    wrong = re.sub(r"agree\((\d+), (\d+),", lambda g: f"agree({g.group(1)}, {int(g.group(2)) + 1},", expect)
    last_own.steps[-1] = (acts, wrong)
    code, _ = quint_test(work, "brokenstate", "ownership", OWNERSHIP_AGREE, [to_test("trace", last_own.steps, OWN_OPENING)])
    if code == 0:
        sys.exit("negative control: the replay accepted a disagreeing state")
    print("Negative control: the replay rejected a disagreeing state.", flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--traces", type=int, default=200)
    p.add_argument("--steps", type=int, default=100)
    p.add_argument("--seed", type=int, default=41)
    p.add_argument("--out", type=Path, default=ROOT / "target" / "messaging-refinement")
    a = p.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="run-", dir=a.out)).resolve()
    write_models(work)
    with cores(1):
        subprocess.run(
            ["quint", "run", "models/messaging.qnt", "--step=simStep", "--invariant=safety",
             f"--seed={a.seed}", "--backend=rust", f"--max-steps={a.steps}", f"--n-traces={a.traces}",
             f"--max-samples={a.traces}", f"--out-itf={work}/t-{{seq}}.itf.json", "--verbosity=0"],
            cwd=ROOT, check=True, capture_output=True, text=True, timeout=3000)
    traces = sorted(work.glob("t-*.itf.json"))
    if len(traces) != a.traces:
        sys.exit(f"expected {a.traces} traces, got {len(traces)}")
    own_tests, exec_tests, own_steps, exec_steps = [], [], 0, 0
    own_totals, exec_totals, stops, last_own = {}, {}, {}, None
    finished_nodes = stopped_nodes = 0
    for k, path in enumerate(traces):
        states = [plain(s["s"]) for s in json.loads(path.read_text())["states"]]
        own, nodes = replay_trace(states)
        own_steps += len(own.steps)
        for name, c in own.counts.items():
            own_totals[name] = own_totals.get(name, 0) + c
        if own.steps:
            own_tests.append(to_test(f"trace{k}", own.steps, OWN_OPENING))
            last_own = own
        for n, e in nodes.items():
            exec_steps += len(e.steps)
            for name, c in e.counts.items():
                exec_totals[name] = exec_totals.get(name, 0) + c
            if e.stop:
                stopped_nodes += 1
                stops[e.stop] = stops.get(e.stop, 0) + 1
            elif e.steps:
                finished_nodes += 1
            if e.steps:
                exec_tests.append(to_test(f"trace{k}node{n}", e.steps, ["init"]))
    print(f"Artifacts: {work}")
    print(f"traces: {len(traces)}. ownership: {len(own_tests)} replays, {own_steps} steps. "
          f"execution: {len(exec_tests)} node replays, {exec_steps} steps.")
    print("ownership reached: " + ", ".join(f"{c} {name}" for name, c in sorted(own_totals.items())))
    print("execution reached: " + ", ".join(f"{c} {name}" for name, c in sorted(exec_totals.items())))
    print(f"execution replays that ran to the end: {finished_nodes}. stopped early: {stopped_nodes}: "
          + ", ".join(f"{c} at {why}" for why, c in sorted(stops.items())))
    needed = ("claims", "evictions", "give-ups", "fences", "handlers", "releases")
    missing = [name for name in needed if not own_totals.get(name)]
    if missing:
        sys.exit(f"the traces reached none of: {missing}")
    run_batches(work, "ownership", OWNERSHIP_AGREE, own_tests)
    run_batches(work, "execution", EXECUTION_AGREE, exec_tests)
    print("ownership.qnt and execution.qnt accepted every replayed step.")
    controls(a, work, last_own)


if __name__ == "__main__":
    main()
