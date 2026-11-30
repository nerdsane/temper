#!/usr/bin/env python3
# Clients on a bad network leave connections open and send nothing. How many does it take to shut others out, for how long?
import os, socket, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ub import *
r = run_from_env(); r.fresh_tokens()
rid = sys.argv[1]
p = r.path("tally", "Tally", rid)
print("open", r.call("ann", "POST", p + "/App.open", {"label": "idle"}, key=rid + "-o").status)
def calls(what, n=4):
    out = []
    for i in range(n):
        a = r.call("ann", "GET", p, timeout=20)
        out.append(a.status or a.err.split(":")[0])
    print(f"{what}: {out}", flush=True)
for n in [1000, 1023, 1024, 1100]:
    idle = []
    for i in range(n):
        idle.append(socket.create_connection(("127.0.0.1", r.port), timeout=5))
    time.sleep(1)
    calls(f"{n} idle connections open, 1 s on")
    if n == 1024:
        time.sleep(20); calls(f"{n} idle, 21 s on")
        time.sleep(12); calls(f"{n} idle, 33 s on, past the 30 s a request may take")
        # are the idle ones closed by the node now?
        closed = 0
        for s in idle:
            s.settimeout(0.01)
            try:
                closed += s.recv(1) == b""
            except (socket.timeout, BlockingIOError):
                pass
            except OSError:
                closed += 1
        print(f"  of {n} idle, {closed} closed by the node", flush=True)
    for s in idle: s.close()
    time.sleep(2)
    calls("once they are closed", 2)
print("alive", r.alive())
