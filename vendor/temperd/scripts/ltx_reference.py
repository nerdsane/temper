#!/usr/bin/env python3
"""Check temperd's change files with the reference LTX implementation.

Everything judging the files here is github.com/superfly/ltx at a pinned version, or
SQLite: `ltx verify`, `ltx apply`, and the Go encoder through scripts/ltx_vectors. It
needs Go and the network, so it is not part of scripts/check.sh. The committed vectors
let check.sh test the other direction without either.

Every check has a false input that must fail, or a passing run says nothing.
"""

import argparse
import os
from pathlib import Path
import shutil
import sqlite3
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from conformance import BINARY, ROOT, Failure, build, run

LTX_VERSION = "v0.5.3"
VECTORS = ROOT / "crates" / "dst" / "tests" / "vectors"
TOOL = ROOT / "scripts" / "ltx_vectors"


def tools(work):
    """Build the reference command and the generator into `work`."""
    env = dict(os.environ, GOBIN=str(work))
    subprocess.run(
        ["go", "install", f"github.com/superfly/ltx/cmd/ltx@{LTX_VERSION}"],
        env=env,
        check=True,
        cwd=work,
    )
    subprocess.run(["go", "build", "-o", work / "ltx_vectors", "."], check=True, cwd=TOOL)
    return work / "ltx", work / "ltx_vectors"


def vectors(work, ltx, generator):
    """The committed vectors are what the reference writes, and it accepts them."""
    again = work / "vectors"
    again.mkdir()
    # Made with SQLite once, and the one input the generator reads.
    shutil.copy(VECTORS / "real.sqlite", again)
    run([generator, "generate", again])
    for kept in sorted(VECTORS.iterdir()):
        if (again / kept.name).read_bytes() != kept.read_bytes():
            raise Failure(f"{kept.name} is not what the reference writes")
    files = sorted(VECTORS.glob("*.ltx"))
    run([ltx, "verify", *files])
    run([generator, "recode", *files])
    print(f"{len(files)} vectors: regenerated alike, verified, recoded to the same bytes")


def must_fail(args, what):
    if run(args, check=False).returncode == 0:
        raise Failure(f"the reference accepted {what}")


def apply_all(ltx, files, db):
    db.unlink(missing_ok=True)
    run([ltx, "apply", "-db", db, *files], timeout=1800)
    return db.read_bytes()


def intact(image, work):
    """SQLite's own opinion of a database the reference tool wrote."""
    copy = work / "check.sqlite"
    copy.write_bytes(image)
    for leftover in ("check.sqlite-wal", "check.sqlite-shm"):
        (work / leftover).unlink(missing_ok=True)
    connection = sqlite3.connect(copy)
    try:
        result = connection.execute("PRAGMA integrity_check").fetchall()
    finally:
        connection.close()
    if result != [("ok",)]:
        raise Failure(f"integrity_check said {result}")


def txid(path):
    return int(path.name.split(".")[0])


def folder(work, ltx, generator, directory, totals):
    """One epoch folder: each file alone, then the run from TXID 1 together."""
    files = sorted((p for p in directory.iterdir() if p.is_file()), key=txid)
    run([ltx, "verify", *files])
    run([generator, "recode", *files])
    totals["files"] += len(files)
    totals["bytes"] += sum(p.stat().st_size for p in files)
    totals["snapshots"] += sum(p.suffix == ".snapshot" for p in files)

    image_file = directory.with_name(directory.name + ".image")
    if not image_file.exists():
        return
    expected = image_file.read_bytes()
    chain = []
    for want, file in enumerate(files, 1):
        if txid(file) != want:
            break
        chain.append(file)
    db = work / "applied.sqlite"
    totals["epochs"] += 1

    if apply_all(ltx, chain, db) != expected:
        raise Failure(f"{directory}: the whole run applies to another database")
    newest = max(i for i, p in enumerate(chain) if p.suffix == ".snapshot")
    if newest and apply_all(ltx, chain[newest:], db) != expected:
        raise Failure(f"{directory}: the newest snapshot applies to another database")
    totals["from a later snapshot"] += bool(newest)
    intact(expected, work)

    # False inputs. Leave out a file that changed something: its successor's pre-apply
    # checksum no longer matches the database. Damage a file's header, which must be
    # refused. And damage a byte of its pages: the format checksums pages uncompressed,
    # so the reference may accept that, but only if the database comes out the same.
    for index in range(1, len(chain) - 1):
        if chain[index].suffix != ".snapshot" and chain[index + 1].suffix != ".snapshot":
            db.unlink(missing_ok=True)
            must_fail(
                [ltx, "apply", "-db", db, *chain[: index], *chain[index + 1 :]],
                f"a run without {chain[index]}",
            )
            totals["gaps refused"] += 1
            break
    damaged = work / "damaged.ltx"
    original = chain[-1].read_bytes()
    data = bytearray(original)
    data[33] ^= 1  # The timestamp, which nothing but the checksum protects.
    damaged.write_bytes(data)
    must_fail([ltx, "verify", damaged], f"a damaged header in {chain[-1]}")
    totals["damage refused"] += 1
    data = bytearray(original)
    data[len(data) // 2] ^= 1
    damaged.write_bytes(data)
    if run([ltx, "verify", damaged], check=False).returncode:
        totals["damage refused"] += 1
    else:
        if apply_all(ltx, [*chain[:-1], damaged], db) != expected:
            raise Failure(f"damage to {chain[-1]} passed and changed the database")
        totals["damage harmless"] += 1


def storms(work, ltx, generator, seeds, steps):
    """Files from real storms, with crashes, handoffs, restores and log resets in them."""
    totals = dict.fromkeys(
        ["files", "bytes", "snapshots", "epochs", "from a later snapshot",
         "gaps refused", "damage refused", "damage harmless"],
        0,
    )
    for seed in range(seeds):
        out = work / f"storm-{seed}"
        run([BINARY, "export", seed, steps, out], timeout=600)
        for directory in sorted(out.rglob("e*")):
            if directory.is_dir():
                folder(work, ltx, generator, directory, totals)
        shutil.rmtree(out)
    print(f"{seeds} storms of {steps} steps: {totals}")
    if not (totals["epochs"] and totals["from a later snapshot"] and totals["gaps refused"]):
        raise Failure(f"these storms tested too little: {totals}")


def lock_page(work, ltx):
    """A snapshot past the page SQLite never stores, written by temperd's encoder."""
    out = work / "lock-page.ltx"
    run([BINARY, "lock-page-file", out], timeout=1800)
    run([ltx, "verify", out], timeout=1800)
    db = work / "lock-page.sqlite"
    run([ltx, "apply", "-db", db, out], timeout=1800)
    print(f"snapshot past the lock page: {out.stat().st_size} bytes verified and applied")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seeds", type=int, default=50)
    parser.add_argument("--steps", type=int, default=1000)
    parser.add_argument("--skip-lock-page", action="store_true", help="it needs 2 GiB of memory")
    args = parser.parse_args()
    build()
    with tempfile.TemporaryDirectory(prefix="ltx-reference-") as temporary:
        work = Path(temporary)
        ltx, generator = tools(work)
        vectors(work, ltx, generator)
        storms(work, ltx, generator, args.seeds, args.steps)
        if not args.skip_lock_page:
            lock_page(work, ltx)
    print(f"the reference, github.com/superfly/ltx {LTX_VERSION}, accepts temperd's files")


if __name__ == "__main__":
    try:
        main()
    except Failure as e:
        sys.exit(str(e))
