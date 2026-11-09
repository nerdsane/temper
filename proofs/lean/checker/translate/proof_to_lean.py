#!/usr/bin/env python3
"""Reads a question and a proof in the one proof language, and writes them as Lean terms and commands.

This is the mapping between the Rust checker's text and Lean's `Term` and `Command`, so that one stored
proof can go through both checkers (C-12). It reads what `text.rs` and `mod.rs` read. It is untrusted, as
every translator is: what it writes is then judged by the checker running in Lean's kernel, so a wrong
translation of a proof can only be refused. What Lean's kernel can't see is whether the question was read
right, which `InPlainWords` answers for two questions by stating them with no formula in sight.

Text this can't read, it writes as `unreadable`, a term with no sort, so the command that holds it is
refused where the Rust checker refuses it. A term past the Rust checker's limits it refuses the same way,
as Lean's kernel can't walk a term of 2^40 nodes.
"""
import hashlib
import re
import sys
from pathlib import Path

sys.setrecursionlimit(100000)


def limit(name):
    """A limit's value, read from the one file that defines it (C-04), or no translation at all."""
    limits = (Path(__file__).resolve().parents[4] / "crates/temper-ir/src/limits.rs").read_text()
    found = re.search(rf'pub (?:/\*~ exec ~\*/ )?const {name}: Limit<\w+> = Limit::new\(\s*"[^"]*",\s*\w+\(([\d_]+)\)', limits)
    if found is None:
        raise SystemExit(f"limits.rs holds no plain number for {name}, so the reader has no limit to keep to")
    return int(found.group(1).replace("_", ""))


RECURSION = limit("RECURSION")
TERM_NODES = limit("TERM_NODES")

OPS = {"not": ".not", "and": ".and", "or": ".or", "=>": ".implies", "xor": ".xor", "=": ".eq",
       "distinct": ".distinct", "ite": ".ite", "+": ".add", "-": ".sub", "*": ".mul", "<": ".lt",
       "<=": ".le", ">": ".gt", ">=": ".ge", "select": ".select", "store": ".store"}
RESERVED = {"true", "false", "forall", "exists", "var", "is", "purify", "witness", "list", "_",
            "!", "as", "let", "match", "par", "lambda", "BINARY", "DECIMAL", "HEXADECIMAL", "NUMERAL", "STRING"}
BUILTIN_SORTS = {"Bool", "Int", "Array", "Real", "String", "RegLan", "BitVec", "FloatingPoint", "Float16",
                 "Float32", "Float64", "Float128", "RoundingMode", "Seq", "Set", "UnitTuple", "Relation", "Table"}
SOLVERS_FAMILIES = ("is-", "bv", "bag.", "ff.", "fp.", "int.", "nullable.", "re.", "real.", "rel.", "sep.", "seq.",
                    "set.", "str.", "table.", "tuple.")
SOLVERS_FUNCTIONS = {"/", "/_total", "^", "abs", "arccos", "arccot", "arccsc", "arcsec", "arcsin", "arctan", "bag",
                     "concat", "cos", "cot", "csc", "div", "div_total", "eqrange", "exp", "fp", "is_int", "mod",
                     "mod_total", "piand", "pto", "root-obj", "sec", "sep", "sin", "sqrt", "tan", "to_int", "to_real",
                     "tuple", "sbv_to_int", "ubv_to_int", "wand", "RNA", "RNE", "RTN", "RTP", "RTZ",
                     "roundNearestTiesToAway", "roundNearestTiesToEven", "roundTowardNegative",
                     "roundTowardPositive", "roundTowardZero"}
PLAIN_TEXT = re.compile(r"[ -~\n\t]*\Z")
PLAIN_WORD = re.compile(r"(-?(0|[1-9][0-9]*)|(?!-?[0-9])[A-Za-z0-9~!@$%^&*_\-+=<>.?/]+)\Z")
RULE_WORD = re.compile(r"[-_]")


class Refuse(Exception):
    """Text the language has no reading for, or past a limit. `why` is the Rust checker's word for it."""

    def __init__(self, why):
        super().__init__(why)
        self.why = why


def camel(name):
    words = RULE_WORD.split(name)
    return words[0] + "".join(w[:1].upper() + w[1:] for w in words[1:])


def lean_string(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


# ---- S-expressions ----

def read_sexps(text):
    """What `read_sexps` reads. A list is a Python list, a word a str, and a quoted string a tuple."""
    out, stack, i, n = [], [], 0, len(text)
    while i < n:
        c = text[i]
        if c.isspace():
            i += 1
        elif c == ";":
            end = text.find("\n", i)
            i = n if end < 0 else end + 1
        elif c == "(":
            if len(stack) >= RECURSION:
                raise Refuse("Limit")
            stack.append([])
            i += 1
        elif c == ")":
            if not stack:
                raise Refuse("Malformed")
            done = stack.pop()
            (stack[-1] if stack else out).append(done)
            i += 1
        elif c == '"':
            end = text.find('"', i + 1)
            if end < 0:
                raise Refuse("Malformed")
            (stack[-1] if stack else out).append((text[i + 1:end],))
            i = end + 1
        else:
            j = i
            while j < n and not text[j].isspace() and text[j] not in '();"':
                j += 1
            (stack[-1] if stack else out).append(text[i:j])
            i = j
    if stack:
        raise Refuse("Malformed")
    return out


def write_sexp(e):
    if isinstance(e, str):
        return e
    if isinstance(e, tuple):
        return '"' + e[0] + '"'
    return "(" + " ".join(write_sexp(x) for x in e) + ")"


def is_number(word):
    digits = word[1:] if word.startswith("-") else word
    return digits != "" and digits.isascii() and digits.isdigit()


def is_reserved(word):
    # `+5` is a number to the Rust's `parse`, and so is reserved there, though no term reads it as one.
    return (word.startswith(("@", ".")) or word in RESERVED or word in OPS or is_number(word)
            or (word.startswith("+") and is_number(word[1:])))


def is_solvers_function(word):
    """What `is_solvers_function` in `text.rs` says: what no constructor or selector can be named."""
    return word.startswith(SOLVERS_FAMILIES) or word in SOLVERS_FUNCTIONS


def refuse_words_a_solver_reads_otherwise(commands):
    """What `refuse_words_a_solver_reads_otherwise` in `text.rs` refuses."""
    waiting = list(commands)
    while waiting:
        e = waiting.pop()
        if isinstance(e, str) and not PLAIN_WORD.match(e):
            raise Refuse("Unsupported")
        if isinstance(e, list):
            waiting += e


class Reader:
    """A question's declarations, and the Lean terms read so far, each written once."""

    def __init__(self):
        self.sorts = []
        self.symbols = []
        self.datatypes = []
        self.datatype_texts = {}
        self.names = {}
        self.defs = []
        self.seen = {}
        self.nodes = {}

    # ---- declarations ----

    def sort(self, e):
        if isinstance(e, str):
            if e == "Bool":
                return ".bool"
            if e == "Int":
                return ".int"
            if e in self.sorts:
                return f"(.sort {lean_string(e)})"
            if any(d == e for d, _ in self.datatypes):
                return f"(.data {lean_string(e)})"
            raise Refuse("Unsupported")
        if isinstance(e, list) and len(e) == 3 and e[0] == "Array":
            return f"(.map {self.sort(e[1])} {self.sort(e[2])})"
        raise Refuse("Unsupported" if isinstance(e, list) else "Malformed")

    def declare(self, name, kind):
        if name in self.names and self.names[name] != kind:
            raise Refuse("Term")
        self.names[name] = kind

    def question(self, text):
        """Reads a question's commands, and gives its facts and the hash that names it."""
        if not PLAIN_TEXT.match(text):
            raise Refuse("Unsupported")
        commands = read_sexps(text)
        refuse_words_a_solver_reads_otherwise(commands)
        canonical, facts, sorts_said, functions_said = "", [], set(), set()

        def said_once(said, name):
            if name in said:
                raise Refuse("Term")
            said.add(name)

        for command in commands:
            canonical += write_sexp(command) + "\n"
            if not isinstance(command, list):
                raise Refuse("Malformed")
            match command:
                case ["declare-sort", str(name), "0"]:
                    self.refuse_reserved_sort(name)
                    said_once(sorts_said, name)
                    if any(d == name for d, _ in self.datatypes):
                        raise Refuse("Term")
                    if name not in self.sorts:
                        self.sorts.append(name)
                case ["declare-const", str(name), sort]:
                    self.refuse_reserved(name)
                    said_once(functions_said, name)
                    self.function(name, [], sort)
                case ["declare-fun", str(name), list(params), result]:
                    self.refuse_reserved(name)
                    said_once(functions_said, name)
                    self.function(name, params, result)
                case ["declare-datatype", str(name), list(ctors)]:
                    self.refuse_reserved_sort(name)
                    said_once(sorts_said, name)
                    self.datatype(name, ctors)
                case ["assert", fact]:
                    facts.append(self.term(fact, [], {}, True))
                case _:
                    raise Refuse("Unsupported")
        return facts, hashlib.sha256(canonical.encode()).hexdigest()

    def refuse_reserved(self, name):
        if is_reserved(name):
            raise Refuse("ReservedName")

    def refuse_reserved_sort(self, name):
        if name in BUILTIN_SORTS:
            raise Refuse("ReservedName")
        self.refuse_reserved(name)

    def refuse_datatype_name(self, name):
        if is_solvers_function(name):
            raise Refuse("ReservedName")
        self.refuse_reserved(name)

    def function(self, name, params, result):
        self.refuse_reserved(name)
        entry = (name, [self.sort(p) for p in params], self.sort(result))
        if entry not in self.symbols:
            self.declare(name, ("function", tuple(entry[1]), entry[2]))
            self.symbols.append(entry)

    def datatype(self, name, ctors):
        """A selector said twice is refused here: `Signature` holds a field by its position, so it can't say
        that one name reads two fields. A datatype said again must be what it was, since a lemma's question
        can declare what this one does. What else a signature can get wrong, Lean's `wellFormed` refuses."""
        if name in self.sorts:
            raise Refuse("Term")
        if name in self.datatype_texts:
            if self.datatype_texts[name] != write_sexp(ctors):
                raise Refuse("Term")
            return
        self.datatype_texts[name] = write_sexp(ctors)
        written = []
        self.datatypes.append((name, written))
        for ctor in ctors:
            if not (isinstance(ctor, list) and ctor and isinstance(ctor[0], str)):
                raise Refuse("Malformed")
            self.refuse_datatype_name(ctor[0])
            fields = []
            for i, field in enumerate(ctor[1:]):
                if not (isinstance(field, list) and len(field) == 2 and isinstance(field[0], str)):
                    raise Refuse("Malformed")
                self.refuse_datatype_name(field[0])
                self.declare(field[0], ("selector", name, ctor[0], i))
                fields.append(self.sort(field[1]))
            self.declare(ctor[0], ("constructor", name, ctor[0]))
            written.append((ctor[0], fields))

    def signature(self):
        symbols = ", ".join(f"({lean_string(n)}, [{', '.join(ps)}], {r})" for n, ps, r in self.symbols)
        datatypes = ", ".join(
            f"({lean_string(d)}, [" + ", ".join(
                f"({lean_string(c)}, [{', '.join(fs)}])" for c, fs in ctors) + "])"
            for d, ctors in self.datatypes)
        sorts = ", ".join(lean_string(s) for s in self.sorts)
        return ("def signature : Signature where\n"
                f"  sorts := [{sorts}]\n  symbols := [{symbols}]\n  datatypes := [{datatypes}]\n")

    # ---- terms ----

    def named(self, written, parts=()):
        """A name for a term, the same each time it is written. A term past the limit is refused."""
        if written in self.seen:
            return self.seen[written]
        count = 1 + sum(self.nodes.get(p, 1) for p in parts)
        if count > TERM_NODES:
            raise Refuse("Term")
        name = f"t{len(self.defs)}"
        self.defs.append(f"def {name} : Term := {written}")
        self.seen[written] = name
        self.nodes[name] = count
        return name

    def app(self, head, args):
        return self.named(f"(.app {head} [{', '.join(args)}])", args)

    def var(self, name, sort):
        return self.named(f"(.var ⟨{lean_string(name)}, {sort}⟩)")

    def word(self, word, scope, lets):
        if word == "true":
            return ".true_"
        if word == "false":
            return ".false_"
        if is_number(word):
            n = int(word)
            if not -(2 ** 127) <= n < 2 ** 127:
                raise Refuse("Unsupported")
            return f"(.int ({n}))"
        for name, var in reversed(scope):
            if name == word:
                return var[0]
        if word in lets:
            return lets[word]
        return self.call(word, [])

    def call(self, name, args):
        kind = self.names.get(name)
        if kind is None or is_reserved(name):
            raise Refuse("Unsupported")
        match kind:
            case ("function", *_):
                return self.app(f"(.symbol {lean_string(name)})", args)
            case ("constructor", d, c):
                return self.app(f"(.ctor {lean_string(d)} {lean_string(c)})", args)
            case ("selector", d, c, i):
                return self.app(f"(.field {lean_string(d)} {lean_string(c)} {i})", args)

    def tester(self, ctor, of):
        kind = self.names.get(ctor)
        if not (kind and kind[0] == "constructor"):
            raise Refuse("Unsupported" if kind is None else "Term")
        return self.app(f"(.isCtor {lean_string(kind[1])} {lean_string(kind[2])})", [of])

    def term(self, e, scope, lets, in_question=False):
        if isinstance(e, str):
            return self.word(e, scope, lets)
        if isinstance(e, tuple):
            raise Refuse("Unsupported")
        match e:
            case [("forall" | "exists") as word, list(binder), body]:
                outer = len(scope)
                written = []
                for binding in binder:
                    if not (isinstance(binding, list) and len(binding) == 2
                            and isinstance(binding[0], str)):
                        raise Refuse("Malformed")
                    if in_question:
                        self.refuse_reserved(binding[0])
                    sort = self.sort(binding[1])
                    var = self.var(binding[0], sort)
                    written.append(f"⟨{lean_string(binding[0])}, {sort}⟩")
                    scope.append((binding[0], (var, sort)))
                body = self.term(body, scope, lets, in_question)
                del scope[outer:]
                q = ".forall_" if word == "forall" else ".exists_"
                return self.named(f"(.quant {q} [{', '.join(written)}] {body})",
                                  [body] + ["(var)"] * len(written))
            case ["var", str(name), sort] if not in_question:
                return self.var(name, self.sort(sort))
            case ["purify", of]:
                # A question can't write one, and Lean's check of a question's facts refuses it.
                return self.app(".purify", [self.term(of, scope, lets, in_question)])
            case ["witness", of, str(index)] if not in_question:
                if not index.isdigit():
                    raise Refuse("Malformed")
                return self.named(f"(.witness {self.term(of, scope, lets)} {index})")
            case ["is", str(ctor), of] if not in_question:
                return self.tester(ctor, self.term(of, scope, lets, in_question))
            case [["_", "is", str(ctor)], of]:
                if in_question and any(name == ctor for name, _ in scope):
                    raise Refuse("Unsupported")
                return self.tester(ctor, self.term(of, scope, lets, in_question))
            case [str(head), *arguments]:
                if in_question and (not arguments or any(name == head for name, _ in scope)):
                    raise Refuse("Unsupported")
                args = [self.term(a, scope, lets, in_question) for a in arguments]
                if head == "-" and len(args) == 1:
                    if args[0].startswith("(.int (") and not args[0].startswith("(.int (-"):
                        return f"(.int (-{args[0][7:-2]}))"
                    return self.app(".neg", args)
                if head in OPS:
                    return self.app(OPS[head], args)
                return self.call(head, args)
        raise Refuse("Unsupported")


class Proof:
    """Reads a proof's commands into Lean commands, one for each, by the name of the visible step."""

    def __init__(self, reader, lemma_hashes, rule_names):
        self.r = reader
        self.lemmas = lemma_hashes
        self.rules = rule_names
        self.lets = {}
        self.ids = {}
        self.visible = set()
        self.scopes = []
        self.commands = []

    def conclude(self, name):
        if name in self.visible:
            raise Refuse("RepeatedName")
        self.visible.add(name)
        self.ids[name] = len(self.commands)
        if self.scopes:
            self.scopes[-1].append(name)

    def premise(self, name):
        # A name no step has given, or a closed scope's, is one no line of Lean's state holds.
        if not isinstance(name, str):
            raise Refuse("Malformed")
        return str(self.ids.get(name, 1000000000))

    def stated(self, e):
        return f"(some {self.r.term(e, [], self.lets)})"

    def argument(self, a):
        match a:
            case ["list", *items]:
                return f"(.list [{', '.join(self.r.term(i, [], self.lets) for i in items)}])"
        return self.r.term(a, [], self.lets)

    def command(self, c):
        match c:
            case ["let", str(name), term]:
                written = self.r.term(term, [], self.lets)
                if name in self.lets:
                    raise Refuse("RepeatedName")
                self.lets[name] = written
                return f".read {written}"
            case ["assume", str(name), fact]:
                written = self.r.term(fact, [], self.lets)
                out = f".assume {written}"
            case ["suppose", str(name), f]:
                written = self.r.term(f, [], self.lets)
                self.conclude_after_open(name)
                return f".suppose {written}"
            case ["step", str(name), str(rule), list(premises), list(args), *rest]:
                if len(rest) > 1:
                    raise Refuse("Malformed")
                out = self.step(rule, premises, args, rest)
            case ["discharge", str(name), str(premise)]:
                out = f".discharge {self.premise(premise)}"
                if self.scopes:
                    self.visible.difference_update(self.scopes.pop())
            case _:
                raise Refuse("Malformed")
        self.conclude(name)
        return out

    def conclude_after_open(self, name):
        if name in self.visible:
            raise Refuse("RepeatedName")
        self.scopes.append([])
        self.conclude(name)

    def step(self, rule, premises, args, rest):
        if rule not in self.rules:
            raise Refuse("UnknownRule")
        given = "[" + ", ".join(self.premise(p) for p in premises) + "]"
        if rule == "lemma":
            match args:
                case [["hash", str(h)]]:
                    which = self.lemmas.index(h) if h in self.lemmas else 1000000000
                case _:
                    raise Refuse("ArgumentsDoNotFit")
            written = [".lemma", given, str(which)]
        else:
            arguments = ", ".join(self.argument(a) for a in args)
            written = [".step", "." + camel(rule), given, f"[{arguments}]"]
        written.append(self.stated(rest[0]) if rest else "none")
        return " ".join(written)


UNREADABLE = ".read unreadable"


def read_proof(reader, text, question_hash, lemma_hashes, rule_names):
    """The Lean commands of a proof. Past what can be read comes one that is always refused. The second
    value is the Rust checker's word for why, or None. A proof that names another question is refused
    before any command, which is the third value."""
    try:
        sexps = read_sexps(text.replace("@this", question_hash, 1))
    except Refuse as refuse:
        return [UNREADABLE], refuse.why, True
    match sexps[:1]:
        case [["proves", str(h)]]:
            if h != question_hash:
                return [UNREADABLE], "ObligationDiffers", True
        case []:
            return [], None, False
        case _:
            return [UNREADABLE], "Malformed", True
    proof = Proof(reader, lemma_hashes, rule_names)
    for c in sexps[1:]:
        try:
            proof.commands.append(proof.command(c))
        except Refuse as refuse:
            proof.commands.append(UNREADABLE)
            return proof.commands, refuse.why, False
    return proof.commands, None, False


def lean_commands(commands):
    return "[\n  " + ",\n  ".join(commands) + "]" if commands else "[]"
