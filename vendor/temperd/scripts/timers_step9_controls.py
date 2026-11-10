#!/usr/bin/env python3
"""Show that each real-process timer test can fail: plant one fault at a time in a scratch copy and
run the test that should notice it. Each must fail, and the unchanged copy must pass.

    python3 scripts/timers_step9_controls.py --work DIR [--only NAME ...]

The tests use real time, so run this with nothing beside it.
"""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[1]
ROUTER = "crates/messaging/src/router.rs"
EXECUTION = "crates/execution/src/core.rs"
TIMERS = "crates/timers/src/core.rs"
PREFIX = "timer_workload::"
ALL = [
    "one_scanner_process_wakes_actors_held_by_other_processes",
    "with_no_scanner_an_unloaded_actor_stays_unloaded_and_its_entry_stays",
    "killing_the_scanner_process_moves_the_scan_to_another_process",
    "killing_a_holder_process_moves_its_actors_when_its_lease_ends",
    "a_whole_cluster_killed_and_replaced_fires_what_came_due",
    "each_change_that_needs_an_entry_waits_for_its_put",
    "a_stuck_entry_put_holds_its_own_actor_and_no_other",
    "a_due_timer_takes_its_turn_beside_a_flood_of_messages",
]
# (name, what it does, the edits, the tests that must fail)
WAKE_ARM = """            EngineOutput::Wake { actor, entry } => {
                self.todo.push_back(Todo::Wake {
                    actor: actor.clone(),
                    entry: entry.clone(),
                });
                return;
"""
FAULTS = [
    ("wake-lost-in-router", "The router drops every wake a scan hands it",
     [(ROUTER, WAKE_ARM, """            EngineOutput::Wake { actor, entry } => {
                let _ = (actor, entry);
                return;
""")],
     ["one_scanner_process_wakes_actors_held_by_other_processes",
      "killing_the_scanner_process_moves_the_scan_to_another_process",
      "killing_a_holder_process_moves_its_actors_when_its_lease_ends",
      "a_whole_cluster_killed_and_replaced_fires_what_came_due"]),
    ("wake-stays-on-scanner", "A wake goes to the scanner's own engine, and never takes the send loop",
     [(ROUTER, WAKE_ARM, """            EngineOutput::Wake { actor, entry } => {
                self.todo.push_back(Todo::Engine(EngineInput::Wake {
                    actor: actor.clone(),
                    entry: entry.clone(),
                }));
                return;
""")],
     ["one_scanner_process_wakes_actors_held_by_other_processes"]),
    ("scanner-never-replaced", "An expired scanner record is never taken",
     [(TIMERS, """                    Ok(_) => {
                        self.reached.hit(Probe::ScannerExpired);
                        (Condition::Matches(etag), false)
                    }
""", """                    Ok(_) => {
                        self.reached.hit(Probe::ScannerExpired);
                        return;
                    }
""")],
     ["killing_the_scanner_process_moves_the_scan_to_another_process",
      "a_whole_cluster_killed_and_replaced_fires_what_came_due"]),
    ("every-node-scans", "Every node scans, whoever holds the record",
     [(TIMERS, """    pub fn is_scanner(&self, now: Now) -> bool {
        self.scanner_until.is_some_and(|t| now.wall_ms < t)
""", """    pub fn is_scanner(&self, now: Now) -> bool {
        let _ = (now, self.scanner_until);
        self.config.elect
""")],
     ["one_scanner_process_wakes_actors_held_by_other_processes"]),
    ("elect-always", "A node with the election off takes part anyway",
     [(TIMERS, "self.elect_at = self.config.elect.then_some(now.mono_ms);", "self.elect_at = Some(now.mono_ms);")],
     ["with_no_scanner_an_unloaded_actor_stays_unloaded_and_its_entry_stays"]),
    ("commit-skips-entry", "A commit does not wait for its entry",
     [(TIMERS, """            retire: old.into_iter().collect(),
            wait: true,
""", """            retire: old.into_iter().collect(),
            wait: false,
""")],
     ["each_change_that_needs_an_entry_waits_for_its_put",
      "a_stuck_entry_put_holds_its_own_actor_and_no_other"]),
    ("no-entry-limit", "A run waits for its entry with no limit",
     [(TIMERS, """            _ if now.mono_ms >= put.limit => {
""", """            _ if now.mono_ms >= u64::MAX - put.limit => {
""")],
     ["a_stuck_entry_put_holds_its_own_actor_and_no_other"]),
    ("messages-first", "A message never gives way to a due timer",
     [(EXECUTION, """                (false, true) if s.last_turn == Turn::Timer => RunKind::Message,
                (false, true) => RunKind::Timer,
""", """                (false, true) => RunKind::Message,
""")],
     ["a_due_timer_takes_its_turn_beside_a_flood_of_messages"]),
]


def run(args, cwd, env, timeout):
    try:
        p = subprocess.run(args, cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                           errors="replace", timeout=timeout)
        return p.returncode, p.stdout
    except subprocess.TimeoutExpired as e:
        return None, (e.stdout or b"").decode(errors="replace") if isinstance(e.stdout, bytes) else (e.stdout or "")


def test_binary(cwd, env):
    code, out = run(["cargo", "test", "-p", "temperd-runtime", "--test", "messaging", "--profile", "timed", "--no-run",
                     "--message-format=json-render-diagnostics", "-j", "6"], cwd, env, 1800)
    if code:
        return None, out[-3000:]
    for line in out.splitlines():
        if line.startswith("{"):
            m = json.loads(line)
            if m.get("reason") == "compiler-artifact" and m.get("executable") and m["target"]["name"] == "messaging":
                return m["executable"], ""
    return None, "no test binary"


def one_test(binary, name, cwd, env):
    began = time.monotonic()
    code, out = run([binary, "--exact", PREFIX + name, "--test-threads=1", "--nocapture"], cwd, env, 300)
    return code, time.monotonic() - began, out


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--work", type=Path, required=True)
    p.add_argument("--only", nargs="*")
    a = p.parse_args()
    copy = a.work / "copy"
    # A kept build could hold a planted fault, because a copy keeps its files' old times.
    shutil.rmtree(copy, ignore_errors=True)
    shutil.rmtree(a.work / "target", ignore_errors=True)
    shutil.copytree(ROOT, copy, ignore=shutil.ignore_patterns("target", ".git", ".claude", "__pycache__"))
    env = dict(os.environ, CARGO_TARGET_DIR=str(a.work / "target"), CARGO_TERM_COLOR="never",
               TMPDIR=str(a.work))
    crate = copy / "crates/runtime"
    binary, why = test_binary(copy, env)
    if not binary:
        sys.exit(why)
    results = []
    failed_controls = 0
    if not a.only:
        for name in ALL:
            code, took, out = one_test(binary, name, crate, env)
            print(f"unchanged {name}: {'ok' if code == 0 else 'FAILED'} {took:.0f}s", flush=True)
            if code != 0:
                print(out[-3000:], flush=True)
                failed_controls += 1
            results.append(dict(fault=None, test=name, code=code, seconds=round(took)))
    for fault, what, edits, tests in FAULTS:
        if a.only and fault not in a.only:
            continue
        saved = {}
        for path, old, new in edits:
            target = copy / path
            text = target.read_text()
            saved.setdefault(path, text)
            assert text.count(old) == 1, (fault, path, text.count(old), old[:70])
            target.write_text(text.replace(old, new))
        binary, why = test_binary(copy, env)
        if not binary:
            sys.exit(f"{fault} does not build: {why}")
        for name in tests:
            code, took, out = one_test(binary, name, crate, env)
            caught = code != 0
            line = next((line for line in out.splitlines() if "panicked at" in line or "not within" in line), "")
            print(f"{fault} / {name}: {'caught' if caught else 'NOT CAUGHT'} {took:.0f}s {line[:170]}", flush=True)
            failed_controls += not caught
            results.append(dict(fault=fault, what=what, test=name, caught=caught, seconds=round(took)))
        for path, text in saved.items():
            (copy / path).write_text(text)
    (a.work / "results.json").write_text(json.dumps(results, indent=1))
    print(f"{failed_controls} controls did not go as they should")
    sys.exit(1 if failed_controls else 0)


if __name__ == "__main__":
    main()
