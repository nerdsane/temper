#!/usr/bin/env python3
# Malformed JSON and huge inputs through an HTTP client outside the node. What is answered, and is the node still there?
import json, os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ub import *
r = run_from_env(); r.fresh_tokens()
rid = sys.argv[1]
p = r.path("tally", "Tally", rid)
print("open", r.call("ann", "POST", p + "/App.open", {"label": "bad"}, key=rid + "-o"))
n = 0
def t(what, body, ct=None, move="App.add", path=None):
    global n; n += 1
    h = {"Content-Type": ct} if ct else {}
    a = r.call("ann", "POST", path or (p + "/" + move), body, key=f"{rid}-b{n}", headers=h, timeout=120)
    print(f"{what:44s} -> {a}")
    return a
t("empty body", b"")
t("not json", b"hello")
t("truncated", b'{"amount": 1')
t("array", b"[1,2,3]")
t("null", b"null")
t("a bare number", b"5")
t("string amount", b'{"amount":"1"}')
t("float amount", b'{"amount":1.5}')
t("zero amount, a guard refuses", b'{"amount":0}')
t("negative", b'{"amount":-1}')
t("amount past i64", b'{"amount":9223372036854775808}')
t("amount past u64 and more", b'{"amount":99999999999999999999999999999999999999}')
t("amount 2^63-1", b'{"amount":9223372036854775807}')
print("read", r.call("ann", "GET", p))
t("and 1 more: overflow?", b'{"amount":9223372036854775807}')
print("read", r.call("ann", "GET", p))
t("missing field", b'{}')
t("extra field", b'{"amount":1,"other":2}')
t("duplicate field", b'{"amount":1,"amount":2}')
t("invalid UTF-8", b'{"amount":1,"x":"\xff\xfe"}')
t("NUL in body", b'{"amount":1}\x00')
t("trailing garbage", b'{"amount":1} xx')
t("BOM", b'\xef\xbb\xbf{"amount":1}')
t("deep nesting 100k", b'[' * 100000 + b']' * 100000)
t("deep nesting in a field", b'{"amount":' + b'[' * 100000 + b']' * 100000 + b'}')
t("wrong content type", b'{"amount":1}', ct="text/plain")
t("bump given a body it does not take", b'{"amount":1}', move="App.bump")
t("no such move", b'{}', move="App.nope")
t("no App. prefix", b'{}', move="bump")
print("read", r.call("ann", "GET", p))
other = r.path("tally", "Tally", rid + "s")
print("label with unicode, NUL, quotes", r.call("ann", "POST", other + "/App.open", {"label": "é✓\u0000\"'\\"}, key=rid + "-u"))
print("read", r.call("ann", "GET", other))
# ids
for name, id in [("empty id", ""), ("quote", "a''b"), ("slash", "a%2Fb"), ("dotdot", "..%2F..%2Fetc"), ("space", "a%20b"), ("unicode", "%C3%A9"), ("dash", "a-b"), ("dot", "a.b"), ("NUL", "a%00b"), ("long 300", "l" * 300), ("long 5000", "m" * 5000), ("long 70000", "n" * 70000)]:
    a = r.call("ann", "POST", f"/apps/{r.state['ids']['tally']}/tdata/Tally('{id}')/App.open", {"label": name}, key=f"{rid}-id-{name}")
    print(f"open id {name:12s} -> {a}")
# sizes
for mb in [0.1, 1, 2, 5, 20, 100, 1024]:
    size = int(mb * 1024 * 1024)
    t0 = time.time()
    a = r.call("ann", "POST", r.path("tally", "Tally", f"{rid}-big{int(mb*10)}") + "/App.open", b'{"label":"' + b"x" * size + b'"}', key=f"{rid}-big{mb}", timeout=240)
    print(f"label of {mb} MB -> {a} ")
    if a.status == 200:
        g = r.call("ann", "GET", r.path("tally", "Tally", f"{rid}-big{int(mb*10)}"), timeout=240)
        print("   read back", g.status, len(g.body), "bytes", g.ms, "ms")
print("alive", r.alive(), r.log_tail(3))
for what, h in [("Authorization header of 1 MB", {"X-Pad": "p" * 1024 * 1024}), ("many headers", {f"X-{i}": "v" for i in range(5000)})]:
    a = r.call("ann", "POST", p + "/App.bump", b"{}", key=f"{rid}-h-{what[:4]}", headers=h)
    print(f"{what:44s} -> {a}")
print("read", r.call("ann", "GET", p)); print("alive", r.alive())
