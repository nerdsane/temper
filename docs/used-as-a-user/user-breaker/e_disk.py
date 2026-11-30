#!/usr/bin/env python3
# The node's --data on a small disk that fills. A tmpfs of a fixed size, in docker, with the production binary.
import collections, os, subprocess, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ub import *
r = run_from_env(); r.fresh_tokens()
rid = sys.argv[1]; size = sys.argv[2]; each_kb = int(sys.argv[3]); n = int(sys.argv[4])
name = "ub2-node-disk"
home = os.path.expanduser("~")
image = "docker.io/chrislusf/seaweedfs@sha256:ccad23e18639c8b98cee17e7100b95830a06077b56d8e5b006d6dcf8ec5e94a0"
def up():
    subprocess.run(["docker", "rm", "-f", name], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    args = ["docker", "run", "-d", "--name", name, "--user", f"{os.getuid()}:{os.getgid()}", "--network", "host",
            f"--tmpfs=/d:size={size},uid={os.getuid()},gid={os.getgid()},mode=0700",
            "-v", f"{REPO}/target/debug/temper-serve:/temper-serve:ro", "-v", f"{r.dir}:{r.dir}:ro",
            "-v", "/lib/x86_64-linux-gnu:/glibc:ro", "--entrypoint", "/glibc/ld-linux-x86-64.so.2", image,
            "--library-path", "/glibc", "/temper-serve", "--listen", f":{r.port}", "--bucket-endpoint", f"http://127.0.0.1:{r.bucket_port}",
            "--bucket", r.bucket, "--bucket-keys", f"{r.dir}/secrets/keys", "--node", "1", "--data", "/d",
            "--root-key", f"{r.keys}/root", "--platform-issuer", f"{r.keys}/operator-issuer"] + r.messaging() + r.serving()
    p = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    print("docker run:", p.stdout.strip()[:120])
    for i in range(200):
        out = subprocess.run(["docker", "logs", name], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True).stdout
        if "listening on" in out: return True
        if "Exited" in subprocess.run(["docker", "ps", "-a", "--filter", f"name={name}", "--format", "{{.Status}}"], stdout=subprocess.PIPE, text=True).stdout:
            print("exited:", out[-400:]); return False
        time.sleep(0.2)
    return False
def df():
    return subprocess.run(["docker", "exec", name, "df", "-k", "/d"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True).stdout.strip().splitlines()[-1]
def logs(k=10):
    return subprocess.run(["docker", "logs", "--tail", str(k), name], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True).stdout
if r.alive():
    r.kill9()
    time.sleep(0.5)
print("up", up(), df())
p = r.path("tally", "Tally", rid)
print("open a counter", r.call("ann", "POST", p + "/App.open", {"label": "disk"}, key=rid + "-o").status)
acked_bumps = 0
for i in range(5):
    a = r.call("ann", "POST", p + "/App.bump", {}, key=f"{rid}-pre{i}"); acked_bumps += a.status == 200
print("bumps", acked_bumps)
seen = collections.Counter(); first_bad = None; made = []
body = b'{"label":"' + b"z" * (each_kb * 1024) + b'"}'
for i in range(n):
    q = r.path("tally", "Tally", f"{rid}-f{i}")
    a = r.call("ann", "POST", q + "/App.open", body, key=f"{rid}-f{i}", timeout=90)
    sig = a.status or a.err.split(":")[0]
    code = (a.json() or {}).get("code") if a.status and a.status != 200 else ""
    seen[(sig, code)] += 1
    if a.status == 200:
        made.append(i)
    elif first_bad is None:
        first_bad = i
        print(f"first not-200 at record {i} ({len(made)} made):", str(a)[:300], "|", df())
        print(logs(4)[-700:])
    if a.status is None and "ConnectionRefused" in (a.err or ""):
        print("the node is gone at", i); break
    if first_bad is not None and i - first_bad >= 1:
        break
print("answers filling up:", dict(seen), df())
# the disk is full: what else works?
a = r.call("ann", "GET", p, timeout=90); print("read of a record already held:", str(a)[:200])
a = r.call("ann", "POST", p + "/App.bump", {}, key=rid + "-full1", timeout=90); print("a small bump on a held record:", str(a)[:260])
a2 = r.call("ann", "POST", p + "/App.bump", {}, key=rid + "-full1", timeout=90); print("its retry:", str(a2)[:260])
a = r.call("ann", "GET", p, timeout=90); print("read:", str(a)[:200])
q = r.path("tally", "Tally", rid + "-newsmall")
a = r.call("ann", "POST", q + "/App.open", {"label": "s"}, key=rid + "-ns", timeout=90); print("a new small record:", str(a)[:260])
print("node log:", logs(8)[-900:])
st = subprocess.run(["docker", "ps", "-a", "--filter", f"name={name}", "--format", "{{.Status}}"], stdout=subprocess.PIPE, text=True).stdout.strip()
print("container:", st)
# a new, empty disk: everything acked must be there; the retries must be answered as themselves
subprocess.run(["docker", "kill", name], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
time.sleep(1)
print("--- the same small disk, emptied by a restart")
print("up", up(), df())
a = r.call("ann", "GET", p, timeout=90); print("read:", str(a)[:240]); 
a = r.call("ann", "POST", p + "/App.bump", {}, key=rid + "-full1", timeout=90); print("retry of the bump the full disk answered:", str(a)[:240])
a = r.call("ann", "GET", p, timeout=90); print("read:", str(a)[:240])
ok = sum(r.call("ann", "GET", r.path("tally", "Tally", f"{rid}-f{i}"), timeout=90).status == 200 for i in made[-3:])
print(f"of the last 3 of {len(made)} records acked, {ok} read back", df())
subprocess.run(["docker", "rm", "-f", name], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
print("start the node on its own disk again", r.start_node())
print("acked records still there:", sum(r.call("ann", "GET", r.path("tally", "Tally", f"{rid}-f{i}"), timeout=90).status == 200 for i in made))
