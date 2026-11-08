#!/usr/bin/env python3
"""Translate a cvc5 CPC proof of an SMT-LIB question into a Lean file the checker must accept.

The proof must be printed with --proof-print-conclusion.

This code is untrusted, as SPEC S-VERIFY-03 says every translator is: a wrong translation can
only make the checker refuse. The question's assertions are read from the .smt2 file and not from
the proof, so a proof cannot change what it proves.

usage: cpc_to_lean.py <question.smt2> <cvc5-proof> <LeanModuleName>   (prints the Lean file)
"""
import re
import sys

sys.setrecursionlimit(100000)


# ---- S-expressions ----

def tokens(text):
    text = re.sub(r";[^\n]*", "", text)
    return re.findall(r'"[^"]*"|\(|\)|[^\s()]+', text)


def parse(text):
    stack = [[]]
    for tok in tokens(text):
        if tok == "(":
            stack.append([])
        elif tok == ")":
            done = stack.pop()
            stack[-1].append(done)
        else:
            stack[-1].append(tok)
    return stack[0]


# ---- Terms, as hashable tuples shaped like Lean's `Term` ----

def var(name, ty): return ("var", name, ty)
def boolean(b): return ("bool", b)
def integer(n): return ("int", n)
def app(head, *args): return ("app", head, tuple(args))
def bind(q, v, body): return ("bind", q, v, body)
def NOT(a): return app(("not",), a)


def has_free(x, t):
    if t[0] == "var":
        return (t[1], t[2]) == x
    if t[0] == "app":
        return any(has_free(x, a) for a in t[2])
    if t[0] == "bind":
        return t[2] != x and has_free(x, t[3])
    return False


def subst(x, r, t):
    if t[0] == "var":
        return r if (t[1], t[2]) == x else t
    if t[0] == "app":
        return ("app", t[1], tuple(subst(x, r, a) for a in t[2]))
    if t[0] == "bind":
        if t[2] == x:
            return t
        if has_free(t[2], r):
            raise ValueError("capture")
        return bind(t[1], t[2], subst(x, r, t[3]))
    return t


class Question:
    """What a question declares, and how its text reads as terms."""

    def __init__(self):
        self.sorts = []
        self.symbols = {}
        self.datatypes = {}
        self.ctor_of = {}
        self.selector_of = {}
        self.macros = {}
        self.memo = {}

    def declare(self, form):
        kind = form[0]
        if kind == "declare-sort":
            self.sorts.append(form[1])
        elif kind == "declare-fun":
            self.symbols[form[1]] = ([self.ty(a) for a in form[2]], self.ty(form[3]))
        elif kind == "declare-const":
            self.symbols[form[1]] = ([], self.ty(form[2]))
        elif kind == "declare-datatype":
            self.datatype(form[1], form[2])
        elif kind == "define-fun":
            assert form[2] == [], "a question may not define a function with parameters"
            self.macros[form[1]] = self.term(form[4], {})

    def datatype(self, name, ctors):
        self.datatypes[name] = []
        for ctor in ctors:
            cname = ctor[0]
            fields = [self.ty(f[1]) for f in ctor[1:]]
            self.datatypes[name].append((cname, fields))
            self.ctor_of[cname] = name
            for i, f in enumerate(ctor[1:]):
                self.selector_of[f[0]] = (name, cname, i)

    def ty(self, t):
        if isinstance(t, list):
            assert t[0] == "Array", t
            return ("map", self.ty(t[1]), self.ty(t[2]))
        if t == "Bool":
            return ("bool",)
        if t == "Int":
            return ("int",)
        if t in self.datatypes:
            return ("data", t)
        return ("sort", t)

    def binder_vars(self, binders, bound):
        """Read `((x Int) (y Int))` or `(@list (@var "x" Int) ...)` as variables."""
        result = []
        scope = dict(bound)
        for b in binders:
            if b == "@list":
                continue
            if b[0] == "@var":
                v = (b[1].strip('"'), self.ty(b[2]))
            else:
                v = (b[0], self.ty(b[1]))
                scope[b[0]] = v
            result.append(v)
        return result, scope

    def skolem(self, form, index, bound):
        """`(@quantifiers_skolemize (forall xs G) i)`: the term the checker's skolemize writes."""
        assert form[0] == "forall"
        vs, scope = self.binder_vars(form[1], bound)
        g = self.term(form[2], scope)
        body = g
        for v in reversed(vs[1:]):
            body = bind("forall_", v, body)
        for i, v in enumerate(vs):
            sk = bind("choose", v, NOT(body))
            if i == index:
                return sk
            inner = body[3]
            body = subst(v, sk, inner)
        raise ValueError("skolem index")

    def term(self, e, bound):
        """A term, read once per shared piece of text when no variable is bound by name."""
        if bound or isinstance(e, str):
            return self.read_term(e, bound)
        key = id(e)
        if key not in self.memo:
            self.memo[key] = (e, self.read_term(e, bound))
        return self.memo[key][1]

    def read_term(self, e, bound):
        if isinstance(e, str):
            if e in bound:
                return var(*bound[e])
            if e in self.macros:
                return self.macros[e]
            if e == "true":
                return boolean(True)
            if e == "false":
                return boolean(False)
            if re.fullmatch(r"-?\d+", e):
                return integer(int(e))
            if e in self.ctor_of:
                return app(("ctor", self.ctor_of[e], e))
            return app(("symbol", e))
        head = e[0]
        rest = e[1:]
        if isinstance(head, list):
            assert head[0] == "_" and head[1] == "is", head
            return self.tester(head[2], self.term(rest[0], bound))
        if head == "@var":
            return var(e[1].strip('"'), self.ty(e[2]))
        if head == "@purify":
            return self.term(rest[0], bound)
        if head == "@quantifiers_skolemize":
            return self.skolem(rest[0], int(rest[1]), bound)
        if head == "is":
            return self.tester(rest[0], self.term(rest[1], bound))
        if head in ("forall", "exists"):
            vs, scope = self.binder_vars(rest[0], bound)
            body = self.term(rest[1], scope)
            for v in reversed(vs):
                body = bind(head + "_", v, body)
            return body
        args = [self.term(a, bound) for a in rest]
        simple = {"not": "not", "and": "and", "or": "or", "=": "eq", "ite": "ite", "+": "add",
                  "*": "mul", "<": "lt", "<=": "le", ">": "gt", ">=": "ge", "select": "select",
                  "store": "store"}
        if head in simple:
            return app((simple[head],), *args)
        if head == "=>":
            result = args[-1]
            for a in reversed(args[:-1]):
                result = app(("implies",), a, result)
            return result
        if head == "-":
            if len(args) == 1:
                return app(("neg",), args[0])
            result = args[0]
            for a in args[1:]:
                result = app(("sub",), result, a)
            return result
        if head in self.ctor_of:
            return app(("ctor", self.ctor_of[head], head), *args)
        if head in self.selector_of:
            d, c, i = self.selector_of[head]
            return app(("field", d, c, i), *args)
        return app(("symbol", head), *args)

    def tester(self, ctor, t):
        return app(("isCtor", self.ctor_of[ctor], ctor), t)


# ---- Proof lines ----

class Translator:
    def __init__(self, question, forms):
        self.q = question
        self.forms = forms
        self.names = {}          # a proof's `define`s, as the text they stand for
        self.lines = []
        self.index = {}          # cvc5 step id -> position of its line
        self.scopes = []         # the assume-push stack
        self.claims = {}         # position of a line -> the formula cvc5 says it proves, as text

    def emit(self, line):
        self.lines.append(line)
        return len(self.lines) - 1

    def t(self, e):
        return self.q.term(e, {})

    def apply(self, rule, premises=(), args=()):
        return self.emit(("apply", rule, list(premises), list(args)))

    def list_under(self, e, op, unit):
        """A list argument of a rewrite, as cvc5 writes it: its unit, or under its operator."""
        t = self.t(e)
        if t == boolean(unit):
            return app((op,))
        return t

    def expand(self, e):
        if isinstance(e, str):
            return self.names.get(e, e)
        return [self.expand(x) for x in e]

    def run(self):
        for form in self.forms:
            kind = form[0]
            if kind == "define":
                assert form[2] == [], "a define with parameters is a lambda, which has no row here"
                self.names[form[1]] = self.expand(form[3])
            elif kind == "assume":
                claim = self.expand(form[2])
                self.index[form[1]] = self.emit(("assume", self.t(claim)))
                self.claims[self.index[form[1]]] = claim
            elif kind == "assume-push":
                claim = self.expand(form[2])
                self.scopes.append(claim)
                self.index[form[1]] = self.emit(("assume", self.t(claim)))
                self.claims[self.index[form[1]]] = claim
            elif kind in ("step", "step-pop"):
                self.step(form)
        return self.lines

    def step(self, form):
        sid = form[1]
        i = form.index(":rule")
        rule = form[i + 1]
        premises = []
        args = []
        for key, val in zip(form[i + 2::2], form[i + 3::2]):
            if key == ":premises":
                premises = [self.index[p] for p in val]
            elif key == ":args":
                args = self.expand(val)
        self.index[sid] = self.translate(rule, premises, args)
        if form[2] != ":rule":
            self.claims[self.index[sid]] = self.expand(form[2])

    def translate(self, rule, ps, args):
        direct = {
            "symm": "symm", "eq_resolve": "eqResolve", "true_intro": "trueIntro",
            "true_elim": "trueElim", "false_intro": "falseIntro", "false_elim": "falseElim",
            "modus_ponens": "modusPonens", "contra": "contra", "and_intro": "andIntro",
            "not_and": "notAnd", "implies_elim": "impliesElim",
            "not_implies_elim1": "notImpliesElim1", "not_implies_elim2": "notImpliesElim2",
            "equiv_elim1": "equivElim1", "ite_elim1": "iteElim1", "ite_elim2": "iteElim2",
            "arith_sum_ub": "arithSumUb", "int_tight_ub": "intTightUb",
            "int_tight_lb": "intTightLb",
        }
        with_args = {
            "refl": "refl", "and_elim": "andElim", "cnf_and_pos": "cnfAndPos",
            "cnf_and_neg": "cnfAndNeg", "cnf_or_pos": "cnfOrPos", "cnf_or_neg": "cnfOrNeg",
            "cnf_implies_neg1": "cnfImpliesNeg1", "cnf_implies_neg2": "cnfImpliesNeg2",
            "cnf_ite_pos1": "cnfItePos1", "cnf_ite_pos2": "cnfItePos2", "aci_norm": "aciNorm",
            "arith_poly_norm": "arithPolyNorm", "arith_poly_norm_rel": "arithPolyNormRel",
            "arith_mult_pos": "arithMultPos", "arith_mult_neg": "arithMultNeg",
            "evaluate": "evaluate", "distinct_values": "distinctValues",
            "arith-elim-gt": "arithElimGt", "arith-elim-lt": "arithElimLt",
            "arith-elim-leq": "arithElimLeq", "arith-leq-norm": "arithLeqNorm",
            "arith-geq-tighten": "arithGeqTighten", "arith-geq-norm1-int": "arithGeqNorm1Int",
            "arith-eq-elim-int": "arithEqElimInt", "bool-double-not-elim": "boolDoubleNotElim",
            "bool-impl-true2": "boolImplTrue2", "bool-impl-elim": "boolImplElim",
            "ite-then-true": "iteThenTrue", "ite-then-false": "iteThenFalse", "ite_eq": "iteEq",
            "eq-refl": "eqReflRewrite", "eq-symm": "eqSymmRewrite",
            "array-read-over-write-split": "arrayReadOverWrite",
        }
        if rule in direct:
            return self.apply(direct[rule], ps)
        if rule in with_args:
            return self.apply(with_args[rule], ps, [self.t(a) for a in args])
        return getattr(self, "rule_" + rule.replace("-", "_"))(ps, args)

    def rule_trans(self, ps, args):
        result = ps[0]
        for p in ps[1:]:
            result = self.apply("trans", [result, p])
        return result

    def rule_cong(self, ps, args):
        return self.congruence(ps, self.t(args[0]))

    rule_nary_cong = rule_cong

    def congruence(self, ps, t):
        if t[0] == "bind":
            assert len(ps) == 1, "congruence under a binder has one premise"
            return self.under_binders(ps[0], t)
        missing = len(t[2]) - len(ps)
        padded = [self.apply("refl", [], [a]) for a in t[2][:missing]] + list(ps)
        return self.apply("cong", padded, [t])

    def under_binders(self, p, t):
        binders = []
        while t[0] == "bind":
            binders.append((t[1], t[2]))
            t = t[3]
        for q, v in reversed(binders):
            p = self.emit(("congUnderBinder", q, v, p))
        return p

    def rule_scope(self, ps, args):
        assumption = self.scopes.pop()
        pos = self.emit(("scope", self.t(assumption), ps[0]))
        self.claims[pos] = ["=>", assumption, self.claims[ps[0]]]
        return pos

    def rule_process_scope(self, ps, args):
        c = self.t(args[0])
        gs = []
        cur = self.t(self.claims[ps[0]])
        while cur != c:
            assert cur[0] == "app" and cur[1] == ("implies",), "not a chain down to the conclusion"
            gs.append(cur[2][0])
            cur = cur[2][1]
        return self.apply("processScope", ps, [c] + gs)

    def rule_resolution(self, ps, args):
        return self.apply("resolution", ps, [self.t(args[0]), self.t(args[1])])

    def rule_chain_m_resolution(self, ps, args):
        result_clause = self.t(args[0])
        pols = [self.t(a) for a in args[1][1:]]
        lits = [self.t(a) for a in args[2][1:]]
        cur = ps[0]
        for p, pol, lit in zip(ps[1:], pols, lits):
            cur = self.apply("resolution", [cur, p], [pol, lit])
        return self.apply("reordering", [cur], [result_clause])

    def rule_reordering(self, ps, args):
        return self.apply("reordering", ps, [self.t(args[0])])

    def rule_instantiate(self, ps, args):
        cur = ps[0]
        for a in args[0][1:]:
            cur = self.apply("instantiate", [cur], [self.t(a)])
        return cur

    def rule_skolemize(self, ps, args):
        premise = self.claims[ps[0]]
        assert premise[0] == "not" and premise[1][0] == "forall", "a negated forall"
        cur = ps[0]
        for _ in premise[1][1][1:]:
            cur = self.apply("skolemize", [cur])
        return cur

    def rule_skolem_intro(self, ps, args):
        return self.apply("refl", [], [self.t(args[0])])

    def lhs(self, e):
        assert e[0] == "=", e
        return self.t(e[1])

    def rule_exists_elim(self, ps, args):
        return self.apply("existsElim", [], [self.lhs(args[0])])

    def rule_quant_miniscope_and(self, ps, args):
        return self.apply("quantMiniscopeAnd", [], [self.lhs(args[0])])

    def rule_quant_var_elim_eq(self, ps, args):
        return self.apply("quantVarElimEq", [], [self.lhs(args[0])])

    def rule_alpha_equiv(self, ps, args):
        t = self.t(args[0])
        vs = self.q.binder_vars(args[1], {})[0]
        new = self.q.binder_vars(args[2], {})[0]
        assert len(vs) == 1 and len(new) == 1 and t[0] == "bind" and t[2] == vs[0], "one binder"
        return self.apply("alphaRename", [], [t, var(*new[0])])

    def rule_dt_inst(self, ps, args):
        return self.apply("dtInst", [], [self.lhs(args[0])])

    def rule_dt_cons_eq(self, ps, args):
        return self.apply("dtConsEq", [], [self.lhs(args[0])])

    def rule_dt_collapse_selector(self, ps, args):
        return self.apply("dtCollapseSelector", [], [self.lhs(args[0])])

    def rule_bool_or_de_morgan(self, ps, args):
        return self.apply("boolOrDeMorgan", [], [self.t(args[0]), self.t(args[1]),
                                                 self.list_under(args[2], "or", False)])

    def rule_bool_and_de_morgan(self, ps, args):
        return self.apply("boolAndDeMorgan", [], [self.t(args[0]), self.t(args[1]),
                                                  self.list_under(args[2], "and", True)])

    def rule_bool_or_and_distrib(self, ps, args):
        return self.apply("boolOrAndDistrib", [], [
            self.t(args[0]), self.t(args[1]), self.list_under(args[2], "and", True),
            self.t(args[3]), self.list_under(args[4], "or", False)])


# ---- Writing Lean ----

def lean_string(s):
    return '"' + s + '"'


def lean_ty(t):
    k = t[0]
    if k in ("bool", "int"):
        return "." + k
    if k in ("sort", "data"):
        return f"(.{k} {lean_string(t[1])})"
    return f"(.map {lean_ty(t[1])} {lean_ty(t[2])})"


def lean_var(v):
    return f"⟨{lean_string(v[0])}, {lean_ty(v[1])}⟩"


def lean_head(h):
    k = h[0]
    if k == "symbol":
        return f"(.symbol {lean_string(h[1])})"
    if k in ("ctor", "isCtor"):
        return f"(.{k} {lean_string(h[1])} {lean_string(h[2])})"
    if k == "field":
        return f"(.field {lean_string(h[1])} {lean_string(h[2])} {h[3]})"
    return "." + k


class Writer:
    """Names each term used more than once, so a long proof stays a short file."""

    def __init__(self):
        self.names = {}
        self.defs = []

    def text(self, t):
        k = t[0]
        if k == "var":
            return f"(.var {lean_var((t[1], t[2]))})"
        if k == "bool":
            return ".true_" if t[1] else ".false_"
        if k == "int":
            return f"(.int ({t[1]}))"
        if t in self.names:
            return self.names[t]
        if k == "app":
            body = f"(.app {lean_head(t[1])} [{', '.join(self.text(a) for a in t[2])}])"
        else:
            body = f"(.bind .{t[1]} {lean_var(t[2])} {self.text(t[3])})"
        name = f"t{len(self.names)}"
        self.names[t] = name
        self.defs.append(f"def {name} : Term := {body}")
        return name

    def line(self, l):
        k = l[0]
        if k == "assume":
            return f".assume {self.text(l[1])}"
        if k == "scope":
            return f".scope {self.text(l[1])} {l[2]}"
        if k == "congUnderBinder":
            return f".congUnderBinder .{l[1]} {lean_var(l[2])} {l[3]}"
        args = ", ".join(self.text(a) for a in l[3])
        return f".apply .{l[1]} {l[2]} [{args}]"


def main():
    question_path, proof_path, module = sys.argv[1:4]
    q = Question()
    assertions = []
    # Datatype and sort names first, so a field's sort reads right.
    forms = parse(open(question_path).read())
    for form in forms:
        if form[0] == "declare-datatype":
            q.datatypes[form[1]] = []
    for form in forms:
        if form[0] == "assert":
            assertions.append(q.term(form[1], {}))
        else:
            q.declare(form)

    proof_forms = parse(open(proof_path).read())
    assert proof_forms[0] == "unsat"
    steps = [f for f in proof_forms[1] if not f[0].startswith("declare")]
    lines = Translator(q, steps).run()

    w = Writer()
    assertion_text = ", ".join(w.text(a) for a in assertions)
    line_text = ",\n  ".join(w.line(l) for l in lines)
    print("import Checker.Proof\n")
    print("/-! Generated by translate/cpc_to_lean.py from census/questions and census/proofs."
          " Do not edit. -/\n")
    print("set_option maxRecDepth 100000\n")
    print(f"namespace Checker.Replay.{module}\n")
    print("def signature : Signature where")
    print(f"  sorts := [{', '.join(lean_string(s) for s in q.sorts)}]")
    syms = ", ".join(f"({lean_string(n)}, [{', '.join(lean_ty(a) for a in ts[0])}], {lean_ty(ts[1])})"
                     for n, ts in q.symbols.items())
    print(f"  symbols := [{syms}]")
    dts = ", ".join(
        f"({lean_string(d)}, [" + ", ".join(
            f"({lean_string(c)}, [{', '.join(lean_ty(x) for x in fs)}])" for c, fs in cs) + "])"
        for d, cs in q.datatypes.items())
    print(f"  datatypes := [{dts}]\n")
    print("\n".join(w.defs) + "\n")
    print(f"def assertions : List Term := [{assertion_text}]\n")
    print(f"def proof : List Line := [\n  {line_text}]\n")
    print("/-- The checker accepts cvc5's proof that these assertions can't all hold. -/")
    print("theorem accepted : accepts signature assertions .false_ proof = true := by")
    print("  decide +kernel\n")
    print(f"end Checker.Replay.{module}")


if __name__ == "__main__":
    main()
