#!/usr/bin/env python3
"""scale30.smt2's proof as an agent writes one, as Bend's scale30.bend is written: by the cases of the state and the
action, one fact each. usage: scale30_hand.py <scale30.table> <out.proof>; `(proves ?)` is left for checker-bar stamp."""
import sys
step, inv = eval(open(sys.argv[1]).read())
B = {"True": "true", "False": "false"}
flagged = sorted(i for i, w in inv.items() if w == "f")
or_s = "(or " + " ".join(f"(= s S{i})" for i in flagged) + ")"
or_ns = "(or " + " ".join(f"(= ns S{i})" for i in flagged) + ")"
L = ["(proves ?)"]
n = [0]
def name():
    n[0] += 1
    return f"@p{n[0]}"
def st(rule, prem=(), args=(), concl=None):
    nm = name()
    line = f"(step {nm} {rule} ({' '.join(prem)}) ({' '.join(args)})"
    if concl:
        line += f" {concl}"
    L.append(line + ")")
    return nm
def fact_text(x, y):
    m, w = step[(x, y)]
    return f"(=> (and (= s S{x}) (= a A{y})) (and (= ns S{m}) (= nf {B.get(w, 'f')})))"
F = {}
for x in range(30):
    for y in range(30):
        nm = f"@F{x}_{y}"
        L.append(f"(assume {nm} {fact_text(x, y)})")
        F[(x, y)] = nm
L.append(f"(assume @I (=> {or_s} f))")
L.append(f"(assume @G (not (=> {or_ns} nf)))")
R = st("not_implies_elim1", ["@G"])
NF = st("not_implies_elim2", ["@G"])
# ns is none of the unflagged states: R says it is a flagged one, and two constructors differ.
N = {}
for m in range(30):
    if m in flagged:
        continue
    h = name()
    L.append(f"(suppose {h} (= ns S{m}))")
    negs = []
    for k in flagged:
        r = st("refl", [], [f"S{k}"])
        e = st("cong", [h, r], [f"(= ns S{k})"])
        c = st("dt-cons-eq-clash", [], [f"(= (= S{m} S{k}) false)"])
        t = st("trans", [e, c])
        negs.append(st("false_elim", [t]))
    pivots = " ".join(f"(= ns S{k})" for k in flagged)
    pols = " ".join("true" for _ in flagged)
    last = st("chain_m_resolution", [R] + negs, ["false", f"(list {pols})", f"(list {pivots})"])
    d = name()
    L.append(f"(discharge {d} {last})")
    N[m] = st("process_scope", [d], ["false"])
# a and s are each one of their constructors.
def split(var, prefix):
    sp = st("dt_split", [], [var])
    ds = [st("dt-inst", [], [f"(= (is {prefix}{i} {var}) (= {var} {prefix}{i}))"]) for i in range(30)]
    co = st("nary_cong", ds, ["(or " + " ".join(f"(is {prefix}{i} {var})" for i in range(30)) + ")"])
    return st("eq_resolve", [sp, co])
split_a = split("a", "A")
split_s = split("s", "S")
pols = " ".join("true" for _ in range(30))
pivots_a = " ".join(f"(= a A{i})" for i in range(30))
pivots_s = " ".join(f"(= s S{i})" for i in range(30))
not_s = []
for x in range(30):
    hs = name()
    L.append(f"(suppose {hs} (= s S{x}))")
    not_a = []
    for y in range(30):
        ha = name()
        L.append(f"(suppose {ha} (= a A{y}))")
        ab = st("and_intro", [hs, ha])
        cd = st("modus_ponens", [ab, F[(x, y)]])
        c = st("and_elim", [cd], ["0"])
        d = st("and_elim", [cd], ["1"])
        m, w = step[(x, y)]
        if m not in flagged:
            end = st("contra", [c, N[m]], [], "false")
        elif w == "True":
            t = st("true_elim", [d])
            end = st("contra", [t, NF], [], "false")
        else:
            # nf is f, and the state was flagged, so f holds, and so nf does.
            assert x in flagged, (x, y)
            i = flagged.index(x)
            o = st("cnf_or_neg", [], [or_s, str(i)])
            taken = st("resolution", [hs, o], ["false", f"(= s S{x})"], or_s)
            got = st("modus_ponens", [taken, "@I"])
            back = st("symm", [d])
            nf = st("eq_resolve", [got, back])
            end = st("contra", [nf, NF], [], "false")
        dis = name()
        L.append(f"(discharge {dis} {end})")
        not_a.append(st("process_scope", [dis], ["false"]))
    last = st("chain_m_resolution", [split_a] + not_a, ["false", f"(list {pols})", f"(list {pivots_a})"])
    dis = name()
    L.append(f"(discharge {dis} {last})")
    not_s.append(st("process_scope", [dis], ["false"]))
st("chain_m_resolution", [split_s] + not_s, ["false", f"(list {pols})", f"(list {pivots_s})"])
open(sys.argv[2], "w").write("\n".join(L) + "\n")
print(len(L), "commands")
