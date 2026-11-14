#!/usr/bin/env python3
"""The same-work comparison: Bend's proofs bench and its port, whole process against whole process, on this machine.
Each row is the least of the runs, by the clock, and instructions in user code once. A row's pin is one core, or free.
usage: TEMPER_V2_BEND_DIR=<dir> compare.py <out.tsv> [--runs n] [--sizes 100,400,1600,3200]
<dir> holds BendTT's build at tools/bendtt/bendtt and the Bend files of Temper's own claims in bend-try/."""
import os, subprocess, sys, time
HERE = os.path.dirname(os.path.abspath(__file__))
BEND_DIR = os.environ.get("TEMPER_V2_BEND_DIR", "")
if not BEND_DIR:
    sys.exit("compare.py: TEMPER_V2_BEND_DIR is not set, so nothing ran. Set it to the folder holding BendTT's build "
             "at tools/bendtt/bendtt and the Bend files of Temper's own claims in bend-try/.")
BENDTT = os.path.join(BEND_DIR, "tools", "bendtt", "bendtt")
TRY = os.path.join(BEND_DIR, "bend-try")
for needed in (BENDTT, TRY):
    if not os.path.exists(needed):
        sys.exit(f"compare.py: {needed} is not there, so nothing ran. TEMPER_V2_BEND_DIR is {BEND_DIR}.")
BEND = os.path.expanduser("~/.local/bin/bend")
PERF = "/usr/lib/linux-tools/7.0.0-42-generic/perf"
BAR = f"{HERE}/checker-bar"
CORE = "3"
out = sys.argv[1]
runs = int(sys.argv[sys.argv.index("--runs") + 1]) if "--runs" in sys.argv else 5
sizes = (sys.argv[sys.argv.index("--sizes") + 1] if "--sizes" in sys.argv else "100,400,1600,3200").split(",")

def wall(cmd, cwd=None, n=None):
    least = 1e18
    code = None
    for _ in range(n or runs):
        s = time.monotonic()
        r = subprocess.run(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        least = min(least, time.monotonic() - s)
        code = r.returncode
    return least * 1000, code, r.stdout.decode(errors="replace")

def instructions(cmd, cwd=None):
    r = subprocess.run([PERF, "stat", "-x,", "-e", "instructions:u"] + cmd, cwd=cwd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    for line in r.stderr.decode().splitlines():
        if "instructions" in line:
            return int(line.split(",")[0])
    return -1

rows = []
def row(workload, tool, pin, ms, ins, note):
    rows.append((workload, tool, pin, f"{ms:.1f}", str(ins), note))
    print("\t".join(rows[-1]), flush=True)

for n in sizes:
    d = f"{HERE}/bend/whole" if n == "3200" else f"{HERE}/bend/sizes/{n}/whole"
    dd = f"{HERE}/bend/defs" if n == "3200" else f"{HERE}/bend/sizes/{n}/defs"
    pack = f"{HERE}/packs/p{n}.pack"
    one = ["taskset", "-c", CORE]
    m, c, o = wall(one + [BAR, "run", pack, "1", "1"])
    row(f"proofs_{n}", "small checker", "1 core", m, instructions([BAR, "run", pack, "1", "1"]), o.strip().split("\n")[-1])
    m, c, o = wall(one + [BAR, "questions", pack])
    row(f"proofs_{n}", "small checker, reading the questions only", "1 core", m, instructions([BAR, "questions", pack]), o.strip().split("\n")[-1])
    m, c, o = wall([BAR, "run", pack, "16", "1"])
    row(f"proofs_{n}", "small checker", "16 threads", m, -1, o.strip().split("\n")[-1])
    m, c, o = wall(one + [BENDTT, "main.bendtt"], cwd=d)
    row(f"proofs_{n}", "BendTT kernel", "1 core", m, instructions([BENDTT, "main.bendtt"], cwd=d), f"rc={c} {o.strip()[:40]}")
    m, c, o = wall(one + [BENDTT, "main.bendtt"], cwd=dd)
    row(f"proofs_{n}", "BendTT kernel, definitions only", "1 core", m, instructions([BENDTT, "main.bendtt"], cwd=dd), f"rc={c} {o.strip()[:40]}")
    m, c, o = wall(one + [BEND, "main.bend", "--check-only"], cwd=d, n=3)
    row(f"proofs_{n}", "bend --check-only", "1 core", m, -1, f"rc={c}")
    m, c, o = wall([BEND, "main.bend", "--check-only"], cwd=d, n=3)
    row(f"proofs_{n}", "bend --check-only", "free", m, -1, f"rc={c}")
    m, c, o = wall([BEND, "main.bend", "--verdict"], cwd=d, n=2)
    row(f"proofs_{n}", "bend --verdict", "free", m, -1, f"rc={c}")
    if n == "3200":
        chunks = f"{HERE}/bend/chunks16"
        m, c, o = wall(["bash", "-c", f"ls -d {chunks}/c* | xargs -P 16 -I{{}} {BENDTT} {{}}/main.bendtt"], n=runs)
        row("proofs_3200 in 16 files", "BendTT kernel, a process per file", "16 processes", m, -1, f"rc={c}")
# Temper's own claims, each side's proof its own. A pack here is cvc5's proofs through the translator, or an agent's.
one = ["taskset", "-c", CORE]
for name, bendfile, packs in [
    ("account", "account", [("cvc5's proofs", "t-account")]),
    ("order", "order_full", [("cvc5's proof", "t-order")]),
    ("30-state machine", "scale30", [("cvc5's proof", "t-scale30"), ("an agent's proof", "s30h")]),
]:
    for word, pack in packs:
        path = f"{HERE}/packs/{pack}.pack"
        m, c, o = wall(one + [BAR, "run", path, "1", "1"], n=max(runs, 15))
        row(name, f"small checker, {word}", "1 core", m, instructions([BAR, "run", path, "1", "1"]), o.strip().split("\n")[-1])
    m, c, o = wall(one + [BENDTT, f"{bendfile}.bendtt"], cwd=TRY, n=max(runs, 15))
    row(name, "BendTT kernel", "1 core", m, instructions([BENDTT, f"{bendfile}.bendtt"], cwd=TRY), f"rc={c}")
    m, c, o = wall(one + [BEND, f"{bendfile}.bend", "--check-only"], cwd=TRY, n=3)
    row(name, "bend --check-only", "1 core", m, -1, f"rc={c}")
with open(out, "w") as f:
    f.write("workload\ttool\tcores\tleast_ms\tinstructions\tnote\n")
    for r in rows:
        f.write("\t".join(r) + "\n")
