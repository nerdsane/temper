#!/usr/bin/env python3
# The same new key, N at once, on one record: done once, and what does each caller hear?
import collections, os, sys, threading
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ub import *
r = run_from_env(); r.fresh_tokens()
rid = sys.argv[1]; n = int(sys.argv[2])
p = r.path("tally", "Tally", rid)
print("open", r.call("ann", "POST", p + "/App.open", {"label": "same"}, key=rid + "-o").status)
for round_ in range(3):
    before = r.call("ann", "GET", p).json()["fields"]["count"]
    res = [None] * n
    def go(i): res[i] = r.call("ann", "POST", p + "/App.bump", {}, key=f"{rid}-S{round_}")
    ts = [threading.Thread(target=go, args=(i,)) for i in range(n)]
    [t.start() for t in ts]; [t.join() for t in ts]
    c = collections.Counter((a.status, (a.json() or {}).get("mark") or (a.json() or {}).get("code"), (a.json() or {}).get("position")) for a in res)
    after = r.call("ann", "GET", p).json()["fields"]["count"]
    print(f"round {round_}: {n} at once with one key: {dict(c)}; count {before} -> {after}")
# and a first move, N at once with one key
q = r.path("tally", "Tally", rid + "-first")
res = [None] * n
def go2(i): res[i] = r.call("ann", "POST", q + "/App.open", {"label": "f"}, key=f"{rid}-F")
ts = [threading.Thread(target=go2, args=(i,)) for i in range(n)]
[t.start() for t in ts]; [t.join() for t in ts]
c = collections.Counter((a.status, (a.json() or {}).get("mark") or (a.json() or {}).get("code"), (a.json() or {}).get("position")) for a in res)
print(f"a first move, {n} at once with one key: {dict(c)}; read", r.call("ann", "GET", q).status)
