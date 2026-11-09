#!/usr/bin/env python3
# A polite restart: SIGTERM with calls in flight. And two lives on one data directory. And 2 MB bodies beside small calls.
import collections, os, signal, sys, threading, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ub import *
r = run_from_env(); r.fresh_tokens()
rid = sys.argv[1]
p = r.path("tally", "Tally", rid)
if not r.alive():
    print("start", r.start_node())
print("open", r.call("ann", "POST", p + "/App.open", {"label": "term"}, key=rid + "-o").status)
L = threading.Lock(); stop = threading.Event(); acked = {}; seen = collections.Counter()
def go(t):
    i = 0
    while not stop.is_set():
        k = f"{rid}-{t}-{i}"; i += 1
        while True:
            a = r.call("ann", "POST", p + "/App.bump", {}, key=k, timeout=60)
            with L: seen[a.status or a.err.split(":")[0]] += 1
            if a.status == 200:
                with L: acked[k] = a.json()["position"]
                break
            if stop.is_set() and a.status is None and not r.alive():
                time.sleep(0.5)
            time.sleep(0.3)
ts = [threading.Thread(target=go, args=(t,), daemon=True) for t in range(4)]
[t.start() for t in ts]
time.sleep(3)
print("SIGTERM with", len(acked), "acked")
t0 = time.time()
os.kill(r.pid, signal.SIGTERM)
for _ in range(100):
    if not r.alive(): break
    time.sleep(0.1)
print(f"the process {'ended' if not r.alive() else 'still runs'} after {time.time()-t0:.1f}s; log:", [l[:160] for l in r.log_tail(3)])
if r.alive():
    time.sleep(5)
    print(" alive 5 s later:", r.alive())
    os.kill(r.pid, signal.SIGKILL); time.sleep(0.3)
print("start", r.start_node())
time.sleep(3)
stop.set(); [t.join(timeout=60) for t in ts]
print("answers", dict(seen))
g = r.call("ann", "GET", p); c = g.json()["fields"]["count"]
print(f"acked {len(acked)}, count {c}, {'ok' if c == len(acked) else 'WRONG'}")
# two lives on one directory: a restart while the old process still runs
print("--- a second process, same --node, same --data, while the first runs")
log2 = f"{r.dir}/out/node-twin.log"
twin = Run(r.dir, port=r.port + 2)
old_pid = r.pid
ms = twin.start_node(log=log2)
print("twin up in", ms, "ms; old alive", r.alive())
for i in range(3):
    time.sleep(2)
    a = r.call("ann", "POST", p + "/App.bump", {}, key=f"{rid}-old{i}", timeout=30)
    b = twin.call("ann", "POST", p + "/App.bump", {}, key=f"{rid}-new{i}", timeout=30)
    print(f" old: {str(a)[:120]}\n twin: {str(b)[:120]}")
print("old alive", r.alive(), "twin alive", twin.alive())
print("old log", [l[:200] for l in r.log_tail(2)]); print("twin log", open(log2).read()[-300:])
g = twin.call("ann", "GET", p); print("read on twin", str(g)[:300])
g2 = r.call("ann", "GET", p); print("read on old", str(g2)[:300])
os.kill(twin.pid, signal.SIGKILL); twin.reap()
r.state = json.load(open(r.statef)); r.pid = old_pid
if r.alive():
    os.kill(old_pid, signal.SIGKILL)
    time.sleep(0.3)
print("start", r.start_node())
g = r.call("ann", "GET", p); print("read", str(g)[:300])
