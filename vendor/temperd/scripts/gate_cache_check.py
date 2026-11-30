#!/usr/bin/env python3
"""Show that changing an input of a stage changes its key in scripts/gate_cache.py.

Works on a copy of the repository's files in a temporary folder, so it can run beside a gate. Each
line names one change and says which stages it forces to run again. A line ends in BAD if a stage that
reads the changed input keeps its key, and the exit code is then nonzero.

    python3 scripts/gate_cache_check.py
"""

import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
SCRIPTS = Path(__file__).resolve().parent
ROOT = SCRIPTS.parent
SAMPLE = {"model": "messaging_models_exhaustive", "controls": "messaging_controls", "simulator": "messaging_conformance",
          "storage": "storage_models"}
COMMAND = "python3 scripts/stage.py"


def keys(work, path_dirs=(), extra_env=None):
    """The key of each sample stage, in a fresh process so that nothing is remembered."""
    env = {**os.environ, "GATE_CACHE_ROOT": str(work), **(extra_env or {})}
    env["PATH"] = os.pathsep.join([*map(str, path_dirs), env["PATH"]])
    code = ("import sys; sys.dont_write_bytecode = True; sys.path.insert(0, sys.argv[1]); import gate_cache\n"
            f"for stage in {sorted(SAMPLE.values())!r}: print(stage, gate_cache.key(stage, {COMMAND.split()!r}))\n")
    out = subprocess.run([sys.executable, "-c", code, str(SCRIPTS)], env=env, check=True, stdout=subprocess.PIPE, text=True).stdout
    return dict(line.split() for line in out.splitlines())


def changed(before, after):
    return sorted(stage for stage in before if before[stage] != after[stage])


def main():
    bad = 0
    with tempfile.TemporaryDirectory(prefix="gate-cache-check-") as temp:
        work = Path(temp) / "repo"
        listed = subprocess.run(["git", "ls-files", "-co", "--exclude-standard"], cwd=ROOT, check=True,
                                stdout=subprocess.PIPE, text=True).stdout.split()
        for name in listed:
            if (ROOT / name).is_file():
                (work / name).parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(ROOT / name, work / name)
        subprocess.run(["git", "init", "-q", str(work)], check=True)
        base = keys(work)
        if keys(work) != base:
            sys.exit("the same inputs gave two different keys")
        print(f"same inputs, same keys, over {len(listed)} files", flush=True)

        def report(what, after, expected):
            nonlocal bad
            found = changed(base, after)
            missing = sorted(set(expected) - set(found))
            bad += bool(missing)
            print(f"{what}: {len(found)} of {len(base)} sample stages rerun: {', '.join(found) or 'none'}"
                  f"{'  BAD, missing ' + ', '.join(missing) if missing else ''}", flush=True)

        everything = list(SAMPLE.values())
        rust = [SAMPLE["simulator"], SAMPLE["storage"]]
        models = [SAMPLE["model"], SAMPLE["controls"]]

        for name, expected in [("models/messaging.qnt", everything), ("scripts/messaging_tlc.py", everything),
                               ("crates/messaging/src/lib.rs", rust), ("Cargo.lock", rust), ("Cargo.toml", rust),
                               ("clippy.toml", rust), ("docs/simulation.md", [])]:
            path = work / name
            kept = path.read_bytes()
            path.write_bytes(kept + b"\n")
            report(f"one byte added to {name}", keys(work), expected)
            path.write_bytes(kept)

        added = work / "models/new_model.qnt"
        added.write_text("module new_model {}\n")
        report("a new file in models, not yet committed", keys(work), models)
        added.unlink()

        compiled = work / "scripts/__pycache__/gate_jobs.cpython-312.pyc"
        compiled.parent.mkdir()
        compiled.write_bytes(b"compiled during a run")
        report("a compiled Python file appears", keys(work), [])
        found = changed(base, keys(work))
        if found:
            bad += 1
            print(f"  BAD, a compiled file reran {', '.join(found)}", flush=True)
        shutil.rmtree(compiled.parent)

        for tool, expected in [("quint", everything), ("java", everything), ("node", everything),
                               ("rustc", rust), ("cargo", rust)]:
            shim = Path(temp) / f"shim-{tool}"
            shim.mkdir()
            program = shim / tool
            program.write_text(f'#!/bin/sh\necho "{tool} of another version"\n')
            program.chmod(program.stat().st_mode | stat.S_IEXEC)
            report(f"{tool} reports another version", keys(work, [shim]), expected)

        report("RUSTFLAGS set", keys(work, extra_env={"RUSTFLAGS": "-C opt-level=0"}), everything)
        report("JAVA_TOOL_OPTIONS set", keys(work, extra_env={"JAVA_TOOL_OPTIONS": "-Xmx1g"}), everything)
        report("MESSAGING_TLC_HEAP set", keys(work, extra_env={"MESSAGING_TLC_HEAP": "4G"}), everything)

        if keys(work) != base:
            sys.exit("restoring every change did not restore the keys")
        print("every change undone, the keys are back to the first ones", flush=True)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
