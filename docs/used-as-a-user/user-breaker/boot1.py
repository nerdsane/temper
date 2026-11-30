#!/usr/bin/env python3
# Tenant, issuer, apps: what tools/first-run/run.sh does, as a person would do it with their own apps. No key prints.
import json, os, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ub import *
r = run_from_env()
keys = r.keys
os.umask(0o077)
if not os.path.exists(f"{keys}/root"):
    subprocess.run(f"openssl rand -hex 32 >{keys}/root", shell=True, check=True)
ox, oy = r.tool("key", f"{keys}/operator.pem").split()
sx, sy = r.tool("key", f"{keys}/site.pem").split()
ox2, oy2 = r.tool("key", f"{keys}/other.pem").split()
op, site, other = "https://operator.ub.invalid/", "https://site.ub.invalid/", "https://other.ub.invalid/"
open(f"{keys}/operator-issuer", "w").write(f"{op}\nk1\n{ox}\n{oy}\n")
r.fresh_tokens()
os.umask(0o022)
ms = r.start_node(serving=False)
print("first life up in", ms, "ms")
a = r.call("platform", "POST", "/tenants", {}, key="t1"); print("POST /tenants ->", a)
tenant = a.json()["tenant"]
a = r.call("platform", "POST", f"/tenants/{tenant}/issuers", {"issuer": site, "audience": "records", "keys": [{"kid": "k1", "crv": "P-256", "x": sx, "y": sy}], "signs_people_in": True}, key="t2"); print("POST issuers ->", a)
a = r.call("platform", "POST", "/tenants", {}, key="t3"); print("POST /tenants ->", a)
elsewhere = a.json()["tenant"]
a = r.call("platform", "POST", f"/tenants/{elsewhere}/issuers", {"issuer": other, "audience": "records", "keys": [{"kid": "k1", "crv": "P-256", "x": ox2, "y": oy2}], "signs_people_in": True}, key="t4"); print("POST issuers ->", a)
ids = {}
apps = []
def w(s): return s.rjust(32, "0")
for name in sys.argv[1:]:
    a = r.call("ann", "POST", "/apps", {"readable_name": name}, key=f"app-{name}"); print(f"POST /apps {name} ->", a)
    ids[name] = a.json()["app"]
    apps.append({"name": name, "prefix": f"t{w(tenant)}-a{w(ids[name])}-"})
r.state.update(tenant=tenant, elsewhere=elsewhere, ids=ids, apps=apps)
r.save()
