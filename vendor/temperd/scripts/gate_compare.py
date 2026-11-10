#!/usr/bin/env python3
"""Compare what two gate runs covered, from their stage logs.

    python3 scripts/gate_compare.py BEFORE_DIR AFTER_DIR

Each folder holds one log per stage. Times, paths, thread numbers and order are ignored. What stays is
what the coverage bar compares: test names and results, scenario counts, traces and checkpoints,
journals and facts, false inputs rejected, TLC states and depth, violations, and search rates. The
states a TLC run counted before it found a violation change from run to run, because its workers race
to the first one, so only the violation is compared. A search stopped by its time limit may reach
more states and may not reach fewer. TLC's depth also comes from that race: the same 26,949,544 states
of Model 1 on the same scripts report depth 39 on one run and 40 on another. Depth is shown when it differs, with the states it belongs to compared exactly. Exits nonzero if the second run covered less, has no log for a stage of the first, or has a stage that exited nonzero. Static stages print little, so for them the log and the exit code are the evidence.
"""

import json
import os
import re
import sys

TIME = re.compile(r"(, )?\b\d+(\.\d+)?m?s\b")
PATH_LIKE = re.compile(r"(?<![\w.])/\S+")
DEPTH = re.compile(r"^(.*: [\d,]+ distinct states), depth (\d+)(.*)$")


def merged_name(stage):
    if stage.startswith("cargo_test"):
        return "cargo_test"
    if stage.startswith("messaging_models"):
        return "messaging_models"
    if stage in ("determinism_all_targets", "determinism_actor", "determinism_default", "spawn_forms", "determinism"):
        return "determinism"
    return stage


def test_lines(path):
    """Test names by binary, from `cargo test` or scripts/run_tests.py."""
    lines, binary = [], "?"
    for line in open(path, errors="replace"):
        line = line.rstrip()
        running = re.match(r"\s+Running .*deps/([a-z_0-9]+?)-", line)
        doc = re.match(r"\s+Doc-tests (\S+)", line)
        if running:
            binary = running.group(1)
        elif doc:
            binary = "doc-" + doc.group(1)
        own = re.match(r"test \S+ \S+ (\S+) :: (.+?) \.\.\. (ok|FAILED|ignored)", line)
        if own:
            lines.append(f"{own.group(1).replace('-', '_')} :: {own.group(2)} :: {own.group(3)}")
            continue
        cargo = re.match(r"test (.+?) \.\.\. (ok|FAILED|ignored)", line)
        if cargo:
            lines.append(f"{binary} :: {cargo.group(1)} :: {cargo.group(2)}")
    return lines


def log_lines(stage, path):
    lines = []
    for line in open(path, errors="replace"):
        line = line.rstrip()
        if not line or line.startswith(("Artifacts:", "   Compiling", "    Finished", "    Blocking", "built in")):
            continue
        if "Compiling" in line or "Downloaded" in line:
            continue
        line = TIME.sub("", line)
        line = re.sub(r"slowest\s*", "slowest ", line)
        line = re.sub(r"TLC reports a violation of (\w+), [\d,]+ states", r"TLC reports a violation of \1", line)
        line = PATH_LIKE.sub("PATH", line)
        lines.append(re.sub(r"\s+", " ", line).strip())
    return lines


def record(run):
    found = {}
    limited = {}
    depths = {}
    for name in sorted(os.listdir(run)):
        if not name.endswith(".log") or name.startswith("build"):
            continue
        stage = name[:-4]
        path = os.path.join(run, name)
        if merged_name(stage) == "cargo_test":
            found.setdefault("cargo_test", []).extend(test_lines(path))
        elif stage in ("clippy", "determinism_all_targets", "determinism_actor", "determinism_default", "determinism", "fmt", "opt_outs", "spawn_forms"):
            found.setdefault(merged_name(stage), []).extend(l for l in log_lines(stage, path) if l.startswith(("forms=", "error")))
        else:
            for line in log_lines(stage, path):
                reach = re.match(r"(.*): ([\d,]+) distinct states, no violation, stopped by the time limit", line)
                if reach:
                    limited[reach.group(1)] = int(reach.group(2).replace(",", ""))
                    continue
                depth = DEPTH.match(line)
                if depth:
                    depths[depth.group(1)] = int(depth.group(2))
                    line = depth.group(1) + depth.group(3)
                found.setdefault(merged_name(stage), []).append(line)
    return found, limited, depths


def ran(run):
    """The merged stages with a log in this run, and any stage that did not exit 0."""
    stages = {merged_name(name[:-4]) for name in os.listdir(run) if name.endswith(".log") and not name.startswith("build")}
    failed = []
    path = os.path.join(run, "stages.jsonl")
    if os.path.exists(path):
        for line in open(path):
            done = json.loads(line)
            if "stage" in done and done.get("exit") != 0:
                failed.append(done["stage"])
    return stages, failed


def main():
    before, before_limited, before_depths = record(sys.argv[1])
    after, after_limited, after_depths = record(sys.argv[2])
    worse = 0
    stages_before, _ = ran(sys.argv[1])
    stages_after, failed = ran(sys.argv[2])
    for stage in sorted(stages_before - stages_after):
        worse += 1
        print(f"{stage}: NO LOG in the second run")
    for stage in failed:
        worse += 1
        print(f"{stage}: EXIT NOT ZERO in the second run")
    for stage in sorted(set(before) | set(after)):
        x, y = sorted(before.get(stage, [])), sorted(after.get(stage, []))
        if x == y:
            print(f"{stage}: same ({len(x)} lines)")
            continue
        worse += 1
        print(f"{stage}: DIFFERS")
        for line in sorted(set(x) - set(y))[:30]:
            print(f"  only before: {line[:180]}")
        for line in sorted(set(y) - set(x))[:30]:
            print(f"  only after:  {line[:180]}")
    for name, states in before_limited.items():
        reached = after_limited.get(name)
        verdict = "equal or better" if reached is not None and reached >= states else "WORSE"
        worse += verdict == "WORSE"
        print(f"{name}: stopped at its limit at {states} states before and {reached} after, {verdict}")
    for name in sorted(set(before_depths) | set(after_depths)):
        x, y = before_depths.get(name), after_depths.get(name)
        if x != y:
            print(f"{name}: depth {x} before and {y} after")
    sys.exit(1 if worse else 0)


if __name__ == "__main__":
    main()
