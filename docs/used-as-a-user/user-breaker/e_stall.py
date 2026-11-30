#!/usr/bin/env python3
# One big body: what does it cost everyone else? This is a debug build, so the numbers are upper bounds.
import os, sys, threading, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ub import *
r = run_from_env(); r.fresh_tokens()
rid = sys.argv[1]; mb = float(sys.argv[2]); n = int(sys.argv[3])
ctl = r.path("tally", "Tally", rid + "-ctl")
print("open", r.call("ann", "POST", ctl + "/App.open", {"label": "ctl"}, key=rid + "-c").status)
lat = []; stop = threading.Event()
def small():
    i = 0
    while not stop.is_set():
        i += 1; t = time.time() - t0
        a = r.call("ann", "POST", ctl + "/App.bump", {}, key=f"{rid}-s{i}", timeout=120)
        lat.append((round(t, 1), a.ms, a.status))
t0 = time.time()
th = threading.Thread(target=small, daemon=True); th.start()
time.sleep(3)
base = sorted(x[1] for x in lat)
print("small calls before:", len(base), "median", base[len(base)//2] if base else None, "ms, max", base[-1] if base else None)
big = []
def one(i):
    a = r.call("ann", "POST", r.path("tally", "Tally", f"{rid}-b{i}") + "/App.open", b'{"label":"' + b"y" * int(mb * 1024 * 1024) + b'"}', key=f"{rid}-b{i}", timeout=240)
    big.append(a)
ts = [threading.Thread(target=one, args=(i,)) for i in range(n)]
t1 = time.time() - t0
[t.start() for t in ts]; [t.join() for t in ts]
t2 = time.time() - t0
print(f"{n} of {mb} MB at once: {[str(a)[:60] for a in big][:4]} in {t2-t1:.1f}s")
during = sorted(x[1] for x in lat if t1 <= x[0] <= t2)
print("small calls during:", len(during), "median", during[len(during)//2] if during else None, "ms, max", during[-1] if during else None)
stop.set(); th.join(timeout=120)
print("alive", r.alive())
