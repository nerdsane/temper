#!/usr/bin/env python3
# Retries with the same key, sequential and at once; the same key on something else; no key.
import os, sys, threading
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ub import *
r = run_from_env(); r.fresh_tokens()
rid = sys.argv[1] if len(sys.argv) > 1 else "idem1"
p = r.path("tally", "Tally", rid)
def show(what, a): print(f"{what:58s} -> {a}")
show("open, key K0", r.call("ann", "POST", p + "/App.open", {"label": "idem"}, key=rid + "-K0"))
show("open again, same key K0", r.call("ann", "POST", p + "/App.open", {"label": "idem"}, key=rid + "-K0"))
show("open again, new key K0b (a first move on a live record)", r.call("ann", "POST", p + "/App.open", {"label": "again"}, key=rid + "-K0b"))
for i in range(3):
    show(f"bump, key K1, try {i}", r.call("ann", "POST", p + "/App.bump", {}, key=rid + "-K1"))
show("read (want count 1)", r.call("ann", "GET", p))
show("add amount 5, key K2", r.call("ann", "POST", p + "/App.add", {"amount": 5}, key=rid + "-K2"))
show("add amount 5, key K2 again", r.call("ann", "POST", p + "/App.add", {"amount": 5}, key=rid + "-K2"))
show("add amount 9, key K2: same key, another body", r.call("ann", "POST", p + "/App.add", {"amount": 9}, key=rid + "-K2"))
show("bump, key K2: same key, another move", r.call("ann", "POST", p + "/App.bump", {}, key=rid + "-K2"))
show("read (want count 6)", r.call("ann", "GET", p))
other = r.path("tally", "Tally", rid + "b")
show("open another record, key K2: same key, another record", r.call("ann", "POST", other + "/App.open", {"label": "b"}, key=rid + "-K2"))
show("read that record", r.call("ann", "GET", other))
show("cal bumps with ann's key K1: same key, another person", r.call("cal", "POST", p + "/App.bump", {}, key=rid + "-K1"))
show("read (count 6, or 7 if cal's bump counts as his own)", r.call("ann", "GET", p))
show("bump, no Idempotency-Key at all", r.call("ann", "POST", p + "/App.bump", {}))
show("read", r.call("ann", "GET", p))
show("bump, empty key", r.call("ann", "POST", p + "/App.bump", {}, key=""))
show("bump, key of 300 bytes", r.call("ann", "POST", p + "/App.bump", {}, key=rid + "x" * 300))
show("bump, key of 8 KB", r.call("ann", "POST", p + "/App.bump", {}, key=rid + "y" * 8192))
show("bump, key of 64 KB", r.call("ann", "POST", p + "/App.bump", {}, key=rid + "z" * 65536))
show("bump, key with a space and quote", r.call("ann", "POST", p + "/App.bump", {}, key=rid + ' a"b'))
show("read", r.call("ann", "GET", p))
# the same new key, N at once
before = r.call("ann", "GET", p).json()["fields"]["count"]
res = [None] * 16
def go(i): res[i] = r.call("ann", "POST", p + "/App.bump", {}, key=rid + "-CONC")
ts = [threading.Thread(target=go, args=(i,)) for i in range(16)]
[t.start() for t in ts]; [t.join() for t in ts]
codes = {}
for a in res:
    codes.setdefault(a.status, []).append(a)
for c, l in codes.items():
    pos = sorted(set(str((x.json() or {}).get("position")) for x in l))
    print(f"16 at once with one key: {c} x{len(l)} positions {pos} sample {l[0]}")
after = r.call("ann", "GET", p).json()["fields"]["count"]
print(f"count before {before} after {after}: want one more")
