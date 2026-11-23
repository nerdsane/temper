"""Builds every tie model checks/79-models-of-the-rest walks (build only, not the walk).

usage: python3 -I .github/build-79-ties.py

Reads the tie list from checks/models-of-the-rest/walks.txt, the same file checks/79-models-of-the-rest reads, so there
is no second hand-kept list. Builds every listed tie in order and reports every failure before exiting non-zero.
"""

import os
import subprocess
import sys
import time
from pathlib import Path

WALKS = Path("checks/models-of-the-rest/walks.txt")


def ties_from(walks):
    rows = [line for line in walks.read_text(encoding="utf-8").splitlines() if line.strip() and not line.startswith("#")]
    if not rows:
        print(f"build-79-ties: {walks} names no tie", file=sys.stderr)
        sys.exit(2)
    ties = []
    seen = set()
    for row in rows:
        fields = [field.strip() for field in row.split("|")]
        if len(fields) != 3 or not fields[0]:
            print(f"build-79-ties: {walks}: malformed row: {row}", file=sys.stderr)
            sys.exit(2)
        tie = fields[0]
        if tie not in seen:
            seen.add(tie)
            ties.append(tie)
    return ties


def main():
    ties = ties_from(WALKS)
    target = str(Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve())
    env = dict(os.environ, CARGO_TARGET_DIR=target)
    failed = []
    total = time.monotonic()
    for tie in ties:
        manifest = Path("models") / tie / "Cargo.toml"
        if not manifest.is_file():
            print(f"build-79-ties: {tie}: missing manifest {manifest}", file=sys.stderr)
            failed.append(tie)
            continue
        start = time.monotonic()
        print(f"build-79-ties: building {tie} ({manifest})", flush=True)
        built = subprocess.run(
            ["cargo", "build", "--locked", "--manifest-path", str(manifest)],
            env=env,
        )
        took = time.monotonic() - start
        if built.returncode != 0:
            print(f"build-79-ties: FAIL {tie} (exit {built.returncode}, {took:.1f}s)", file=sys.stderr, flush=True)
            failed.append(tie)
        else:
            print(f"build-79-ties: ok {tie} ({took:.1f}s)", flush=True)
    if failed:
        print(
            f"build-79-ties: {len(failed)} of {len(ties)} tie models failed to build: {', '.join(failed)}",
            file=sys.stderr,
        )
        return 1
    print(f"build-79-ties: all {len(ties)} tie models built ({time.monotonic() - total:.1f}s)", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
