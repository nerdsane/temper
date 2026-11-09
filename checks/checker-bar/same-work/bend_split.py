#!/usr/bin/env python3
"""From Bend's proofs_3200 main.bend: the first <groups> groups, and the same with every theorem taken out, so what's
left is the definitions and the linear copies. A theorem's cost in Bend is the difference between the two.
usage: bend_split.py <main.bend> <groups> <out whole> <out defs only>"""
import re, sys
src, groups, out_whole, out_defs = sys.argv[1], int(sys.argv[2]), sys.argv[3], sys.argv[4]
blocks = open(src).read().split("\n\n")
THEOREM = re.compile(r"^(law|def) ([A-Za-z.]*\d*_(zero|succ|comm|nil|assoc|cat|mir))\b")
GROUP = re.compile(r"^type (An|Bl|Ct)(\d+) is")
kept, defs, seen = [], [], 0
for block in blocks:
    head = block.lstrip("\n")
    m = GROUP.match(head)
    if m:
        seen = int(m.group(2)) + 1
    if seen > groups:
        break
    kept.append(block)
    if not THEOREM.match(head):
        defs.append(block)
open(out_whole, "w").write("\n\n".join(kept) + "\n")
open(out_defs, "w").write("\n\n".join(defs) + "\n")
print(groups, "groups", len(kept), "blocks", len(defs), "without theorems")
