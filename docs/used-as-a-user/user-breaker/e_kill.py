#!/usr/bin/env python3
# kill -9 in the middle of requests: each bump retried with its own key until it gets an answer. Done once each?
import collections, os, random, sys, threading, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ub import *
r = run_from_env(); r.fresh_tokens()
rid = sys.argv[1]; threads = int(sys.argv[2]); each = int(sys.argv[3]); kills = int(sys.argv[4]); seed = int(sys.argv[5]) if len(sys.argv) > 5 else 1
random.seed(seed)
if not r.alive():
    print("start", r.start_node())
p = r.path("tally", "Tally", rid)
print("open", r.call("ann", "POST", p + "/App.open", {"label": "kill"}, key=rid + "-open"))
L = threading.Lock()
seen = collections.Counter(); acked = {}; samples = {}; tries = collections.Counter(); answers = collections.defaultdict(list)
stop = threading.Event()
def go(t):
    for i in range(each):
        k = f"{rid}-{t}-{i}"
        while True:
            a = r.call("ann", "POST", p + "/App.bump", {}, key=k, timeout=120)
            with L:
                tries[k] += 1
                sig = (a.status, (a.err or "").split(":")[0] if a.err else (a.json() or {}).get("code") if a.status != 200 else "")
                seen[sig] += 1
                samples.setdefault(sig, repr(a)[:300])
            if a.status == 200:
                with L:
                    answers[k].append(a.json()["position"]); acked[k] = a.json()["position"]
                break
            time.sleep(0.2 + random.random() * 0.3)
ts = [threading.Thread(target=go, args=(t,)) for t in range(threads)]
[t.start() for t in ts]
down_for = []
for k in range(kills):
    time.sleep(random.uniform(1.0, 6.0))
    with L:
        have = len(acked)
    r.kill9()
    t0 = time.time()
    time.sleep(random.uniform(0, 1.5))
    ms = r.start_node()
    starts = 1
    while ms is None and starts < 12:
        print(f"kill {k}: the node did not start, try {starts}: ", r.log_tail(1)[-1][:200], flush=True)
        time.sleep(1)
        ms = r.start_node(); starts += 1
    down_for.append(round(time.time() - t0, 1))
    print(f"kill {k}: {have} acked before; back up in {ms}ms after {starts} start(s)", flush=True)
    if ms is None:
        print("node did not come back:", r.log_tail(8), flush=True); os._exit(1)
[t.join() for t in ts]
print("answers seen:", dict(seen))
for s, v in samples.items():
    print(" sample", s, v)
got = r.call("ann", "GET", p)
print("read", got)
want = threads * each
count = got.json()["fields"]["count"]
print(f"want count {want}, got {count}: {'ok' if want == count else 'WRONG, lost' if count < want else 'WRONG, done twice'}; distinct positions {len(set(acked.values()))} of {len(acked)}")
# Retry every key once more: each must repeat its first answer and change nothing.
same = 0; diff = []
for k, pos in sorted(acked.items()):
    a = r.call("ann", "POST", p + "/App.bump", {}, key=k)
    if a.status == 200 and a.json()["position"] == pos:
        same += 1
    else:
        diff.append((k, pos, repr(a)[:160]))
print(f"replay of {len(acked)} keys: {same} repeat their answer; differ {diff[:3]}")
got = r.call("ann", "GET", p)
print("read after replay count", got.json()["fields"]["count"])
print("downs", down_for)
