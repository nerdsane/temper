#!/usr/bin/env python3
"""Same work as Bend's proofs_<n> bench (bendlang/bend bench/checker, commit in bend-bench/COMMIT).

The bench's groups rotate through three families, An, Bl and Ct, and holds 16 theorem cases per three groups. Bend
proves each by induction: a base case and a step case, each a rewrite or two and a computation. This writes each case
as one question in the proof checker's language, with the function's two defining equations and the induction
hypothesis as facts, and a hand-written proof of it, with the same rewrites as Bend's. So one law in Bend is its cases
here. What Bend also checks and this doesn't: that the definitions are total, the linear `cpy` terms, that the cases
are all the cases. Bend writes those definitions as `def`; here they are facts.

usage: bend_bench_port.py <groups> <out.pack>
A pack is: `=== <name>`, the question, `--- `, the proof with `(proves ?)` left for `checker-bar stamp` to fill.
"""
import sys

NAT = "(declare-datatype Nat ((Z) (S (pred Nat))))\n"
ADD = "(declare-fun add (Nat Nat) Nat)\n"
ADD_D0 = "(forall ((y Nat)) (= (add Z y) y))"
ADD_D1 = "(forall ((x Nat) (y Nat)) (= (add (S x) y) (S (add x y))))"


def question(decls, facts):
    return decls + "".join(f"(assert {f})\n" for f in facts)


class Proof:
    def __init__(self):
        self.lines, self.n, self.known = ["(proves ?)"], 0, {}

    def fresh(self):
        self.n += 1
        return f"@p{self.n}"

    def assume(self, fact):
        name = self.fresh()
        self.lines.append(f"(assume {name} {fact})")
        return name

    def step(self, rule, premises, args):
        name = self.fresh()
        self.lines.append(f"(step {name} {rule} ({' '.join(premises)}) ({' '.join(args)}))")
        return name

    def inst(self, forall, *values):
        return self.step("instantiate", [forall], ["(list " + " ".join(values) + ")"])

    def cong(self, premises, term):
        return self.step("cong", premises, [term])

    def refl(self, term):
        return self.step("refl", [], [term])

    def symm(self, eq):
        return self.step("symm", [eq], [])

    def trans(self, *eqs):
        return self.step("trans", list(eqs), [])

    def contra(self, fact, negated):
        self.step("contra", [fact, negated], [])

    def text(self):
        return "\n".join(self.lines) + "\n"


def an(i):
    """aadd_zero, aadd_succ, aadd_comm: six cases, as Bend's An<i>."""
    T, Zc, Sc, Ad = f"An{i}", f"Az{i}", f"As{i}", f"aadd{i}"
    dt = f"(declare-datatype {T} (({Zc}) ({Sc} (pa{i} {T}))))\n(declare-fun {Ad} ({T} {T}) {T})\n"
    d0 = f"(forall ((y {T})) (= ({Ad} {Zc} y) y))"
    d1 = f"(forall ((x {T}) (y {T})) (= ({Ad} ({Sc} x) y) ({Sc} ({Ad} x y))))"
    a_b = f"(declare-const a {T})\n(declare-const b {T})\n"
    a_only = f"(declare-const a {T})\n"
    b_only = f"(declare-const b {T})\n"
    def add(x, y): return f"({Ad} {x} {y})"
    def s(x): return f"({Sc} {x})"
    out = []
    # add_zero, base
    goal = f"(= {add(Zc, Zc)} {Zc})"
    p = Proof(); ad0 = p.assume(d0); g = p.assume(f"(not {goal})")
    p.contra(p.inst(ad0, Zc), g)
    out.append((f"{Ad}_zero_base", question(dt, [d0, f"(not {goal})"]), p.text()))
    # add_zero, step: %add_zero(a) : {S{add(a, Z{})} == S{_}}; {==}
    ih = f"(= {add('a', Zc)} a)"
    goal = f"(= {add(s('a'), Zc)} {s('a')})"
    p = Proof(); ad1 = p.assume(d1); h = p.assume(ih); g = p.assume(f"(not {goal})")
    e1 = p.inst(ad1, "a", Zc)
    e2 = p.cong([h], s(add("a", Zc)))
    p.contra(p.trans(e1, e2), g)
    out.append((f"{Ad}_zero_step", question(dt + a_only, [d1, ih, f"(not {goal})"]), p.text()))
    # add_succ, base
    goal = f"(= {s(add(Zc, 'b'))} {add(Zc, s('b'))})"
    p = Proof(); ad0 = p.assume(d0); g = p.assume(f"(not {goal})")
    e1 = p.inst(ad0, "b")
    e2 = p.cong([e1], s(add(Zc, "b")))
    e3 = p.inst(ad0, s("b"))
    p.contra(p.trans(e2, p.symm(e3)), g)
    out.append((f"{Ad}_succ_base", question(dt + b_only, [d0, f"(not {goal})"]), p.text()))
    # add_succ, step: %add_succ(a, b) : {S{S{add(a, b)}} == S{_}}; {==}
    ih = f"(= {s(add('a', 'b'))} {add('a', s('b'))})"
    goal = f"(= {s(add(s('a'), 'b'))} {add(s('a'), s('b'))})"
    p = Proof(); ad1 = p.assume(d1); h = p.assume(ih); g = p.assume(f"(not {goal})")
    e1 = p.inst(ad1, "a", "b")
    e2 = p.cong([e1], s(add(s("a"), "b")))
    e3 = p.cong([h], s(s(add("a", "b"))))
    e4 = p.inst(ad1, "a", s("b"))
    p.contra(p.trans(e2, e3, p.symm(e4)), g)
    out.append((f"{Ad}_succ_step", question(dt + a_b, [d1, ih, f"(not {goal})"]), p.text()))
    # add_comm, base: %add_zero(b)
    zero = f"(forall ((x {T})) (= {add('x', Zc)} x))"
    goal = f"(= {add(Zc, 'b')} {add('b', Zc)})"
    p = Proof(); ad0 = p.assume(d0); z = p.assume(zero); g = p.assume(f"(not {goal})")
    e1 = p.inst(ad0, "b")
    e2 = p.inst(z, "b")
    p.contra(p.trans(e1, p.symm(e2)), g)
    out.append((f"{Ad}_comm_base", question(dt + b_only, [d0, zero, f"(not {goal})"]), p.text()))
    # add_comm, step: %add_succ(b, a); %add_comm(a, b)
    succ = f"(forall ((x {T}) (y {T})) (= {s(add('x', 'y'))} {add('x', s('y'))}))"
    ih = f"(= {add('a', 'b')} {add('b', 'a')})"
    goal = f"(= {add(s('a'), 'b')} {add('b', s('a'))})"
    p = Proof(); ad1 = p.assume(d1); su = p.assume(succ); h = p.assume(ih); g = p.assume(f"(not {goal})")
    e1 = p.inst(ad1, "a", "b")
    e2 = p.cong([h], s(add("a", "b")))
    e3 = p.inst(su, "b", "a")
    p.contra(p.trans(e1, e2, e3), g)
    out.append((f"{Ad}_comm_step", question(dt + a_b, [d1, succ, ih, f"(not {goal})"]), p.text()))
    return out


def bl(i):
    """bcat_nil, bcat_assoc, blen_cat: six cases, as Bend's Bl<i>."""
    T, N, C, Cat, Len = f"Bl{i}", f"Bn{i}", f"Bc{i}", f"bcat{i}", f"blen{i}"
    dt = NAT + f"(declare-datatype {T} (({N}) ({C} (hd{i} Nat) (tl{i} {T}))))\n(declare-fun {Cat} ({T} {T}) {T})\n"
    dl = dt + ADD + f"(declare-fun {Len} ({T}) Nat)\n"
    cat0 = f"(forall ((y {T})) (= ({Cat} {N} y) y))"
    cat1 = f"(forall ((h Nat) (t {T}) (y {T})) (= ({Cat} ({C} h t) y) ({C} h ({Cat} t y))))"
    len0 = f"(= ({Len} {N}) Z)"
    len1 = f"(forall ((h Nat) (t {T})) (= ({Len} ({C} h t)) (S ({Len} t))))"
    def cat(x, y): return f"({Cat} {x} {y})"
    def c(h, t): return f"({C} {h} {t})"
    def ln(x): return f"({Len} {x})"
    def ad(x, y): return f"(add {x} {y})"
    h_t = f"(declare-const h Nat)\n(declare-const t {T})\n"
    ys = f"(declare-const ys {T})\n"
    zs = f"(declare-const zs {T})\n"
    out = []
    # cat_nil base
    goal = f"(= {cat(N, N)} {N})"
    p = Proof(); a0 = p.assume(cat0); g = p.assume(f"(not {goal})")
    p.contra(p.inst(a0, N), g)
    out.append((f"{Cat}_nil_base", question(dt, [cat0, f"(not {goal})"]), p.text()))
    # cat_nil step: %bcat_nil(t) : {Bc{h, bcat(t, Bn)} == Bc{h, _}}
    ih = f"(= {cat('t', N)} t)"
    goal = f"(= {cat(c('h', 't'), N)} {c('h', 't')})"
    p = Proof(); a1 = p.assume(cat1); hh = p.assume(ih); g = p.assume(f"(not {goal})")
    e1 = p.inst(a1, "h", "t", N)
    e2 = p.cong([hh], c("h", cat("t", N)))
    p.contra(p.trans(e1, e2), g)
    out.append((f"{Cat}_nil_step", question(dt + h_t, [cat1, ih, f"(not {goal})"]), p.text()))
    # assoc base
    goal = f"(= {cat(cat(N, 'ys'), 'zs')} {cat(N, cat('ys', 'zs'))})"
    p = Proof(); a0 = p.assume(cat0); g = p.assume(f"(not {goal})")
    e1 = p.inst(a0, "ys")
    r = p.refl("zs")
    e2 = p.cong([e1, r], cat(cat(N, "ys"), "zs"))
    e3 = p.inst(a0, cat("ys", "zs"))
    p.contra(p.trans(e2, p.symm(e3)), g)
    out.append((f"{Cat}_assoc_base", question(dt + ys + zs, [cat0, f"(not {goal})"]), p.text()))
    # assoc step: %bcat_assoc(t, ys, zs) : {Bc{h, bcat(bcat(t, ys), zs)} == Bc{h, _}}
    ih = f"(= {cat(cat('t', 'ys'), 'zs')} {cat('t', cat('ys', 'zs'))})"
    goal = f"(= {cat(cat(c('h', 't'), 'ys'), 'zs')} {cat(c('h', 't'), cat('ys', 'zs'))})"
    p = Proof(); a1 = p.assume(cat1); hh = p.assume(ih); g = p.assume(f"(not {goal})")
    e1 = p.inst(a1, "h", "t", "ys")
    r = p.refl("zs")
    e2 = p.cong([e1, r], cat(cat(c("h", "t"), "ys"), "zs"))
    e3 = p.inst(a1, "h", cat("t", "ys"), "zs")
    e4 = p.cong([hh], c("h", cat(cat("t", "ys"), "zs")))
    e5 = p.inst(a1, "h", "t", cat("ys", "zs"))
    p.contra(p.trans(e2, e3, e4, p.symm(e5)), g)
    out.append((f"{Cat}_assoc_step", question(dt + h_t + ys + zs, [cat1, ih, f"(not {goal})"]), p.text()))
    # len_cat base
    goal = f"(= {ad(ln(N), ln('ys'))} {ln(cat(N, 'ys'))})"
    p = Proof(); l0 = p.assume(len0); a0 = p.assume(cat0); d0 = p.assume(ADD_D0); g = p.assume(f"(not {goal})")
    r = p.refl(ln("ys"))
    e1 = p.cong([l0, r], ad(ln(N), ln("ys")))
    e2 = p.inst(d0, ln("ys"))
    e3 = p.inst(a0, "ys")
    e4 = p.cong([e3], ln(cat(N, "ys")))
    p.contra(p.trans(e1, e2, p.symm(e4)), g)
    out.append((f"{Len}_cat_base", question(dl + ys, [len0, cat0, ADD_D0, f"(not {goal})"]), p.text()))
    # len_cat step: %blen_cat(t, ys) : {S{add(blen(t), blen(ys))} == S{_}}
    ih = f"(= {ad(ln('t'), ln('ys'))} {ln(cat('t', 'ys'))})"
    goal = f"(= {ad(ln(c('h', 't')), ln('ys'))} {ln(cat(c('h', 't'), 'ys'))})"
    p = Proof(); l1 = p.assume(len1); a1 = p.assume(cat1); d1 = p.assume(ADD_D1); hh = p.assume(ih); g = p.assume(f"(not {goal})")
    e0 = p.inst(l1, "h", "t")
    r = p.refl(ln("ys"))
    e1 = p.cong([e0, r], ad(ln(c("h", "t")), ln("ys")))
    e2 = p.inst(d1, ln("t"), ln("ys"))
    e3 = p.cong([hh], f"(S {ad(ln('t'), ln('ys'))})")
    e4 = p.inst(a1, "h", "t", "ys")
    e5 = p.cong([e4], ln(cat(c("h", "t"), "ys")))
    e6 = p.inst(l1, "h", cat("t", "ys"))
    p.contra(p.trans(e1, e2, e3, p.symm(e6), p.symm(e5)), g)
    out.append((f"{Len}_cat_step", question(dl + ys + h_t, [len1, cat1, ADD_D1, ih, f"(not {goal})"]), p.text()))
    return out


def ct(i):
    """cmir_mir, csize_mir: four cases, as Bend's Ct<i>."""
    T, L, N, Mir, Size = f"Ct{i}", f"Cl{i}", f"Cn{i}", f"cmir{i}", f"csize{i}"
    dt = NAT + f"(declare-datatype {T} (({L} (val{i} Nat)) ({N} (lft{i} {T}) (rgt{i} {T}))))\n(declare-fun {Mir} ({T}) {T})\n"
    ds = dt + ADD + f"(declare-fun {Size} ({T}) Nat)\n"
    m0 = f"(forall ((v Nat)) (= ({Mir} ({L} v)) ({L} v)))"
    m1 = f"(forall ((x {T}) (y {T})) (= ({Mir} ({N} x y)) ({N} ({Mir} y) ({Mir} x))))"
    s0 = f"(forall ((v Nat)) (= ({Size} ({L} v)) (S Z)))"
    s1 = f"(forall ((x {T}) (y {T})) (= ({Size} ({N} x y)) (add ({Size} x) ({Size} y))))"
    comm = "(forall ((x Nat) (y Nat)) (= (add x y) (add y x)))"
    def m(x): return f"({Mir} {x})"
    def z(x): return f"({Size} {x})"
    def lf(v): return f"({L} {v})"
    def nd(x, y): return f"({N} {x} {y})"
    def ad(x, y): return f"(add {x} {y})"
    v_c = "(declare-const v Nat)\n"
    l_r = f"(declare-const l {T})\n(declare-const r {T})\n"
    out = []
    # mir_mir base
    goal = f"(= {m(m(lf('v')))} {lf('v')})"
    p = Proof(); a0 = p.assume(m0); g = p.assume(f"(not {goal})")
    e1 = p.inst(a0, "v")
    e2 = p.cong([e1], m(m(lf("v"))))
    p.contra(p.trans(e2, e1), g)
    out.append((f"{Mir}_mir_base", question(dt + v_c, [m0, f"(not {goal})"]), p.text()))
    # mir_mir step: %cmir_mir(l), %cmir_mir(r)
    ihl, ihr = f"(= {m(m('l'))} l)", f"(= {m(m('r'))} r)"
    goal = f"(= {m(m(nd('l', 'r')))} {nd('l', 'r')})"
    p = Proof(); a1 = p.assume(m1); hl = p.assume(ihl); hr = p.assume(ihr); g = p.assume(f"(not {goal})")
    e1 = p.inst(a1, "l", "r")
    e2 = p.cong([e1], m(m(nd("l", "r"))))
    e3 = p.inst(a1, m("r"), m("l"))
    e4 = p.cong([hl, hr], nd(m(m("l")), m(m("r"))))
    p.contra(p.trans(e2, e3, e4), g)
    out.append((f"{Mir}_mir_step", question(dt + l_r, [m1, ihl, ihr, f"(not {goal})"]), p.text()))
    # size_mir base
    goal = f"(= {z(m(lf('v')))} {z(lf('v'))})"
    p = Proof(); a0 = p.assume(m0); g = p.assume(f"(not {goal})")
    e1 = p.inst(a0, "v")
    p.contra(p.cong([e1], z(m(lf("v")))), g)
    out.append((f"{Size}_mir_base", question(ds + v_c, [m0, f"(not {goal})"]), p.text()))
    # size_mir step: %csize_mir(r), %csize_mir(l), %add_comm
    ihl, ihr = f"(= {z(m('l'))} {z('l')})", f"(= {z(m('r'))} {z('r')})"
    goal = f"(= {z(m(nd('l', 'r')))} {z(nd('l', 'r'))})"
    p = Proof(); a1 = p.assume(m1); b1 = p.assume(s1); cm = p.assume(comm); hl = p.assume(ihl); hr = p.assume(ihr); g = p.assume(f"(not {goal})")
    e1 = p.inst(a1, "l", "r")
    e2 = p.cong([e1], z(m(nd("l", "r"))))
    e3 = p.inst(b1, m("r"), m("l"))
    e4 = p.cong([hr, hl], ad(z(m("r")), z(m("l"))))
    e5 = p.inst(cm, z("r"), z("l"))
    e6 = p.inst(b1, "l", "r")
    p.contra(p.trans(e2, e3, e4, e5, p.symm(e6)), g)
    out.append((f"{Size}_mir_step", question(ds + l_r, [m1, s1, comm, ihl, ihr, f"(not {goal})"]), p.text()))
    return out


def base():
    """The bench's first three theorems, over Nat itself."""
    return [(n.replace("aadd_", "add_"), q, pf) for n, q, pf in an("")]


def main():
    groups, path = int(sys.argv[1]), sys.argv[2]
    rows = []
    rows += base()
    family = [an, bl, ct]
    for i in range(groups):
        rows += family[i % 3](i)
    with open(path, "w") as out:
        for name, q, pf in rows:
            out.write(f"=== {name}\n{q}--- \n{pf}")
    print(len(rows), "cases", sum(len(q) + len(pf) for _, q, pf in rows), "bytes")


if __name__ == "__main__":
    main()
