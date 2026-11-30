#!/usr/bin/env python3
# The machine dies: node 1 is killed and a node with another number starts on another disk, on the same bucket.
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ub import *
r = run_from_env(); r.fresh_tokens()
rid = sys.argv[1]
if not r.alive():
    print("start node 1", r.start_node())
p = r.path("tally", "Tally", rid)
print("open on node 1", r.call("ann", "POST", p + "/App.open", {"label": "move"}, key=rid + "-o").status)
for i in range(5):
    r.call("ann", "POST", p + "/App.bump", {}, key=f"{rid}-{i}")
print("read on node 1", str(r.call("ann", "GET", p))[:220])
r.kill9(); t0 = time.time(); print("node 1 killed")
log3 = f"{r.dir}/out/node3.log"
r3 = Run(r.dir); r3.node = 3; r3.statef = f"{r.dir}/state3.json"
os.makedirs(f"{r.dir}/data3", exist_ok=True)
# the helper waits up to 280 s for "listening on" per try
ms = r3.start_once(data=f"{r.dir}/data3", log=log3)
print(f"node 3, on the same port and bucket, another disk: {'up in ' + str(ms) + ' ms' if ms else 'not up'} after {time.time()-t0:.1f}s, alive {r3.alive()}")
print(" its log:", [l[:200] for l in r3.log_tail(4, log=log3)])
if ms:
    print(" read on node 3", str(r3.call("ann", "GET", p, timeout=120))[:260])
    print(" retry of bump 0 on node 3", str(r3.call("ann", "POST", p + "/App.bump", {}, key=f"{rid}-0", timeout=120))[:200])
    print(" a new bump on node 3", str(r3.call("ann", "POST", p + "/App.bump", {}, key=f"{rid}-new", timeout=120))[:200])
r3.kill9()
print("node 1 again", r.start_node())
print("read on node 1", str(r.call("ann", "GET", p, timeout=120))[:260])
