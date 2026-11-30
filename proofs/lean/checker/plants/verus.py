#!/usr/bin/env python3
"""Hands each plant of `plants/rust.py` to Verus, which holds the Rust to `lean.rs`, in place of the cases, which hold it
to Lean. A plant that makes the checker take more than Lean's takes must fail its proof, and one that passes is either
one that only refuses more, since every promise runs one way, or a hole in a promise. It is run by hand on a machine
with the pinned Verus, and needs nothing built: it opens a copy of the crate for each plant, and verifies only the module
the plant is in, against what `--built` holds of the crates it uses.

usage: plants/verus.py --built <dir of each used crate's .vir and .rlib> [--workers n] [plant name ...]
(writes plants_verus.out when run on all of them)
"""
import argparse
import ast
import concurrent.futures
import os
import queue
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
ROOT = HERE.parent.parent.parent
# The reader's plants are the reader's: its proof says what they would, and the cases hold them.
SKIPPED = {"crates/temper-check/src/checker/text.rs"}


def plants():
    tree = ast.parse((HERE / "plants/rust.py").read_text())
    names, found = {}, []
    for node in tree.body:
        if isinstance(node, ast.Assign) and isinstance(node.targets[0], ast.Name):
            if node.targets[0].id == "PLANTS":
                for item in node.value.elts:
                    name, file, old, new = item.elts
                    found.append((ast.literal_eval(name), names[file.id], ast.literal_eval(old), ast.literal_eval(new)))
            elif isinstance(node.value, ast.Constant):
                names[node.targets[0].id] = node.value.value
    return found


def crate_and_module(file):
    crate = file.split("/")[1]
    module = Path(file).stem
    if module == "mod":
        return crate, "checker"
    if crate == "temper-step":
        return crate, module
    return crate, "checker::" + module


def used_by(crate, seen):
    text = (ROOT / "crates" / crate / "Cargo.toml").read_text()
    for used in re.findall(r"^(temper-[a-z-]*) *=", text, flags=re.M):
        if used not in seen:
            seen.add(used)
            used_by(used, seen)
    return seen


def run_one(plant, work, built, verus):
    name, file, old, new = plant
    crate, module = crate_and_module(file)
    shutil.rmtree(work, ignore_errors=True)
    shutil.copytree(ROOT / "crates" / crate, work / crate)
    path = work / file.removeprefix("crates/")
    text = path.read_text()
    if text.count(old) != 1:
        return "does not apply", ""
    path.write_text(text.replace(old, new))
    sources = [str(found) for found in (work / crate / "src").rglob("*.rs")]
    subprocess.run(["python3", "-I", str(ROOT / "checks/core-proofs/open_marks.py"), "open", *sources], check=True)
    imports = []
    for used in sorted(used_by(crate, set())):
        lib = used.replace("-", "_")
        imports += ["--import", f"{lib}={built}/{lib}.vir", "--extern", f"{lib}={built}/lib{lib}.rlib"]
    command = [verus, "--no-cheating", "--num-threads", "2", "--crate-type=lib", "--crate-name", crate.replace("-", "_"),
               "--edition=2024", "-L", built, *imports, "--verify-module", module, str(work / crate / "src/lib.rs")]
    done = subprocess.run(command, capture_output=True, text=True, cwd=work)
    said = done.stdout + done.stderr
    counted = re.search(r"verification results:: \d+ verified, (\d+) errors", said)
    if not counted:
        first = next((line for line in said.split("\n") if line.startswith("error")), "")
        return "does not build", first[:120]
    return ("passes", "") if counted.group(1) == "0" else ("fails its proof", "")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--built", required=True)
    parser.add_argument("--workers", type=int, default=4)
    parser.add_argument("names", nargs="*")
    asked = parser.parse_args()
    verus = shutil.which("verus")
    chosen = [one for one in plants() if one[1] not in SKIPPED and (not asked.names or one[0] in asked.names)]
    workers = queue.Queue()
    scratch = Path(tempfile.mkdtemp())
    for at in range(asked.workers):
        workers.put(scratch / str(at))

    def one(plant):
        work = workers.get()
        try:
            return plant[0], run_one(plant, work, asked.built, verus)
        finally:
            workers.put(work)

    with concurrent.futures.ThreadPoolExecutor(asked.workers) as pool:
        lines = [f"{verdict:16} {name} {detail}".rstrip() for name, (verdict, detail) in pool.map(one, chosen)]
    shutil.rmtree(scratch, ignore_errors=True)
    print("\n".join(lines))
    if not asked.names:
        (HERE / "plants_verus.out").write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
