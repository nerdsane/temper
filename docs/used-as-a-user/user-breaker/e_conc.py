#!/usr/bin/env python3
# Concurrent writes to one record: every acknowledged bump is counted once. And a seat only one can book.
import collections, os, sys, threading, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ub import *
r = run_from_env(); r.fresh_tokens()
rid = sys.argv[1]; threads = int(sys.argv[2]); each = int(sys.argv[3])
p = r.path("tally", "Tally", rid)
print("open", r.call("ann", "POST", p + "/App.open", {"label": "conc"}, key=rid + "-open"))
acks, others, lat = [], collections.Counter(), []
samples = {}
L = threading.Lock()
def go(t):
    for i in range(each):
        k = f"{rid}-{t}-{i}"
        a = r.call("ann", "POST", p + "/App.bump", {}, key=k)
        with L:
            lat.append(a.ms)
            if a.status == 200:
                acks.append(a.json()["position"])
            else:
                sig = str(a.status) + " " + (a.err or a.body.decode("utf8", "replace")[:160])
                others[sig] += 1
ts = [threading.Thread(target=go, args=(t,)) for t in range(threads)]
t0 = time.time()
[t.start() for t in ts]; [t.join() for t in ts]
el = time.time() - t0
lat.sort()
print(f"{threads} writers x {each}: {len(acks)} acked in {el:.1f}s, p50 {lat[len(lat)//2]}ms max {lat[-1]}ms; others {dict(others)}")
print("positions unique:", len(set(acks)) == len(acks), "min/max", min(acks) if acks else None, max(acks) if acks else None)
a = r.call("ann", "GET", p); print("read", a)
print("count", a.json()["fields"]["count"], "acked", len(acks))
# a seat
s = r.path("seat", "Seat", rid)
print("offer", r.call("ann", "POST", s + "/App.offer", {}, key=rid + "-offer"))
res = [None] * 12
def book(i): res[i] = r.call("ann", "POST", s + "/App.book", {"holder": f"h{i}"}, key=f"{rid}-book-{i}")
ts = [threading.Thread(target=book, args=(i,)) for i in range(12)]
[t.start() for t in ts]; [t.join() for t in ts]
c = collections.Counter((a.status, a.body.decode("utf8", "replace")[:220] if a.status != 200 else "ok") for a in res)
for k, v in c.items():
    print("book x", v, k)
print("seat", r.call("ann", "GET", s))
