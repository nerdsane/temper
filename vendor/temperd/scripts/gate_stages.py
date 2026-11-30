#!/usr/bin/env python3
"""Run the commands of scripts/check.sh one stage at a time, timing each. Nothing in the tree changes.

    run_stages.py OUTDIR [--only a,b] [--skip a,b]
Writes OUTDIR/<stage>.log and appends a line per stage to OUTDIR/stages.jsonl.
"""
import json, os, subprocess, sys, time
ROOT = os.getcwd()
CR = "-p temperd-probe -p temperd-ownership -p temperd-storage -p temperd-simdisk -p temperd-timers -p temperd-execution -p temperd-dst -p temperd-s3 -p temperd-postgres -p temperd-loopback -p temperd-runtime -p temperd-messaging"
ACTOR = "-p temperd -p temperd-testing -p temperd-macros"
STAGES = [
 ("fmt", f"cargo fmt {CR} {ACTOR} -- --check"),
 ("clippy", f"cargo clippy {CR} {ACTOR} --all-targets -- -D warnings"),
 ("opt_outs", "bash scripts/check_opt_outs.sh"),
 ("determinism_all_targets", f"cargo determinism check {CR} --all-targets"),
 ("determinism_actor", f"cargo determinism check {ACTOR}"),
 ("determinism_default", "cargo determinism check"),
 ("spawn_forms", "forms=$(cd scripts/spawn_forms && cargo determinism check 2>&1 | grep -c '^error: call to nondeterministic' || true); echo forms=$forms; [ \"$forms\" = 15 ]"),
 ("api_compile_tests", "python3 scripts/api_compile_tests.py"),
 ("api_models", "python3 scripts/api_models.py --only scenarios,races"),
 ("cargo_test", "python3 scripts/run_tests.py"),
 ("conformance", "python3 scripts/conformance.py check"),
 ("storage_models", "python3 scripts/storage_models.py"),
 ("storage_conformance", "python3 scripts/storage_conformance.py"),
 ("execution_models", "python3 scripts/execution_models.py"),
 ("execution_conformance", "python3 scripts/execution_conformance.py"),
 ("messaging_models", "python3 scripts/messaging_models.py --json {out}/messaging_models.jsonl"),
 ("messaging_controls", "python3 scripts/messaging_controls.py --protocol-samples 5000 --seeds 4 --json {out}/messaging_controls.json"),
 ("messaging_refinement", "python3 scripts/messaging_refinement.py"),
 ("messaging_conformance", "python3 scripts/messaging_conformance.py"),
 ("timers_models", "python3 scripts/timers_models.py"),
 ("timers_conformance", "python3 scripts/timers_conformance.py"),
 ("actor_conformance", "python3 scripts/actor_conformance.py"),
]
def cpu():
    v = list(map(int, open('/proc/stat').readline().split()[1:9]))
    return (sum(v)-v[3]-v[4])/os.sysconf('SC_CLK_TCK')
out = sys.argv[1]; os.makedirs(out, exist_ok=True)
args = sys.argv[2:]
only = args[args.index('--only')+1].split(',') if '--only' in args else None
skip = args[args.index('--skip')+1].split(',') if '--skip' in args else []
began = time.time(); failed = 0
for name, cmd in STAGES:
    if (only and name not in only) or name in skip: continue
    c0 = cpu(); l0 = os.getloadavg()[0]; t0 = time.time()
    with open(f"{out}/{name}.log", "w") as log:
        p = subprocess.Popen(["bash", "-c", "set -euo pipefail; " + cmd.format(out=out)], cwd=ROOT, stdout=log, stderr=subprocess.STDOUT)
        _, status, ru = os.wait4(p.pid, 0)
    code = os.waitstatus_to_exitcode(status)
    rec = dict(stage=name, wall=round(time.time()-t0,1), machine_cpu=round(cpu()-c0,1), child_cpu=round(ru.ru_utime+ru.ru_stime,1), max_rss_gb=round(ru.ru_maxrss/2**20,2), load_before=round(l0,2), load_after=round(os.getloadavg()[0],2), exit=code, t0=int(t0))
    open(f"{out}/stages.jsonl","a").write(json.dumps(rec)+"\n")
    print(json.dumps(rec), flush=True)
    if code: failed += 1; break
print(json.dumps(dict(total_wall=round(time.time()-began,1), failed=failed)), flush=True)
