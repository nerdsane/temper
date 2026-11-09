#!/usr/bin/env python3
# Writes runs.txt: every run behind RESULTS.md's tables. Reply-time fencing (the "reply-" sizes) is the main
# case; the three log designs run at the fast sizes as a comparison.
DFS = "--mode=dfs --sym"
MAIN_CASE_LIMIT = "--time=1140"  # as large as fits under run.sh's 20 minutes
COMPARISON_LIMIT = "--time=420"  # the fast sizes of the other designs
faults = {"none": "--set CRASHES=0 --set STEALS=0 --set DROPS=0", "c": "--set STEALS=0 --set DROPS=0", "s": "--set CRASHES=0 --set DROPS=0",
          "d": "--set CRASHES=0 --set STEALS=0", "cd": "--set STEALS=0", "sd": "--set CRASHES=0", "cs": "--set DROPS=0", "csd": ""}
designs = {"pnls": "PerNodeLogSealed", "zf": "ZoneFollowers", "raft": "Raft"}
lines = []
def run(name, *arguments):
    limit = MAIN_CASE_LIMIT if name.startswith(("reply-", "pnls-gonly", "raft-gonly", "zf-gonly-fair")) else COMPARISON_LIMIT
    arguments = [a for a in arguments if a]
    if not any("--time=" in a for a in arguments): arguments.append(limit)
    lines.append(f"{name} | {' '.join(arguments)}")
def section(text): lines.append(f"# {text}")

section("1. The main case: every property at every fast size, and as large as fits")
for check, flag in [("", ""), ("-q", "--check=quiescence")]:
    run(f"reply-gonly{check}", "--size=reply-gonly", flag, DFS)
    run(f"reply-gclose{check}", "--size=reply-gclose", flag, DFS)
    run(f"reply-vagain{check}", "--size=reply-vagain", flag, DFS)
    run(f"reply-usame{check}", "--size=reply-usame", flag, DFS)
    for fault in faults:
        run(f"reply-slice-{fault}{check}", "--size=reply-slice", faults[fault], flag, DFS)
    for fault in faults:
        run(f"reply-uslice-{fault}{check}", "--size=reply-uslice", faults[fault], flag, DFS)
    for fault in ["none", "c", "d", "s", "cd", "sd", "cs"]:
        run(f"reply-gclose-{fault}{check}", "--size=reply-gclose", faults[fault], flag, DFS)
    for fault in ["c", "d", "s", "cd", "sd", "cs"]:
        run(f"reply-vagain-{fault}{check}", "--size=reply-vagain", faults[fault], flag, DFS)
    run(f"reply-gonly-2steals{check}", "--size=reply-gonly --set STEALS=2", flag, DFS)
    run(f"reply-gonly-lapse{check}", "--size=reply-gonly --set LAPSES=1", flag, DFS)
    run(f"reply-gonly-adopt{check}", "--size=reply-gonly --set ADOPTS=1", flag, DFS)
    run(f"reply-w{check}", "--size=reply-w --set CRASHES=0 --set STEALS=0 --set DROPS=0 --set MAX_TIME=6", flag, "--mode=bfs")
run("reply-gonly-fair", "--size=reply-gonly --check=fair")
run("reply-gclose-fair", "--size=reply-gclose --check=fair")
run("reply-slice-c-fair", "--size=reply-slice", faults["c"], "--check=fair")
run("reply-slice-d-fair", "--size=reply-slice", faults["d"], "--check=fair")
run("reply-uslice-c-fair", "--size=reply-uslice", faults["c"], "--check=fair")
run("reply-usame-fair", "--size=reply-usame --check=fair")
run("reply-v3-sim", "--size=reply-v3 --mode=sim --runs=400000 --depth=400 --seed=12 --time=120")
run("reply-v3-q-sim", "--size=reply-v3 --check=quiescence --mode=sim --runs=400000 --depth=600 --seed=32 --time=120")
run("reply-u3-sim", "--size=reply-u3 --mode=sim --runs=400000 --depth=400 --seed=22 --time=120")
run("reply-u3-q-sim", "--size=reply-u3 --check=quiescence --mode=sim --runs=400000 --depth=600 --seed=42 --time=120")

section("2. The other log designs, at the fast sizes")
for short, design in designs.items():
    for name, size in [("gonly", "--size=gonly"), ("slice-c", f"--size=slice {faults['c']}"), ("slice-d", f"--size=slice {faults['d']}"), ("slice-cd", f"--size=slice {faults['cd']}"),
                       ("uslice-c", f"--size=uslice {faults['c']}"), ("usame-nofault", f"--size=usame {faults['none']}")]:
        run(f"{short}-{name}", size, f"--set LOG_DESIGN={design}", DFS)
        run(f"{short}-{name}-q", size, f"--set LOG_DESIGN={design} --check=quiescence", DFS)
    run(f"{short}-slice-c-fair", f"--size=slice {faults['c']} --set LOG_DESIGN={design} --check=fair")
run("zf-gonly-fair", "--size=gonly --set LOG_DESIGN=ZoneFollowers --check=fair")

section("3. The attempt number on taken answers (R-21), with a second round of retries, a lost message and a takeover")
UNTIL_FAILURE = "--until-failure"
SHORTEST = "--mode=bfs --threads=1 --until-failure"
for fault in ["c", "d", "s", "cd", "sd", "cs"]:
    run(f"reply-slice-{fault}-r2-q", "--size=reply-slice", faults[fault], "--set ROUNDS=2 --check=quiescence", DFS)
    run(f"reply-slice-{fault}-r2-q-off", "--size=reply-slice", faults[fault], "--set ROUNDS=2 --set ATTEMPT_TAKEN=off --check=quiescence", DFS, UNTIL_FAILURE)
for short, design in designs.items():
    for fault in ["c", "d", "s", "cd", "sd"]:
        run(f"{short}-slice-{fault}-r2-q", "--size=slice", faults[fault], f"--set LOG_DESIGN={design} --set ROUNDS=2 --check=quiescence", DFS)
        run(f"{short}-slice-{fault}-r2-q-off", "--size=slice", faults[fault], f"--set LOG_DESIGN={design} --set ROUNDS=2 --set ATTEMPT_TAKEN=off --check=quiescence", DFS, UNTIL_FAILURE)
for size in ["slice", "uslice"]:
    for fault in ["c", "s"]:
        run(f"reply-{size}-{fault}-off", f"--size=reply-{size}", faults[fault], "--set ATTEMPT_TAKEN=off", DFS, UNTIL_FAILURE)
        for short, design in designs.items():
            run(f"{short}-{size}-{fault}-off", f"--size={size}", faults[fault], f"--set LOG_DESIGN={design} --set ATTEMPT_TAKEN=off", DFS, UNTIL_FAILURE)
run("reply-slice-c-off-shortest", "--size=reply-slice", faults["c"], "--set ATTEMPT_TAKEN=off", SHORTEST)
run("reply-uslice-c-off-shortest", "--size=reply-uslice", faults["c"], "--set ATTEMPT_TAKEN=off", SHORTEST)
run("raft-slice-c-off-shortest", "--size=slice --set LOG_DESIGN=Raft", faults["c"], "--set ATTEMPT_TAKEN=off", SHORTEST)
run("reply-slice-c-r2-q-off-shortest", "--size=reply-slice", faults["c"], "--set ROUNDS=2 --set ATTEMPT_TAKEN=off --check=quiescence", SHORTEST)
run("reply-slice-c-r2-q-sim", "--size=reply-slice", faults["c"], "--set ROUNDS=2 --check=quiescence --mode=sim --runs=400000 --depth=600 --seed=33 --time=300")
run("reply-slice-cd-r2-q-sim", "--size=reply-slice", faults["cd"], "--set ROUNDS=2 --check=quiescence --mode=sim --runs=400000 --depth=600 --seed=34 --time=300")
run("reply-slice-csd-r2-q-sim", "--size=reply-slice --set ROUNDS=2 --check=quiescence --mode=sim --runs=400000 --depth=600 --seed=35 --time=300")
run("raft-slice-c-r2-fair", "--size=slice --set LOG_DESIGN=Raft", faults["c"], "--set ROUNDS=2 --check=fair")

section("4. The slot in the claim id (F10): under each design, for safety and for liveness, for uses and for values")
for size in ["f10", "f10v"]:
    run(f"reply-{size}", f"--size=reply-{size}", DFS)
    run(f"reply-{size}-q", f"--size=reply-{size} --check=quiescence", DFS)
    run(f"reply-{size}-noslot", f"--size=reply-{size} --set CLAIM_ID=NoSlot", DFS, UNTIL_FAILURE)
    run(f"reply-{size}-noslot-q", f"--size=reply-{size} --set CLAIM_ID=NoSlot --check=quiescence", DFS)
    run(f"reply-{size}-noslot-shortest", f"--size=reply-{size} --set CLAIM_ID=NoSlot", SHORTEST)
    for short, design in [("raft", "Raft")]:
        run(f"{short}-{size}", f"--size={size} --set LOG_DESIGN={design}", DFS)
        run(f"{short}-{size}-q", f"--size={size} --set LOG_DESIGN={design} --check=quiescence", DFS)
        run(f"{short}-{size}-noslot", f"--size={size} --set LOG_DESIGN={design} --set CLAIM_ID=NoSlot", DFS, UNTIL_FAILURE)
        run(f"{short}-{size}-noslot-q", f"--size={size} --set LOG_DESIGN={design} --set CLAIM_ID=NoSlot --check=quiescence", DFS)
    run(f"raft-{size}-noslot-shortest", f"--size={size} --set LOG_DESIGN=Raft --set CLAIM_ID=NoSlot", SHORTEST)

section("5. Removing the fence at the reply, the shortest failing runs, and the rules the main case might make redundant")
run("reply-gonly-recheck-off", "--size=reply-gonly --set RECHECK=off", SHORTEST)
run("reply-slice-c-recheck-off", "--size=reply-slice", faults["c"], "--set RECHECK=off", DFS)
run("reply-slice-s-recheck-off", "--size=reply-slice", faults["s"], "--set RECHECK=off", DFS)
run("reply-gonly-recheck-off-q", "--size=reply-gonly --set RECHECK=off --check=quiescence", SHORTEST)
run("reply-gonly-view-shortest", "--size=reply-gonly", SHORTEST)
run("reply-gonly-fixoff", "--size=reply-gonly --set FIX=Off", DFS)
run("reply-gonly-fixoff-q", "--size=reply-gonly --set FIX=Off --check=quiescence", DFS)
run("reply-gonly-adopt-written", "--size=reply-gonly --set ADOPTS=1 --set ADOPT=AsWritten", DFS)
run("reply-gonly-adopt-written-q", "--size=reply-gonly --set ADOPTS=1 --set ADOPT=AsWritten --check=quiescence", DFS)

section("6. The named choices' second values under the main case")
run("reply-gclose-amo-q", "--size=reply-gclose --set MSG_SEND=AtMostOnce --check=quiescence", DFS)
run("reply-gclose-nextneeded-fair", "--size=reply-gclose --set TAKEOVER=WhenNextNeeded --set RELOADS=0 --check=fair")
run("reply-slice-c-notenforced", "--size=reply-slice", faults["c"], "--set UNIQUE_KEY=NotEnforced", DFS)
run("reply-gonly-unkeyed", "--size=reply-gonly --set CLIENT_RETRY=UnkeyedErrorMayHaveApplied", DFS)
print("\n".join(lines))
