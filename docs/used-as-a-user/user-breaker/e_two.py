#!/usr/bin/env python3
# A second node, --node 2, its own disk, the same bucket, while the first runs. One record bumped through both, each bump
# retried with its own key until it is answered. Done once each?
import collections, os, sys, threading, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ub import *
r = run_from_env(); r.fresh_tokens()
rid = sys.argv[1]; each = int(sys.argv[2])
if not r.alive():
    print("start node 1", r.start_node())
p = r.path("tally", "Tally", rid)
print("open on node 1", r.call("ann", "POST", p + "/App.open", {"label": "two"}, key=rid + "-o"))
log2 = f"{r.dir}/out/node2.log"
os.makedirs(f"{r.dir}/data2", exist_ok=True)
r2 = Run(r.dir, port=r.port + 1); r2.node = 2; r2.statef = f"{r.dir}/state2.json"
print("node 2 up in", r2.start_node(data=f"{r.dir}/data2", log=log2), "ms; node 1 alive", r.alive())
print("read on node 2", r2.call("ann", "GET", p, timeout=60))
print("read on node 1", r.call("ann", "GET", p, timeout=60))
L = threading.Lock(); acked = {}; seen = collections.Counter(); samples = {}
def go(t, node):
    for i in range(each):
        k = f"{rid}-{t}-{i}"
        for attempt in range(60):
            a = node.call("ann", "POST", p + "/App.bump", {}, key=k, timeout=60)
            sig = (node.port, a.status, a.err.split(":")[0] if a.err else ((a.json() or {}).get("code") if a.status != 200 else (a.json() or {}).get("mark")))
            with L:
                seen[sig] += 1; samples.setdefault(sig, repr(a)[:260])
            if a.status == 200:
                with L: acked[k] = a.json()["position"]
                break
            time.sleep(0.5)
ts = [threading.Thread(target=go, args=(t, r if t % 2 == 0 else r2)) for t in range(4)]
[t.start() for t in ts]; [t.join() for t in ts]
print("answers:", dict(seen))
for s, v in samples.items():
    print(" sample", s, v)
print("node 1 alive", r.alive(), "node 2 alive", r2.alive())
for who, n in [("node 1", r), ("node 2", r2)]:
    g = n.call("ann", "GET", p, timeout=60); print(f"read on {who}:", str(g)[:300])
good = r if r.alive() else r2
g = good.call("ann", "GET", p, timeout=60)
count = g.json()["fields"]["count"] if g.status == 200 else None
print(f"want {4*each}, acked {len(acked)}, count {count}, distinct positions {len(set(acked.values()))}")
print("node 1 log:", [l[:200] for l in r.log_tail(30) if "said" not in l and "POST" not in l and "GET" not in l][-5:])
print("node 2 log:", [l[:200] for l in r2.log_tail(30, log=log2) if "said" not in l and "POST" not in l and "GET" not in l][-5:])
r2.kill9()
if not r.alive():
    print("node 1 again", r.start_node())
g = r.call("ann", "GET", p, timeout=60); print("read on node 1 at the end:", str(g)[:300])
