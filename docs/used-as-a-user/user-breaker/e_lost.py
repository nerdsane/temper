#!/usr/bin/env python3
# Bad machines: data directory lost with the node dead; a second node started on the same bucket; a restart on a stale disk.
import os, shutil, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ub import *
r = run_from_env(); r.fresh_tokens()
rid = sys.argv[1]
p = r.path("tally", "Tally", rid)
if not r.alive():
    print("start", r.start_node())
print("open", r.call("ann", "POST", p + "/App.open", {"label": "lost"}, key=rid + "-o"))
n = 20
ok = 0
for i in range(n):
    a = r.call("ann", "POST", p + "/App.bump", {}, key=f"{rid}-{i}")
    ok += a.status == 200
print(f"{ok} of {n} bumps acked; read", r.call("ann", "GET", p))
# 1. kill -9 at once after an ack, then read
r.kill9(); ms = r.start_node(); print("kill -9, back in", ms, "ms; read", r.call("ann", "GET", p))
# 2. kill -9 at once after an ack, the disk gone too
a = r.call("ann", "POST", p + "/App.bump", {}, key=f"{rid}-a1"); print("bump", a)
r.kill9()
shutil.rmtree(f"{r.dir}/data"); os.makedirs(f"{r.dir}/data")
ms = r.start_node(); print("kill -9 and the data directory wiped, back in", ms, "ms")
a = r.call("ann", "GET", p); print(" read (want count", ok + 1, ") ->", a)
a = r.call("ann", "POST", p + "/App.bump", {}, key=f"{rid}-a1"); print(" retry of the last bump's key ->", a)
a = r.call("ann", "POST", p + "/App.bump", {}, key=f"{rid}-0"); print(" retry of the first bump's key ->", a)
a = r.call("ann", "GET", p); print(" read ->", a)
print(r.log_tail(5))
# 3. A second node on the same bucket, its own disk
print("--- a second node while the first still runs: another port and another data directory")
log2 = f"{r.dir}/out/node2.log"
args = [f"{REPO}/target/debug/temper-serve", "--listen", f":{r.port+1}", "--bucket-endpoint", f"http://127.0.0.1:{r.bucket_port}", "--bucket", r.bucket, "--bucket-keys", f"{r.dir}/secrets/keys", "--node", "2", "--data", f"{r.dir}/data2", "--root-key", f"{r.keys}/root", "--platform-issuer", f"{r.keys}/operator-issuer"] + r.messaging() + r.serving()
os.makedirs(f"{r.dir}/data2", exist_ok=True)
import subprocess
out = open(log2, "ab")
p2 = subprocess.Popen(args, stdout=out, stderr=out, start_new_session=True)
t = time.time()
while time.time() - t < 60 and r.lives(log2) < 1 and p2.poll() is None:
    time.sleep(0.2)
print("second node:", "exited " + str(p2.poll()) if p2.poll() is not None else "up", open(log2, errors="replace").read()[-400:])
r2 = Run(r.dir, port=r.port + 1)
if p2.poll() is None:
    a = r2.call("ann", "GET", p, timeout=60); print(" read on node 2 ->", a)
    a = r2.call("ann", "POST", p + "/App.bump", {}, key=f"{rid}-n2", timeout=60); print(" bump on node 2 ->", a)
    a = r.call("ann", "POST", p + "/App.bump", {}, key=f"{rid}-n1", timeout=60); print(" bump on node 1 ->", a)
    a = r.call("ann", "GET", p, timeout=60); print(" read on node 1 ->", a)
    a = r2.call("ann", "GET", p, timeout=60); print(" read on node 2 ->", a)
    a = r2.call("ann", "POST", p + "/App.bump", {}, key=f"{rid}-n2", timeout=60); print(" retry on node 2 ->", a)
    a = r.call("ann", "POST", p + "/App.bump", {}, key=f"{rid}-n2", timeout=60); print(" same key, on node 1 ->", a)
    a = r.call("ann", "GET", p, timeout=60); print(" read on node 1 ->", a)
    p2.kill(); p2.wait()
    print(" node 2 killed; node 1 alive:", r.alive())
    a = r.call("ann", "POST", p + "/App.bump", {}, key=f"{rid}-n3", timeout=60); print(" bump on node 1 ->", a)
    a = r.call("ann", "GET", p, timeout=60); print(" read on node 1 ->", a)
print(r.log_tail(6))
