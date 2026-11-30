#!/usr/bin/env python3
"""The control for the store contract on Postgres: take the tag check out of the replace statement, and a script must go red.

    python3 scripts/postgres_contract_control.py [--out DIR] [--prefix NAME-] [--keep-worktree]

This makes a scratch git worktree of the current HEAD, replaces `AND etag = $4` in the replace statement with a condition that always holds in
`crates/postgres/src`, and runs the contract's Postgres leg there through `scripts/postgres_tests.py`. It then
runs the same leg on HEAD as written. The control holds when:

- as written, every Postgres test of `crates/s3/tests/contract.rs` passes, and
- with the check removed, `postgres::every_conditional_outcome_matches_the_simulated_bucket` fails at the
  comparison, with the store answering `Stored` where the simulated bucket answers `Conflict`.

The working tree is never touched: the change is made in the scratch worktree only, which is removed at the end.
It needs Docker, as the runner does. Not part of `scripts/check.sh` or `check_fast.py`.
"""

import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[1]
# The condition that makes a replace conditional. The statement is on tab 8 of the plan:
# UPDATE objects SET ... WHERE key = $1 AND etag = $4 AND <checksum>.
TAG_CHECK = re.compile(r"AND etag = \$4")
# What takes its place: no condition on the tag, with $4 still typed, so the statement still prepares and the
# script goes red for the right reason, a replace that stores, rather than a statement Postgres refuses.
NO_CHECK = "AND $4::text IS NOT NULL"
SCRIPT = "postgres::every_conditional_outcome_matches_the_simulated_bucket"
WHY = "the store answered Stored"


def run_leg(tree, out, prefix, target=None):
    """Run the contract's Postgres leg from this tree. Answer {test: verdict} and the runner's exit code.

    The sabotaged tree builds into a target folder of its own. Cargo records a package's files relative to the
    package, so a build of the same crates from another folder into the same target can leave the sabotaged
    library looking fresh to a later build of the real tree, which then links it. That happened once.
    """
    env = dict(os.environ, CARGO_TARGET_DIR=str(target)) if target else None
    p = subprocess.run(
        [sys.executable, str(tree / "scripts/postgres_tests.py"), "--test", "temperd-s3/contract", "--filter", "postgres::",
         "--profile", "dev", "--prefix", prefix, "--out", str(out)],
        cwd=tree, env=env)
    results = json.loads((out / "results.json").read_text()) if (out / "results.json").exists() else []
    return {r["test"]: r["verdict"] for r in results}, p.returncode


def remove_tag_check(tree):
    """Take the tag check out of the replace statement. Exactly one must be there."""
    found = []
    for path in sorted((tree / "crates/postgres/src").rglob("*.rs")):
        text = path.read_text()
        hits = TAG_CHECK.findall(text)
        if hits:
            found.append((path, len(hits)))
            path.write_text(TAG_CHECK.sub(lambda _: NO_CHECK, text))
    if [n for _, n in found] != [1]:
        sys.exit(f"expected the replace statement's tag check exactly once in crates/postgres/src, found {found}")
    print(f"control: removed the tag check from {found[0][0].relative_to(tree)}", flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--out", type=Path, default=Path(tempfile.mkdtemp(prefix="pg-contract-control-")))
    p.add_argument("--prefix", default="temperd-pg-control-")
    p.add_argument("--keep-worktree", action="store_true")
    a = p.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    head = subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True).stdout.strip()
    print(f"control on {head}", flush=True)

    written, _ = run_leg(ROOT, a.out / "as-written", a.prefix)
    scratch = Path(tempfile.mkdtemp(prefix="pg-contract-control-tree-"))
    try:
        subprocess.run(["git", "worktree", "add", "--detach", str(scratch), head], cwd=ROOT, check=True)
        remove_tag_check(scratch)
        subprocess.run(["git", "diff", "--stat"], cwd=scratch, check=True)
        broken, _ = run_leg(scratch, a.out / "tag-check-removed", a.prefix, target=scratch / "target")
    finally:
        if not a.keep_worktree:
            subprocess.run(["git", "worktree", "remove", "--force", str(scratch)], cwd=ROOT)

    log = a.out / "tag-check-removed" / f"{SCRIPT}.0.log"
    why = log.exists() and WHY in log.read_text(errors="replace")
    checks = [
        ("as written, every Postgres test passes", bool(written) and all(v == "passed" for v in written.values())),
        (f"with the tag check removed, {SCRIPT} fails", broken.get(SCRIPT) == "FAILED"),
        (f"and it fails at the comparison: {WHY!r} in its log", why),
    ]
    print(f"as written: {written}", flush=True)
    print(f"tag check removed: {broken}", flush=True)
    for label, ok in checks:
        print(f"control: {label}: {'yes' if ok else 'NO'}", flush=True)
    held = all(ok for _, ok in checks)
    print(f"control {'holds' if held else 'DOES NOT HOLD'}. Logs: {a.out}", flush=True)
    sys.exit(0 if held else 1)


if __name__ == "__main__":
    main()
