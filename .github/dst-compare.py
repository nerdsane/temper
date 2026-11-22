"""Compares a DST smoke run at a commit with the same run at its base: what passed at the base must pass at the commit.

usage: python3 -I .github/dst-compare.py <base output> <head output>

Each output is what `temper-v2 dst all --seeds 1 --twice` printed. A seed's line is `<scenario> seed <n> trace <hash>`,
a storm's receipts after that, and ` FAILED: <assertion>` last when it failed. Exit 1 when a seed that passed at the
base fails at the commit, when a scenario new at the commit fails, or when the commit's run printed no seed at all; 0
otherwise. A seed red at both is main's known red, said and not refused: the repo's rule is that a red check is fixed
forward.
"""

import re
import sys

# Since 270baf7fa4 a storm's seed line says its receipts after the trace (` receipts <n> under faults, <m> after
# healing`), before any ` FAILED: `; a pattern without them read none of those seeds, red or passing.
LINE = re.compile(r"^(\S+) seed (\d+) trace (\S+)(?: receipts .*?)?( FAILED: (.*))?$")


def seeds(path):
    held = {}
    with open(path, encoding="utf-8", errors="replace") as out:
        for line in out:
            found = LINE.match(line.strip())
            if found:
                scenario, seed, _, failed, why = found.groups()
                key = (scenario, int(seed))
                # Run twice: a seed counts as failed if either run failed.
                held[key] = held.get(key, (True, "")) if failed is None else (False, why or "")
    return held


def main(base_path, head_path):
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


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:3]))
