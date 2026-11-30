#!/usr/bin/env python3
"""Temper's own claims that the earlier trial wrote in Bend, as questions for cvc5 and the small checker: the same step
table and the same invariant. usage: temper_rules.py <scale30.bend> <out dir>"""
import re, sys, os
src = open(sys.argv[1]).read()
out = sys.argv[2]
os.makedirs(out, exist_ok=True)
lines = src.split("\n")
at_step = next(i for i, l in enumerate(lines) if l.startswith("def step("))
at_inv = next(i for i, l in enumerate(lines) if l.startswith("def inv("))
at_law = next(i for i, l in enumerate(lines) if l.startswith("law preserves"))
step, inv = {}, {}
for i in range(at_step, at_inv):
    m = re.match(r"\s+case S(\d+)\{\} A(\d+)\{\}:", lines[i])
    if m:
        r = re.match(r"\s+Rec\{S(\d+)\{\}, (\w+)(\{\})?\}", lines[i + 1])
        step[(int(m[1]), int(m[2]))] = (int(r[1]), r[2])
for i in range(at_inv, at_law):
    m = re.match(r"\s+case S(\d+)\{\}:", lines[i])
    if m:
        inv[int(m[1])] = lines[i + 1].strip().replace("{}", "")
assert len(step) == 900 and len(inv) == 30
B = {"True": "true", "False": "false"}
q = ["(declare-datatype St (" + " ".join(f"(S{i})" for i in range(30)) + "))",
     "(declare-datatype Act (" + " ".join(f"(A{i})" for i in range(30)) + "))",
     "(declare-const s St)", "(declare-const a Act)", "(declare-const f Bool)",
     "(declare-const ns St)", "(declare-const nf Bool)"]
for (x, y), (n, w) in sorted(step.items()):
    q.append(f"(assert (=> (and (= s S{x}) (= a A{y})) (and (= ns S{n}) (= nf {B.get(w, 'f')}))))")
flagged = [i for i, w in inv.items() if w == "f"]
q.append("(assert (=> (or " + " ".join(f"(= s S{i})" for i in flagged) + ") f))")
q.append("(assert (not (=> (or " + " ".join(f"(= ns S{i})" for i in flagged) + ") nf)))")
open(f"{out}/scale30.smt2", "w").write("\n".join(q) + "\n")

# The order of order_full.bend: 5 statuses, 5 actions, 25 cases, an approved or paid order carries the flag.
S, A = ["Draft", "Submitted", "Approved", "Paid", "Cancelled"], ["Submit", "Approve", "Pay", "Cancel", "Reopen"]
moves = {("Draft", "Submit"): ("Submitted", "ap"), ("Submitted", "Approve"): ("Approved", "true"),
         ("Approved", "Pay"): ("Paid", "ap"), ("Paid", "Cancel"): ("Paid", "ap"),
         ("Draft", "Cancel"): ("Cancelled", "false"), ("Submitted", "Cancel"): ("Cancelled", "false"),
         ("Approved", "Cancel"): ("Cancelled", "false"), ("Cancelled", "Cancel"): ("Cancelled", "false"),
         ("Cancelled", "Reopen"): ("Draft", "false")}
q = ["(declare-datatype Status (" + " ".join(f"({x})" for x in S) + "))",
     "(declare-datatype Action (" + " ".join(f"({x})" for x in A) + "))",
     "(declare-const s Status)", "(declare-const a Action)", "(declare-const ap Bool)",
     "(declare-const ns Status)", "(declare-const nap Bool)"]
for x in S:
    for y in A:
        n, w = moves.get((x, y), (x, "ap"))
        q.append(f"(assert (=> (and (= s {x}) (= a {y})) (and (= ns {n}) (= nap {w}))))")
q.append("(assert (=> (or (= s Approved) (= s Paid)) ap))")
q.append("(assert (not (=> (or (= ns Approved) (= ns Paid)) nap)))")
open(f"{out}/order.smt2", "w").write("\n".join(q) + "\n")

# The account of account.bend, on naturals: paid never passes amount, by each of its three moves. Nat.sub stops at 0.
common = ["(declare-const p Int)", "(declare-const m Int)", "(declare-const x Int)", "(declare-const np Int)", "(declare-const nm Int)",
          "(assert (>= p 0))", "(assert (>= m 0))", "(assert (>= x 0))", "(assert (<= p m))"]
for name, move in {
    "account_pay": ["(assert (=> (<= (+ p x) m) (= np (+ p x))))", "(assert (=> (not (<= (+ p x) m)) (= np p)))", "(assert (= nm m))"],
    "account_refund": ["(assert (=> (>= p x) (= np (- p x))))", "(assert (=> (not (>= p x)) (= np 0)))", "(assert (= nm m))"],
    "account_raise": ["(assert (= np p))", "(assert (= nm (+ m x)))"],
}.items():
    open(f"{out}/{name}.smt2", "w").write("\n".join(common + move + ["(assert (not (<= np nm)))"]) + "\n")
print("written")
