"""Gives this tree the other tree's RED.md seeds for the scenarios both have, so the DST smoke runs the same seeds at
the commit and at its base. Without it, a seed only one side's RED.md names runs only on that side, and the compare
reads a red the base never ran as a new red (the review of dac7494951: lists/RED.md's checkpoint seeds 1 and 2).

usage: python3 -I .github/dst-red-seeds.py <the other tree's commit>

Run from the checked-out tree. Each red line of the other tree (`scenario=<name> seed=<n> ...` in any RED.md) whose
scenario this tree's scenarios/ declares, and whose seed this tree's RED.md lines don't already name, is appended,
as written, to this tree's scenarios/suite/RED.md. `temper-v2 dst` reads every RED.md line's scenario and seed, so
those seeds run here too. It prints what it added.
"""

import re
import subprocess
import sys

RED = re.compile(r"scenario=(\S+) seed=(\d+)")


def git(*args):
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout


def red_lines(*tree):
    # `git grep` exits 1 when nothing matches, which is no red line, not an error.
    found = subprocess.run(["git", "grep", "-h", "scenario=", *tree, "--", "**/RED.md"], capture_output=True,
                           text=True)
    return [line for line in found.stdout.splitlines() if RED.search(line)]


def key(line):
    scenario, seed = RED.search(line).groups()
    return scenario, int(seed)


def declared_here(scenario):
    # A scenario this tree has is a name its scenarios/ code says, outside the RED.md files.
    found = subprocess.run(["git", "grep", "-q", "-w", "-F", scenario, "--", "scenarios", ":(exclude)**/RED.md"])
    return found.returncode == 0


def main(other):
    git("cat-file", "-e", f"{other}^{{commit}}")
    here = {key(line) for line in red_lines()}
    added = []
    for line in red_lines(other):
        if key(line) not in here and declared_here(key(line)[0]):
            here.add(key(line))
            added.append(line)
    if added:
        with open("scenarios/suite/RED.md", "a", encoding="utf-8") as red:
            red.write(f"\n\n<!-- the red seeds of {other} for scenarios this tree has, for the compare -->\n\n")
            red.write("\n\n".join(added) + "\n")
    print(f"dst-red-seeds: {len(added)} seed(s) of {other[:12]} added here")
    for line in added:
        scenario, seed = key(line)
        print(f"  {scenario} seed {seed}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
