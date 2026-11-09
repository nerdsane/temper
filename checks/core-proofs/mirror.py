#!/usr/bin/env python3
"""Holds what Verus reads of Lean's checker to Lean's checker, as far as a program can without reading either.

`crates/temper-check/src/checker/lean.rs` and the mirror in `crates/temper-step/src/terms.rs` say in Verus what
`proofs/lean/checker/Checker/` says in Lean, and what ties a pair of them is someone reading both. This doesn't prove
they agree. It forces the reading: `mirror.txt` pins each pair's text, so neither side moves without someone saying
they read the two again, and every definition of the Lean a rule's code answers to has to be paired or say why not.

    mirror.py check     fails on a pair whose text moved, a definition with no line, or a line naming nothing
    mirror.py pin       writes the hashes again, for one who has read what moved

A line of mirror.txt is one of:

    <hash> <lean file>:<def>[,<def>...] <= <rust names, comma-separated>
    <hash> @<a whole file> <= <rust names, comma-separated>
    none <lean file>:<def> <why no code answers to it>

A Rust name is one of `lean.rs`, or of `terms.rs` when it starts `t:`. Every item of `lean.rs` must be on a line, so
a helper is paired with what it helps say.
"""
import hashlib
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
PINS = Path(__file__).resolve().parent / "mirror.txt"
LEAN = ROOT / "proofs/lean/checker/Checker"
RULES_MIRROR = ROOT / "crates/temper-check/src/checker/lean.rs"
TERMS_MIRROR = ROOT / "crates/temper-step/src/terms.rs"
# What a rule's code answers to. Rows.lean and RuleTable.lean are generated from the Rust table, and check.sh holds them.
LEAN_FILES = [
    "Syntax.lean",
    "Sorts.lean",
    "Substitution.lean",
    "Proof.lean",
    "Rules/Common.lean",
    "Rules/Boolean.lean",
    "Rules/Clauses.lean",
    "Rules/Equality.lean",
    "Rules/Evaluate.lean",
    "Rules/Arithmetic.lean",
    "Rules/Quantifiers.lean",
    "Rules/Datatypes.lean",
    "Rules/Lists.lean",
    "Rules/Schema.lean",
]
LEAN_DEF = re.compile(
    r"^(\s*)(?:private |protected |partial |noncomputable )*(?:def|abbrev|inductive|structure)\s+([^\s:({\[]+)"
)
RUST_ITEM = re.compile(r"^(\s*)pub (?:open spec fn|closed spec fn|spec fn|ghost struct|ghost enum|enum|struct|type) (\w+)")


def lean_defs(file):
    """Each definition of a Lean file, with its text: to the next line no further in that isn't one of its cases."""
    lines = (LEAN / file).read_text().split("\n")
    found = {}
    for at, line in enumerate(lines):
        started = LEAN_DEF.match(line)
        if not started:
            continue
        indent = len(started.group(1))
        end = at + 1
        while end < len(lines):
            text = lines[end]
            if text.strip() and len(text) - len(text.lstrip()) <= indent and not text.lstrip().startswith("|"):
                break
            end += 1
        found.setdefault(started.group(2), "\n".join(lines[at:end]).rstrip())
    return found


def rust_items(path):
    """Each item of a mirror, with its text: to where its braces close, or the semicolon that ends it."""
    lines = path.read_text().split("\n")
    found = {}
    for at, line in enumerate(lines):
        started = RUST_ITEM.match(line)
        if not started:
            continue
        depth, end, opened = 0, at, False
        while end < len(lines):
            text = lines[end]
            depth += text.count("{") - text.count("}")
            opened = opened or "{" in text
            end += 1
            if (opened and depth == 0) or (not opened and text.rstrip().endswith(";")):
                break
        found.setdefault(started.group(2), "\n".join(lines[at:end]))
    return found


def read_pins():
    pairs, nones = [], []
    for number, line in enumerate(PINS.read_text().split("\n"), 1):
        if not line.strip() or line.startswith("#"):
            continue
        if line.startswith("none "):
            _, where, why = line.split(" ", 2)
            nones.append((where, why, number))
        else:
            pin, where, arrow, rust = line.split(" ", 3)
            if arrow != "<=":
                sys.exit(f"mirror: {PINS.name} line {number} isn't a pair")
            pairs.append((pin, where, rust, number))
    return pairs, nones


def main():
    command = sys.argv[1] if len(sys.argv) == 2 else ""
    if command not in ("check", "pin"):
        sys.exit(__doc__)
    defs = {file: lean_defs(file) for file in LEAN_FILES}
    mirror = rust_items(RULES_MIRROR)
    terms = rust_items(TERMS_MIRROR)
    pairs, nones = read_pins()
    problems = []
    said_lean, said_rust = set(), set()

    def one_lean(file, name, number):
        if file not in defs or name not in defs[file]:
            problems.append(f"line {number}: {file} defines no {name}")
            return ""
        said_lean.add((file, name))
        return defs[file][name]

    written = []
    for pin, where, rust, number in pairs:
        if where.startswith("@"):
            text = [(ROOT / where[1:]).read_text()]
        else:
            file, names = where.split(":")
            text = [one_lean(file, name, number) for name in names.split(",")]
        for name in rust.split(","):
            items = terms if name.startswith("t:") else mirror
            plain = name.removeprefix("t:")
            if plain not in items:
                problems.append(f"line {number}: no {name} in the mirror")
                continue
            if items is mirror:
                said_rust.add(plain)
            text.append(items[plain])
        hashed = hashlib.sha256("\n\n".join(text).encode()).hexdigest()
        written.append((number, f"{hashed} {where} <= {rust}"))
        if hashed != pin and command == "check":
            problems.append(f"{where} and {rust} moved: read the two side by side, and say so with `mirror.py pin`")
    for where, _, number in nones:
        file, name = where.split(":")
        one_lean(file, name, number)
    for file, found in defs.items():
        for name in found:
            if (file, name) not in said_lean:
                problems.append(f"{file}: {name} has no line in {PINS.name}: pair it, or say why no code answers to it")
    for name in mirror:
        if name not in said_rust:
            problems.append(f"lean.rs: {name} has no line in {PINS.name}")
    if problems:
        print("\n".join("mirror: " + problem for problem in problems), file=sys.stderr)
        sys.exit(1)
    if command == "pin":
        lines = PINS.read_text().split("\n")
        for number, line in written:
            lines[number - 1] = line
        PINS.write_text("\n".join(lines))
    print(f"mirror: {len(pairs)} pairs of Lean and Verus as they were last read together, {len(nones)} with no code")


if __name__ == "__main__":
    main()
