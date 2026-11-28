"""Compares a DST smoke run at a commit with the same run at its base: what passed at the base must pass at the commit.

usage: python3 -I .github/dst-compare.py <base output> <head output>
       python3 -I .github/dst-compare.py reds <head output>   (from the base's tree: the scenarios its run needs)

Each output is what `temper-v2 dst all --seeds 1 --twice` printed. A seed's line is `<scenario> seed <n> trace <hash>`,
a storm's receipts after that, and ` FAILED: <assertion>` last when it failed. Exit 1 when a seed that passed at the
base fails at the commit, when a scenario new at the commit fails, or when the commit's run printed no seed at all; 0
otherwise. A seed red at both is main's known red, said and not refused: the repo's rule is that a red check is fixed
forward.
"""

import re
import subprocess
import sys

# A seed's verdict has had two forms, and a base older than the commit can print the other one, so both read alike. From
# 270baf7fa4 to 3534a1342c a storm's receipts sat inline, after the trace and before any ` FAILED: `; since 3534a1342c
# they are a line of their own under the verdict (`  <scenario> seed <n>: receipts ...`), which is no verdict. A pattern
# with no room for the inline receipts read none of those seeds, red or passing. Before 82d53b9dc7 an ending with no run
# of its own printed an empty trace (`trace ` then any ` FAILED: `), so a hash may be missing at a base.
LINE = re.compile(r"^(\S+) seed (\d+) trace ?(\S*)(?: receipts .*?)?( FAILED: (.*))?$")

# Each form of one failed storm seed and one passing seed, and what it must read as; checked on every run.
FORMS = {
    "inline receipts": [
        "s seed 2 trace 5ab5 receipts 1 under faults, - after healing FAILED: transition 3: a (S-X) broke: y",
        "s seed 3 trace 6bc6 receipts 4 under faults, 2 after healing",
    ],
    "receipts on their own line": [
        "s seed 2 trace 5ab5 FAILED: transition 3: a (S-X) broke: y",
        "  s seed 2: receipts 1 under faults, - after healing",
        "s seed 3 trace 6bc6",
        "  s seed 3: receipts 4 under faults, 2 after healing",
    ],
    "an empty trace, as an ending with no run of its own printed before 82d53b9dc7": [
        "s seed 2 trace  FAILED: transition 3: a (S-X) broke: y",
        "s seed 3 trace ",
    ],
}
READ_AS = {("s", 2): (False, "transition 3: a (S-X) broke: y"), ("s", 3): (True, "")}


def seeds_of(lines):
    held = {}
    for line in lines:
        found = LINE.match(line.strip())
        if found:
            scenario, seed, _, failed, why = found.groups()
            key = (scenario, int(seed))
            # Run twice: a seed counts as failed if either run failed.
            held[key] = held.get(key, (True, "")) if failed is None else (False, why or "")
    return held


def seeds(path):
    with open(path, encoding="utf-8", errors="replace") as out:
        return seeds_of(out)


def forms_misread():
    return [f"{form}: {lines} read as {seeds_of(lines)}" for form, lines in FORMS.items() if seeds_of(lines) != READ_AS]


def main(base_path, head_path):
    misread = forms_misread()
    if misread:
        print("dst-compare: a form of a seed's verdict line does not read as that seed, so no compare stands:")
        for one in misread:
            print(f"  {one}")
        return 2
    base, head = seeds(base_path), seeds(head_path)
    if not head:
        print("dst-compare: the commit's run printed no seed, so it judged nothing")
        return 1
    new_reds, still_red, fixed = [], [], []
    for key, (passed, why) in sorted(head.items()):
        before = base.get(key)
        if passed:
            if before is not None and not before[0]:
                fixed.append(key)
        elif before is None or before[0]:
            new_reds.append((key, why))
        else:
            still_red.append(key)
    print(f"dst-compare: {len(head)} seeds at the commit, {len(base)} at the base")
    print(f"dst-compare: {sum(p for p, _ in head.values())} pass, {len(still_red)} red at the base too, "
          f"{len(fixed)} red at the base and passing now, {len(new_reds)} new reds")
    for (scenario, seed) in still_red:
        print(f"  red at the base too: {scenario} seed {seed}")
    for (scenario, seed), why in new_reds:
        print(f"  NEW RED: {scenario} seed {seed}: {why[:300]}")
    return 1 if new_reds else 0


def declared_here(scenario):
    # As dst-red-seeds.py reads it: a scenario this tree has is a name its scenarios/ code says, outside the RED.md files.
    found = subprocess.run(["git", "grep", "-q", "-w", "-F", scenario, "--", "scenarios", ":(exclude)**/RED.md"])
    return found.returncode == 0


def reds(head_path):
    # The scenarios with a red seed in the commit's run that this tree (the base's, the cwd) declares, with commas: the
    # base's run of them is all main() reads of the base.
    names = sorted({scenario for (scenario, _), (passed, _) in seeds(head_path).items() if not passed})
    print(",".join(name for name in names if declared_here(name)))
    return 0


if __name__ == "__main__":
    if sys.argv[1:2] == ["reds"]:
        sys.exit(reds(sys.argv[2]))
    sys.exit(main(*sys.argv[1:3]))
