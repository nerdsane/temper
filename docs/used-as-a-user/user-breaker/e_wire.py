#!/usr/bin/env python3
# A bad machine on a bad network, on a raw socket.
import os, socket, ssl, sys, threading, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ub import *
r = run_from_env(); r.fresh_tokens()
rid = sys.argv[1]
p = r.path("tally", "Tally", rid)
print("open", r.call("ann", "POST", p + "/App.open", {"label": "wire"}, key=rid + "-o"))
tok = r.bearer("ann")
def req(method, path, key, body=b"", extra=""):
    return (f"{method} {path} HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {tok}\r\nIdempotency-Key: {key}\r\nContent-Length: {len(body)}\r\n{extra}\r\n").encode() + body
def sock(timeout=30):
    s = socket.create_connection(("127.0.0.1", r.port), timeout=timeout); return s
def recv_all(s, limit=60):
    out = b""; t = time.time()
    s.settimeout(limit)
    try:
        while True:
            d = s.recv(65536)
            if not d: return out, "closed", time.time() - t
            out += d
            if b"\r\n\r\n" in out and (b"Connection: close" in out or True):
                s.settimeout(2)
    except socket.timeout:
        return out, "timeout", time.time() - t
    except OSError as e:
        return out, type(e).__name__, time.time() - t
def count(): return r.call("ann", "GET", p).json()["fields"]["count"]
# 1. The client dies after sending, before reading the answer: is it done, once?
k = rid + "-gone"
s = sock(); s.sendall(req("POST", p + "/App.bump", k, b"{}")); s.close()
time.sleep(2)
print("client gone after send: count", count(), "(1 if the node finished it)")
a = r.call("ann", "POST", p + "/App.bump", {}, key=k); print(" retry same key ->", a, "count", count())
# 2. RST while the node works
k = rid + "-rst"
import struct
s = sock(); s.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0)); s.sendall(req("POST", p + "/App.bump", k, b"{}")); s.close()
time.sleep(2)
print("client RST after send: count", count())
a = r.call("ann", "POST", p + "/App.bump", {}, key=k); print(" retry same key ->", a, "count", count())
# 3. Body cut short: client promises 100 bytes, sends 5, closes.
k = rid + "-short"
s = sock(); s.sendall(req("POST", p + "/App.add", k, b'{"amo', extra="").replace(b"Content-Length: 5", b"Content-Length: 100")); s.shutdown(socket.SHUT_WR)
out, how, el = recv_all(s, 30); print("short body, half closed ->", out[:200], how, round(el, 1)); s.close()
print(" count", count())
# 4. A slow client: holds the header open
s = sock(60); t = time.time(); part = req("POST", p + "/App.bump", rid + "-slow", b"{}")
s.sendall(part[:40])
out, how, el = recv_all(s, 90); print("slow header ->", out[:200], how, round(el, 1)); s.close()
# 5. Slow body
s = sock(60); s.sendall(req("POST", p + "/App.add", rid + "-slowb", b'{"amount":1}').replace(b'{"amount":1}', b''))
out, how, el = recv_all(s, 90); print("headers then no body ->", out[:200], how, round(el, 1)); s.close()
print(" count", count())
# 6. Many idle connections, while a read and a move are asked
idle = []
try:
    for i in range(3000):
        idle.append(sock(5))
except Exception as e:
    print(" could only open", len(idle), repr(e)[:80])
print("opened idle", len(idle))
a = r.call("ann", "GET", p, timeout=60); print(" a read with idle connections open ->", a)
a = r.call("ann", "POST", p + "/App.bump", {}, key=rid + "-idle", timeout=60); print(" a move with idle connections open ->", a)
for s in idle: s.close()
time.sleep(1)
a = r.call("ann", "GET", p, timeout=60); print(" a read once they're closed ->", a)
# 7. Pipelining and keep-alive
s = sock(); s.sendall(req("GET", p, "x") + req("GET", p, "y"))
out, how, el = recv_all(s, 8); print("two pipelined reads ->", out.count(b"HTTP/1.1"), "answers", how, round(el, 1)); s.close()
# 8. Chunked
s = sock(); s.sendall((f"POST {p}/App.add HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {tok}\r\nIdempotency-Key: {rid}-chunk\r\nTransfer-Encoding: chunked\r\n\r\n").encode() + b"c\r\n{\"amount\":2}\r\n0\r\n\r\n")
out, how, el = recv_all(s, 10); print("chunked body ->", out[:300], how, round(el, 1)); s.close()
print(" count", count())
# 9. Other methods and odd verbs
for m in ["HEAD", "OPTIONS", "PUT", "DELETE", "PATCH", "TRACE", "BREW"]:
    s = sock(); s.sendall(req(m, p, rid + m)); out, how, el = recv_all(s, 5); print(m, "->", out[:160], how); s.close()
# 10. Not HTTP at all
s = sock(); s.sendall(b"\x16\x03\x01\x02\x00\x01\x00\x01\xfc\x03\x03" + b"\x00" * 200); out, how, el = recv_all(s, 8); print("a TLS hello ->", out[:120], how, round(el, 1)); s.close()
s = sock(); s.sendall(b"GET / HTTP/0.9\r\n\r\n"); out, how, el = recv_all(s, 8); print("GET / HTTP/0.9 ->", out[:160], how); s.close()
s = sock(); s.sendall(b"GET / HTTP/1.0\r\n\r\n"); out, how, el = recv_all(s, 8); print("GET / HTTP/1.0 ->", out[:160], how); s.close()
print("alive", r.alive(), r.call("ann", "GET", p))
