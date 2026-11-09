#!/usr/bin/env python3
# Admission for each app (a program of its own), the node again, told of them, and their bundles. No key prints.
import os, re, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ub import *
r = run_from_env(); r.fresh_tokens()
home = os.path.expanduser("~")
rustc = subprocess.run(["rustup", "which", "rustc"], stdout=subprocess.PIPE, text=True, check=True).stdout.strip()
tools = f"{home}/opt/solvers:{os.path.dirname(rustc)}:{home}/opt/verus-0.2026.10.26/verus-x86-linux:" + os.environ["PATH"]
for a in r.state["apps"]:
    spec = f"{HERE}/apps/{a['name']}.full.qnt"
    store = f"{r.dir}/stores/{a['prefix']}"
    t = time.time()
    p = subprocess.run([f"{REPO}/target/debug/temper-admission", "--bundle", spec, "--store", store], env=dict(os.environ, PATH=tools), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    print(a["name"], "admission", round(time.time() - t, 1), "s exit", p.returncode, p.stdout.strip()[:400])
    m = re.search(r"admitted ([0-9a-f]+):", p.stdout)
    if not m:
        sys.exit(1)
    a["hash"] = m.group(1); a["store"] = f"{store}/{a['hash']}"; a["spec"] = spec
r.save()
r.kill9() if hasattr(r, "proc") else None
if r.pid:
    try: os.kill(r.pid, 9)
    except ProcessLookupError: pass
    time.sleep(0.5)
print("start", r.start_node())
for a in r.state["apps"]:
    print(a["name"], "bundle", r.call("ann", "POST", f"/apps/{r.state['ids'][a['name']]}/bundles", open(a["spec"], "rb").read(), key="bundle-" + a["name"], timeout=120))
    print(a["name"], "$metadata", str(r.call("ann", "GET", f"/apps/{r.state['ids'][a['name']]}/$metadata"))[:300])
print(r.log_tail(6))
