"""Shares out the checks for CI, and compares a check run at a commit with the same run at its base: what passed at the
base must pass at the commit (the rule dst-compare.py holds for DST seeds, here for checks/).

usage: python3 -I .github/checks-compare.py share <i> <n>          names of share i of n, comma-separated
       python3 -I .github/checks-compare.py docker                 names of the fast checks that run a container
       python3 -I .github/checks-compare.py heavy                  names of the checks this job leaves to the boxes
       python3 -I .github/checks-compare.py after                  names of those the line runs after its deploy
       python3 -I .github/checks-compare.py causes                 the same, one a line with why each is left
       python3 -I .github/checks-compare.py reds <dir> <i> <n>     names of share i of n of the checks red in the
                                                                   commit's checks-commit-<j>.txt in dir
       python3 -I .github/checks-compare.py after-take <state> <answers> <commit>
                                                                   each answer in <answers> into the after-deploy
                                                                   checks' history <state> (below), in place
       python3 -I .github/checks-compare.py after-blocking <state>  the checks in <state> that block a ship
       python3 -I .github/checks-compare.py compare <dir> <n>      compare checks-<tree>-<i>.txt, tree base/commit, i 1..n

A check is a file in checks/ (tools/temper-v2/src/main.rs `check_scripts`: not a folder, not one of CHECK_DATA). The
job runs the fast ones: those background-only.txt (tools/temper-v2/src, decision 186's long ones) does not list and
whose seconds on a GitHub runner in .github/check-seconds.txt are under FAST_S, or that have no line there yet; and,
whatever they cost, those that run a container (DOCKER), which a box can't run yet. The rest (`heavy`, with the
ELSEWHERE two, each with its cause in `causes`) run on a Tensorlake box from the pinned image: until the line node
triggers them per push, in the landing rule's gate at each change's merged head (dst-common addendum 3), so none goes
unrun before a landing (choice (b) for W-ci, 22 Nov). The TLC checks are the exception, and `causes` says so: they run
nowhere yet, here or on a box, until the pinned jar reaches the boxes. A share takes the fast checks by their seconds,
the slowest first, each to the share with the fewest seconds so far, so the shares come out near even.

The base runs only the checks red at the commit (`reds`), dealt the same way, since a check that passes at the commit
needs no base to pass the compare. Each output is what `temper-v2 check --only <share>` printed, then `exit <code>`. A check's answer is its line
`  <name> ... ok` or `  <name> ... FAIL`. Exit 1 when a check that passed at the base fails at the commit, when a
check new at the commit fails, when a share of the commit's run said no answer for a check it was given (it timed
out or stopped), or when a check could not run at the commit (`UNRUN`), whatever the base said; 0 otherwise. A check
red at both is main's known red, said and not refused: a red check is fixed forward, by its owner. A check that could
not run at the base is no known red: red at the commit, it is a new red.
"""

import fnmatch
import os
import re
import sys

ROOT = os.getcwd()  # the tree being shared or compared: CI runs this from the top of a checkout
CHECK_DATA = {"crates.txt", "dst-seeds", "plant-clean-seeds", "plant-seed-minutes"}
# Checks this job leaves to the runs that already answer them, each past what one GitHub runner can do: a job ends at
# 6 hours (GitHub's limit), and these two run for hours on one runner.
ELSEWHERE = {
    "60-dst": "the dst jobs above run every scenario at the commit and the base",
    "70-plants": "every plant, hours on one runner; the line's baseline runs it on Tensorlake (R2 line/dst/<sha>/plants)",
}
# Five minutes, the most one check takes in this job (choice (b) for W-ci, the push's own five minutes in decision 186).
FAST_S = 300
LINE = re.compile(r"^  (\S+) \.\.\. (ok|FAIL)\b(.*)$")
# A check that runs a container: the serve and vault checks' seaweedfs bucket. These stay in this job whatever they
# cost, because a GitHub runner has Docker and a box does not run the bucket yet (a Forum post): they move only in
# the commit whose box run shows them answering.
DOCKER = re.compile(r"\bdocker\b")
# A check that runs TLC: neither this runner nor a box has the pinned jar (decision 218 (e) keeps it off GitHub).
TLC = re.compile(r"\btlc\b")
TOOK = re.compile(r"\((\d+(?:\.\d+)?)s\)")
# What `temper-v2 check` adds to the line of a check that exited UNRUN_EXIT (2), 126 or 127 (main.rs `run_one_check`).
UNRUN = re.compile(r"\) could not run: it exited \d+, so it tested nothing")


def checks():
    d = os.path.join(ROOT, "checks")
    return sorted(n for n in os.listdir(d) if os.path.isfile(os.path.join(d, n)) and n not in CHECK_DATA)


def lines(path):
    with open(os.path.join(ROOT, path)) as f:
        return [line.split() for line in f if line.strip() and not line.startswith("#")]


def seconds():
    return {name: float(secs) for name, secs in lines(".github/check-seconds.txt")}


def script(check):
    return open(os.path.join(ROOT, "checks", check), encoding="utf-8", errors="replace").read()


def fast():
    globs = [words[0] for words in lines("tools/temper-v2/src/background-only.txt")]
    took = seconds()
    # Every container check stays here, as on main: the line's slow checks stay in the gate until the after-deploy run
    # can run (focus, 27 Nov: the Factory suspends the line box at the verdict, so a check moved after the deploy would
    # neither gate nor run; it moves once the box is kept awake for it).
    return [c for c in checks() if c not in ELSEWHERE and (DOCKER.search(script(c)) or (
            not any(fnmatch.fnmatchcase(c, g) for g in globs) and took.get(c, 0) < FAST_S))]


def docker():
    """The fast checks that run a container: a gate on a box where its user can reach no docker leaves these out, and
    compare says NO ANSWER for each (an unrun check never counts), rather than running them to fail and again at the base."""
    return [c for c in fast() if DOCKER.search(script(c))]


def heavy():
    return [c for c in checks() if c not in fast()]


# Left out of the after-deploy run too: it runs in the nightly on main (focus's ruling a Forum post, 27 Nov).
NIGHTLY_ONLY = {"61-no-unrun-code"}


def after():
    """The checks the line runs after its deploy (decision 186: everything heavy runs on main after the push): every
    check the gate leaves out, but ELSEWHERE's two (the gate's dst and the plants' own runs), the nightly's, and the
    TLC checks, which have no pinned jar anywhere yet. Fastest first, so a run the next gate stops has answered the most."""
    took = seconds()
    held = [c for c in heavy() if c not in ELSEWHERE and c not in NIGHTLY_ONLY and not TLC.search(script(c))]
    return sorted(held, key=lambda c: (took.get(c, 0), c))


def causes():
    """Each check this job leaves to the boxes, with why: its ELSEWHERE reason, background-only.txt's glob, its seconds
    on this runner, and, first, when it runs TLC, that it runs nowhere yet."""
    globs = [words[0] for words in lines("tools/temper-v2/src/background-only.txt")]
    took = seconds()
    said = []
    for c in heavy():
        why = []
        if c in ELSEWHERE:
            why.append(ELSEWHERE[c])
        glob = next((g for g in globs if fnmatch.fnmatchcase(c, g)), None)
        if glob:
            why.append(f"background-only ({glob}, decision 186)")
        if c in took and took[c] >= FAST_S:
            why.append(f"{took[c]:.0f} s on this runner")
        text = script(c)
        if TLC.search(text):
            why.insert(0, "RUNS NOWHERE YET: TLC, which neither this runner nor a box has (the pinned jar)")
        said.append((c, "; ".join(why)))
    return said


def dealt():
    took = seconds()
    return sorted(fast(), key=lambda c: (-took.get(c, 0), c))


def share(i, n):
    """Share i of n: each check, slowest first, goes to the share with the fewest seconds so far (the lowest on a tie)."""
    took, held, shares = seconds(), [0.0] * n, [[] for _ in range(n)]
    for c in dealt():
        k = held.index(min(held))
        shares[k].append(c)
        held[k] += took.get(c, 0)
    return shares[i - 1]


def reds(directory, i, n):
    red = set()
    for j in range(1, n + 1):
        red |= {name for name, (ok, _) in (answers(os.path.join(directory, f"checks-commit-{j}.txt"))[0] or {}).items()
                if not ok}
    return [c for k, c in enumerate(c for c in dealt() if c in red) if k % n == i - 1]


# The after-deploy checks' history (Rita's P0, 27 Nov): one line per check, `<name> <status> <commit> <since>`, the
# status from its last answer on main. A run the next gate stops still answers what it reached, since each answer
# counts as it comes, so no run has to finish, and no base is run: a check's own last answer is its base.
#   ok         passed at <commit>
#   known-red  red at <commit>, and never passed since the history began: main's known red, as at a base, blocks nothing
#   new-red    red at <commit>, having passed at <since>: it blocks every ship until a gate sees it pass
#   unrun      could not run at <commit> (UNRUN), having passed at <since>: it blocks too (an unrun check never counts)
# A check no answer reached keeps its line. A check gone from checks/ leaves the history.
BLOCKS = ("new-red", "unrun")


def history(path):
    held = {}
    try:
        for line in open(path, encoding="utf-8"):
            words = line.split()
            if len(words) == 4:
                held[words[0]] = words[1:]
    except OSError:
        pass
    return held


def after_take(path, answers_path, commit):
    held, (said, _) = history(path), answers(answers_path)
    # The after-deploy checks and those the history holds: a gate's answers name its fast checks too, which its own
    # compare judges. tree-unchanged and the like are no check of their own.
    pool = (set(after()) | set(held)) & set(checks())
    for name, (ok, why) in sorted((said or {}).items()):
        if name not in pool:
            continue
        status, _, since = held.get(name, ["", "", "-"])
        if ok:
            held[name] = ["ok", commit, "-"]
        elif UNRUN.search(why):
            if status == "ok":
                held[name] = ["unrun", commit, held[name][1]]
            elif status in BLOCKS:
                held[name] = [status, commit, since]
        elif status == "ok":
            held[name] = ["new-red", commit, held[name][1]]
        elif status in BLOCKS:
            held[name] = ["new-red", commit, since]
        else:
            held[name] = ["known-red", commit, "-"]
        if held.get(name, [""])[0] in BLOCKS:
            print(f"after: {name} {held[name][0]} at {commit[:10]}, passed at {held[name][2][:10]}")
    gone = sorted(set(held) - set(checks()))
    for name in gone:
        print(f"after: {name} is no check now, so it leaves the history ({' '.join(held.pop(name))})")
    with open(path + ".new", "w", encoding="utf-8") as f:
        for name in sorted(held):
            f.write(" ".join([name, *held[name]]) + "\n")
    os.replace(path + ".new", path)
    counts = {}
    for status, *_ in held.values():
        counts[status] = counts.get(status, 0) + 1
    print("after: history " + ", ".join(f"{n} {s}" for s, n in sorted(counts.items())))


def after_blocking(path):
    have = set(checks())
    return [name for name, (status, *_) in sorted(history(path).items()) if status in BLOCKS and name in have]


def answers(path):
    """Each check's answer in one share's output, as {name: (passed, rest of its line)}, and the run's exit code."""
    held, code = {}, None
    try:
        text = open(path, encoding="utf-8", errors="replace").read()
    except OSError:
        return None, None
    for line in text.splitlines():
        found = LINE.match(line)
        if found:
            name, said, rest = found.groups()
            held[name] = (said == "ok", rest.strip())
        elif line.startswith("exit "):
            code = line[5:].strip()
    return held, code


def compare(directory, n):
    new_reds, still_red, unanswered, slow, passed = [], [], [], [], 0
    base = {}  # a check's share can differ between the trees, so the base's answers are taken from every share
    # Why the gate gave a check no run (deploy/gate.sh writes it: docker unreachable for the gate user), as {name: why}.
    here = {}
    try:
        for line in open(os.path.join(directory, "unanswered-here.txt"), encoding="utf-8"):
            name, _, why = line.rstrip("\n").partition("\t")
            here[name] = why
    except OSError:
        pass
    for i in range(1, n + 1):
        base.update(answers(os.path.join(directory, f"checks-base-{i}.txt"))[0] or {})
    for i in range(1, n + 1):
        given = share(i, n)
        head, code = answers(os.path.join(directory, f"checks-commit-{i}.txt"))
        if head is None:
            unanswered.append((f"share {i}", "the commit's run left no output"))
            continue
        for name in given:
            if name not in head:
                unanswered.append((name, here.get(name) or f"share {i} exited {code}"))
        for name, (ok, why) in sorted(head.items()):
            took = TOOK.search(why)
            if took and float(took.group(1)) >= FAST_S:
                slow.append((name, took.group(1)))
            before = base.get(name)
            if ok:
                passed += 1
            elif UNRUN.search(why):
                # It tested nothing at the commit, so whatever the base said it has no answer (an unrun check never counts).
                unanswered.append((name, f"could not run at the commit: {why[:300]}"))
            elif before is None or before[0] or UNRUN.search(before[1]):
                # A red is main's known red only where main's run of it tested something.
                was = "new at the commit" if before is None else "green at the base" if before[0] else "could not run at the base"
                new_reds.append((name, why, was))
            else:
                still_red.append(name)
    for name, why in ELSEWHERE.items():
        print(f"  not run here: {name}: {why}")
    later = set(after())
    for name, why in causes():
        if name not in ELSEWHERE:
            print(f"  {'after the deploy' if name in later else 'not run here'}: {name}: {why}")
    print(f"checks-compare: {passed} pass, {len(still_red)} red at the base too, {len(new_reds)} new reds, "
          f"{len(unanswered)} with no answer at the commit")
    for name in still_red:
        print(f"  red at the base too: {name}")
    for name, why, was in new_reds:
        print(f"  NEW RED: {name} ({was}) {why[:300]}")
    for name, why in unanswered:
        print(f"  NO ANSWER: {name}: {why}")
    for name, took in slow:
        print(f"  SLOW: {name} took {took} s, {FAST_S} or more: its line in .github/check-seconds.txt moves it after the deploy")
    return 1 if new_reds or unanswered else 0


if __name__ == "__main__":
    if sys.argv[1] == "share":
        print(",".join(share(int(sys.argv[2]), int(sys.argv[3]))))
        sys.exit(0)
    if sys.argv[1] == "docker":
        print(",".join(docker()))
        sys.exit(0)
    if sys.argv[1] == "heavy":
        print(",".join(heavy()))
        sys.exit(0)
    if sys.argv[1] == "after":
        print(",".join(after()))
        sys.exit(0)
    if sys.argv[1] == "after-take":
        after_take(sys.argv[2], sys.argv[3], sys.argv[4])
        sys.exit(0)
    if sys.argv[1] == "after-blocking":
        print(",".join(after_blocking(sys.argv[2])))
        sys.exit(0)
    if sys.argv[1] == "causes":
        for name, why in causes():
            print(f"{name}\t{why}")
        sys.exit(0)
    if sys.argv[1] == "reds":
        print(",".join(reds(sys.argv[2], int(sys.argv[3]), int(sys.argv[4]))))
        sys.exit(0)
    sys.exit(compare(sys.argv[2], int(sys.argv[3])))
