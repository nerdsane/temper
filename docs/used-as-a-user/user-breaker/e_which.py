#!/usr/bin/env python3
# Which of a run's records read back, and what the rest answer.
import collections, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ub import *
r = run_from_env(); r.fresh_tokens()
prefix = sys.argv[1]; n = int(sys.argv[2]); tries = int(sys.argv[3]) if len(sys.argv) > 3 else 1
for t in range(tries):
    seen = collections.Counter(); bad = []
    for i in range(n):
        a = r.call("ann", "GET", r.path("tally", "Tally", f"{prefix}{i}"), timeout=90)
        sig = (a.status, (a.json() or {}).get("code") if a.status != 200 else "")
        seen[sig] += 1
        if a.status != 200:
            bad.append((i, str(a)[:160]))
    print(f"try {t}: {dict(seen)}")
    for b in bad:
        print("  ", b)
print("node log:", [l[:220] for l in r.log_tail(400) if "said" not in l and "POST" not in l and "GET" not in l][-6:])
