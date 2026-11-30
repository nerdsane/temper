#!/usr/bin/env python3
# What a user reaches for next, and bad credentials. What does not exist yet is a result too.
import base64, json, os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ub import *
r = run_from_env(); r.fresh_tokens()
rid = sys.argv[1]
app = r.state["ids"]["tally"]; p = r.path("tally", "Tally", rid)
print("open", r.call("ann", "POST", p + "/App.open", {"label": "rest"}, key=rid + "-o"))
print("bump", r.call("ann", "POST", p + "/App.bump", {}, key=rid + "-b").status)
print("freeze", r.call("ann", "POST", p + "/App.freeze", {}, key=rid + "-f").status)
print("bump a frozen record", r.call("ann", "POST", p + "/App.bump", {}, key=rid + "-b2"))
for what, path in [("list the records", f"/apps/{app}/tdata/Tally"), ("list, top 5", f"/apps/{app}/tdata/Tally?$top=5"), ("filter", f"/apps/{app}/tdata/Tally?$filter=count%20gt%200"), ("what can I do with this record", p + "/$offered"), ("its history", p + "/$history"), ("its events", p + "/$events"), ("the app's commits", f"/apps/{app}/$commits"), ("status", "/status"), ("the app's status", f"/status/{app}"), ("the openapi document", f"/apps/{app}/$openapi"), ("openapi.json", f"/apps/{app}/openapi.json"), ("a client", f"/apps/{app}/$client"), ("the sheet", f"/apps/{app}/$sheet"), ("my apps", "/apps"), ("the app", f"/apps/{app}"), ("the root", "/"), ("health", "/health"), ("healthz", "/healthz"), ("a record that isn't there", r.path("tally", "Tally", "nosuch")), ("no such app", "/apps/deadbeef/tdata/Tally('x')"), ("a set the app doesn't have", f"/apps/{app}/tdata/Nope('x')")]:
    a = r.call("ann", "GET", path)
    print(f"GET {what:32s} -> {str(a)[:260]}")
# Credentials
def b64(x): return base64.urlsafe_b64encode(x).rstrip(b"=").decode()
good = r.bearer("ann")
h, c, s = good.split(".")
claims = json.loads(base64.urlsafe_b64decode(c + "=" * (-len(c) % 4)))
def forged(**kw):
    d = dict(claims); d.update(kw); return f"{h}.{b64(json.dumps(d).encode())}.{s}"
for what, auth in [("no scheme", good), ("garbage", "Bearer garbage"), ("empty", "Bearer "), ("lowercase bearer", "bearer " + good), ("basic", "Basic abc"), ("claims changed, signature kept", "Bearer " + forged(sub="subject-root")), ("alg none", "Bearer " + b64(b'{"alg":"none"}') + "." + c + "."), ("signature cut", "Bearer " + h + "." + c + "." + s[:-4]), ("huge token", "Bearer " + "A" * 30000)]:
    a = r.call(None, "GET", p, raw_auth=auth)
    print(f"credential {what:32s} -> {str(a)[:160]}")
# an expired one and a far future one, signed properly
import subprocess
pem = f"{r.keys}/site.pem"
def signed(exp):
    d = {"iss": "https://site.ub.invalid/", "aud": "records", "sub": "subject-ann", "exp": exp}
    head = {"alg": "ES256", "kid": "k1"}
    signing = f"{b64(json.dumps(head).encode())}.{b64(json.dumps(d).encode())}"
    der = subprocess.run(["openssl", "dgst", "-sha256", "-sign", pem], input=signing.encode(), stdout=subprocess.PIPE, check=True).stdout
    at = 2; out = []
    for _ in range(2):
        l = der[at + 1]; v = der[at + 2: at + 2 + l].lstrip(b"\0"); out.append(v.rjust(32, b"\0")); at += 2 + l
    return f"Bearer {signing}.{b64(out[0] + out[1])}"
for what, exp in [("expired an hour ago", int(time.time()) - 3600), ("expired 30 s ago", int(time.time()) - 30), ("good for a year", int(time.time()) + 365 * 86400)]:
    a = r.call(None, "GET", p, raw_auth=signed(exp))
    print(f"signed, {what:32s} -> {str(a)[:160]}")
print("agent reads", str(r.call("agent", "GET", p))[:160])
print("bea reads", str(r.call("bea", "GET", p))[:160])
