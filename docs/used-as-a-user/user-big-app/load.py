#!/usr/bin/env python3
"""Many HTTP requests at once, over TCP sockets: load.py <port> <token file> <threads> <file of lines: method TAB path TAB key TAB body>.
Prints what came back, by code, and how long each took. Never prints a credential."""
import collections, http.client, sys, threading, time, json

port, token_file, threads, lines_file = int(sys.argv[1]), sys.argv[2], int(sys.argv[3]), sys.argv[4]
token = open(token_file).read().strip()
lines = [l.rstrip("\n").split("\t") for l in open(lines_file) if l.strip()]
lock = threading.Lock()
at = [0]
results = []


def worker():
    conn = None
    while True:
        with lock:
            if at[0] >= len(lines):
                return
            method, path, key, body = lines[at[0]]
            at[0] += 1
        headers = {"Authorization": "Bearer " + token}
        if method == "POST":
            headers["Idempotency-Key"] = key
        started = time.monotonic()
        try:
            conn = http.client.HTTPConnection("127.0.0.1", port, timeout=120)
            conn.request(method, path, body=body.encode() if method == "POST" else None, headers=headers)
            response = conn.getresponse()
            said = response.read().decode(errors="replace")
            code = response.status
        except Exception as error:
            code, said = 0, repr(error)
        finally:
            if conn:
                conn.close()
        with lock:
            results.append((code, time.monotonic() - started, said))


started = time.monotonic()
pool = [threading.Thread(target=worker) for _ in range(threads)]
[t.start() for t in pool]
[t.join() for t in pool]
whole = time.monotonic() - started
times = sorted(r[1] for r in results)
codes = collections.Counter()
for code, _, said in results:
    try:
        what = json.loads(said).get("code") or json.loads(said).get("mark") or ""
    except Exception:
        what = said[:80]
    codes[(code, what)] += 1
pick = lambda q: times[min(len(times) - 1, int(q * len(times)))]
print(f"{len(results)} requests in {whole:.2f}s on {threads} threads, {len(results) / whole:.1f}/s; p50 {pick(.5):.3f}s p90 {pick(.9):.3f}s p99 {pick(.99):.3f}s max {times[-1]:.3f}s")
for (code, what), count in sorted(codes.items(), key=str):
    print(f"  {count} x {code} {what}")
