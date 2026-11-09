#!/usr/bin/env python3
"""Bend's proofs_3200 cut into files a process each can check at once, each with the bench's prelude: the most a
process-per-file can give a checker that takes one file on one core. usage: bend_chunks.py <main.bend> <chunks> <dir>"""
import re, sys, os
src, chunks, out = sys.argv[1], int(sys.argv[2]), sys.argv[3]
blocks = open(src).read().split("\n\n")
GROUP = re.compile(r"^type (An|Bl|Ct)(\d+) is")
prelude, groups, cur = [], [], None
for block in blocks:
    head = block.lstrip("\n")
    m = GROUP.match(head)
    if m:
        cur = []
        groups.append(cur)
    (prelude if cur is None else cur).append(block)
for c in range(chunks):
    d = f"{out}/c{c}"
    os.makedirs(d, exist_ok=True)
    mine = [b for g in groups[c * len(groups) // chunks:(c + 1) * len(groups) // chunks] for b in g]
    open(f"{d}/main.bend", "w").write("\n\n".join(prelude + mine) + "\n")
print(len(groups), "groups in", chunks, "chunks")
