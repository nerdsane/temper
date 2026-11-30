#!/usr/bin/env python3
# The bucket is paused (docker pause) with calls in flight. What does each client see; does the node live; after, was anything lost or done twice?
import collections, os, random, subprocess, sys, threading, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ub import *
r = run_from_env(); r.fresh_tokens()
rid = sys.argv[1]; hold = float(sys.argv[2]); threads = int(sys.argv[3]) if len(sys.argv) > 3 else 6; cname = sys.argv[4] if len(sys.argv) > 4 else "ub2-s3"
if not r.alive():
    print("start", r.start_node())
p = r.path("tally", "Tally", rid)
print("open", r.call("ann", "POST", p + "/App.open", {"label": "pause"}, key=rid + "-open"))
L = threading.Lock(); stop = threading.Event(); t0 = time.time()
events = []; acked = {}; next_i = [0]; first_ans = {}
def go(t):
    i = 0
    while not stop.is_set():
        k = f"{rid}-{t}-{i}"; i += 1
        start = time.time() - t0
        a = r.call("ann", "POST", p + "/App.bump", {}, key=k, timeout=200)
        end = time.time() - t0
        sig = (a.status, a.err.split(":")[0] if a.err else ((a.json() or {}).get("code") if a.status != 200 else ""))
        with L:
            events.append((round(start, 1), round(end, 1), k, sig, repr(a)[:240]))
            if a.status == 200:
                acked[k] = a.json()["position"]
        # retry the same key to its end
        while a.status != 200 and True:
            time.sleep(0.5)
            if stop.is_set() and r.alive() is False:
                time.sleep(1)
            a = r.call("ann", "POST", p + "/App.bump", {}, key=k, timeout=200)
            sig = (a.status, a.err.split(":")[0] if a.err else ((a.json() or {}).get("code") if a.status != 200 else ""))
            with L:
                events.append((round(time.time() - t0, 1), round(time.time() - t0, 1), k, sig, repr(a)[:240]))
                if a.status == 200:
                    acked[k] = a.json()["position"]
        time.sleep(0.1)
reader_seen = []
def reader():
    while not stop.is_set():
        s = time.time() - t0
        a = r.call("ann", "GET", p, timeout=200)
        with L:
            reader_seen.append((round(s, 1), round(time.time() - t0, 1), a.status or a.err.split(":")[0], (a.json() or {}).get("fields", {}).get("count") if a.status == 200 else (a.body[:80] if a.body else "")))
        time.sleep(0.5)
ts = [threading.Thread(target=go, args=(i,), daemon=True) for i in range(threads)] + [threading.Thread(target=reader, daemon=True)]
[t.start() for t in ts]
time.sleep(4)
with L: print(f"t={time.time()-t0:.1f} before pause: {len(acked)} acked")
a0 = time.time() - t0
print(f"t={a0:.1f} docker pause", r.docker("pause", cname).strip()[:40])
died_at = None
while time.time() - t0 < a0 + hold:
    if died_at is None and not r.alive():
        died_at = time.time() - t0
        print(f"t={died_at:.1f} the node's process ended")
    time.sleep(0.2)
with L: print(f"t={time.time()-t0:.1f} at the end of the pause: {len(acked)} acked")
u = time.time() - t0
print(f"t={u:.1f} docker unpause", r.docker("unpause", cname).strip()[:40])
time.sleep(8)
if not r.alive():
    if died_at is None:
        died_at = time.time() - t0; print(f"t={died_at:.1f} the node's process had ended")
    print("node log tail:", r.log_tail(6))
    ms = r.start_node()
    print(f"t={time.time()-t0:.1f} restarted by hand, up in {ms}ms")
time.sleep(10)
stop.set()
for t in ts: t.join(timeout=240)
ev = collections.Counter(e[3] for e in events if a0 <= e[1])
print("after the pause began, answers:", dict(ev))
seen = {}
for e in events:
    if e[3] not in seen and e[0] >= a0 - 5:
        seen[e[3]] = e
for s, e in seen.items():
    print(" first", s, "asked t=", e[0], "answered t=", e[1], e[4])
lat = sorted((e[1] - e[0], e) for e in events)
print("longest wait:", lat[-1][0], lat[-1][1][3])
print("reads:", [x for x in reader_seen if x[1] >= a0 - 2][:14])
got = r.call("ann", "GET", p, timeout=120)
print("read", got)
count = got.json()["fields"]["count"] if got.status == 200 else None
print(f"acked {len(acked)} count {count}: {'ok' if count == len(acked) else 'WRONG'}; positions distinct {len(set(acked.values()))}")
print("alive", r.alive())
