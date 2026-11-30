#!/usr/bin/env python3
"""table.py [name pattern] [--by-property]: one Markdown row per printout batch.sh left, for RESULTS.md, or
one row per property over those runs. A run that a limit stopped says so, and counts as no result."""
import glob, os, re, sys

folder = os.path.expanduser(os.environ.get("SM_STATE", "~/.local/state/kernel-models")) + "/out/claims"
arguments = [argument for argument in sys.argv[1:] if not argument.startswith("--")]
by_property = "--by-property" in sys.argv
pattern = re.compile(arguments[0] if arguments else ".*")
if not by_property:
    print("| Run | Search | States | s | Fails (steps of the printed run) | Vacuous | Binary |")
    print("|---|---|---:|---:|---|---|---|")
verdicts = {}  # property: {"checked": [(states, run)], "vacuous": [run], "fails": [run], "no result": [run]}
names = []
for line in open(os.path.dirname(os.path.abspath(__file__)) + "/runs.txt"):
    if not line.startswith("#"): names.append(line.split(" | ")[0])
for name in names:
    path = f"{folder}/{name}.txt"
    if not pattern.fullmatch(name) or not os.path.exists(path): continue
    text = open(path, errors="replace").read()
    binary = (re.search(r"binary ([0-9a-f]{8})", text) or [None, "?"])[1]
    match = re.search(r"^states: ([0-9]+) unique.*?; ([0-9.]+) s; threads \d+; (.*)$", text, re.M)
    if match:
        states, secs, search = f"{int(match[1]):,}", match[2], match[3]
        search = search.replace(" with symmetry reduction over nodes", "+sym").replace("STOPPED at the", "**stopped** at the").replace(": incomplete", "")
    elif (match := re.search(r"^graph: ([0-9]+) states.*built in ([0-9.]+) s(.*)$", text, re.M)):
        states, secs = f"{int(match[1]):,}", match[2]
        search = "fair-cycle search, " + ("**stopped**" if "STOPPED" in match[3] else "exhaustive")
    elif (match := re.search(r"^simulation: ([0-9]+) runs, ([0-9]+) states visited, ([0-9]+) runs ended.*; ([0-9.]+) s;", text, re.M)):
        states, secs = f"{int(match[2]):,} visited", match[4]
        search = f"simulation, {int(match[1]):,} runs, {int(match[3]):,} ended: a sample"
    else:
        exit_line = re.search(r"^exit (\d+)", text, re.M)
        print(f"| `{name}` | **no result: exit {exit_line[1] if exit_line else '?'}** | | | | | |")
        continue
    fails, vacuous = [], []
    lines = text.splitlines()
    state_count = int(re.sub(r"[^0-9]", "", states.split(" ")[0]) or 0)
    is_a_sample = "simulation" in search
    for place, line in enumerate(lines):
        verdict = re.match(r"^  (\S+).*?\s(FAILS at|fails$|holds$|vacuous at|checked to|incomplete)", line)
        if not verdict: continue
        counted = verdicts.setdefault(verdict[1], {"checked": [], "vacuous": [], "fails": [], "no result": []})
        if verdict[2] == "vacuous at":
            vacuous.append(verdict[1])
            counted["vacuous"].append(name)
        elif verdict[2] in ("checked to", "holds"):
            counted["no result" if is_a_sample else "checked"].append((state_count, name))
        elif verdict[2] == "incomplete":
            counted["no result"].append((state_count, name))
        else:
            steps = re.search(r"run of (\d+) steps", lines[place + 1]) if place + 1 < len(lines) else None
            fails.append(f"{verdict[1]} ({steps[1]})" if steps else verdict[1])
            counted["fails"].append(name)
    if not by_property:
        print(f"| `{name}` | {search} | {states} | {secs} | {', '.join(fails) or '-'} | {', '.join(vacuous) or '-'} | {binary} |")
if by_property:
    print("| Property | Holds, complete search: runs, the largest | A sample or a stopped search: runs | Vacuous: runs | Fails in |")
    print("|---|---|---:|---:|---|")
    for name, counted in verdicts.items():
        largest = max(counted["checked"], default=(0, ""))
        holds = f"{len(counted['checked'])}, `{largest[1]}` ({largest[0]:,})" if counted["checked"] else "-"
        print(f"| {name} | {holds} | {len(counted['no result']) or '-'} | {len(counted['vacuous']) or '-'} | {', '.join(f'`{run}`' for run in counted['fails']) or '-'} |")
