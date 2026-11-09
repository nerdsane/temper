#!/usr/bin/env python3
"""What Verus reads of a core crate's file. rustc reads the file as it stands, with its proofs in comments.

A core crate depends on nothing outside the core, Verus's own library included, so its proofs live in comments
that open with `/*@` and close with `@*/`, or under `crates/temper-ir/src` with `/*~` and `~*/`, since
checks/47-ir-encoding-proof holds `/*@` there to the marks of its own proof. Taking those two marks away gives
what Verus reads:

    /*@ verus! { @*/ ... /*@ } @*/    code Verus proves, as it stands
    /*@ data { @*/ ... /*@ } @*/      types Verus reads the shape of, and whose Clone it does not read
    -> T /*@ named x @*/              names what a function returns, as Verus writes it
    /*@ ... @*/                       anything else: a promise, or how one is proved

Verus can't read a derived Clone on a type that holds itself through a collection, and takes it for a function
that calls itself. So in a `data` block a derived Clone gives way to an empty one outside what Verus proves. No
proof can call it, so none rests on it, and the copy only ever goes through rustc's checks, and never runs.

    open_marks.py open <file>...      opens a copy's marks in place, or refuses a trust escape
    open_marks.py promises <file>     prints what the file promises, one mark a line
"""
import re
import sys

MARK = re.compile(r"/\*@(.*?)@\*/", re.S)
DATA_OPEN = "/*@ data { @*/"
CLOSE = "/*@ } @*/"

# What holds no promise: the blocks, and what Verus proves erased. These can't make a function promise less, so
# changing one needs no new pin. Any other mark is a promise, and the check pins it.
NOT_A_PROMISE = re.compile(r"\s*(verus!\s*\{|data\s*\{|\}\s*$|named\s|use\s[^;]*;\s*$|it:\s*$|proof\s|invariant\s|decreases\s|assert\s*\(|let ghost\s)")

# The same rule as checks/42-no-escapes, which reads no comment.
ESCAPES = re.compile(
    r"\b(assume|admit)\s*\(|\b(external|external_body|external_fn_specification|external_type_specification"
    r"|external_trait_specification|assume_specification|cfg|cfg_attr|unsafe)\b|verifier::|#!\["
)


def stub_clones(body):
    """Takes Clone off each derive in a data block, unless Copy needs it, and says what stands in for it."""
    stubs = []

    def one(found):
        names = [name.strip() for name in found.group(1).split(",") if name.strip()]
        if "Clone" not in names or "Copy" in names:
            return found.group(0)
        names.remove("Clone")
        item = re.search(r"(?:struct|enum) (\w+)(<[^>{(]*>)?", found.group(2))
        name, generics = item.group(1), item.group(2)
        if generics:
            params = [param.split(":")[0].strip() for param in generics[1:-1].split(",")]
            bounds = ", ".join(param if param.startswith("'") else f"{param}: Clone" for param in params)
            stubs.append(f"impl<{bounds}> Clone for {name}<{', '.join(params)}> {{ fn clone(&self) -> Self {{ loop {{}} }} }}")
        else:
            stubs.append(f"impl Clone for {name} {{ fn clone(&self) -> Self {{ loop {{}} }} }}")
        return "#[derive(" + ", ".join(names) + ")]" + found.group(2)

    derive = r"#\[derive\(([^)]*)\)\]((?:\s*#\[[^\n]*\])*\s*(?:pub(?:\([^)]*\))? )?(?:struct|enum) [^\n]*)"
    return re.sub(derive, one, body), stubs


def open_data_blocks(text):
    out = []
    at = 0
    while (start := text.find(DATA_OPEN, at)) >= 0:
        end = text.find(CLOSE, start)
        if end < 0:
            raise SystemExit("a data block with no end")
        body, stubs = stub_clones(text[start + len(DATA_OPEN) : end])
        out += [text[at:start], "/*@ verus! { @*/", body, CLOSE, "\n", "\n".join(stubs), "\n"]
        at = end + len(CLOSE)
    out.append(text[at:])
    return "".join(out)


def read_marked(path):
    with open(path, encoding="utf-8") as file:
        return file.read().replace("/*~", "/*@").replace("~*/", "@*/")


def open_file(path):
    text = read_marked(path)
    if "/*@" not in text:
        return
    for mark in MARK.findall(text):
        escape = ESCAPES.search(mark)
        if escape:
            print(f"{path}: a trust escape in what it says to Verus: {escape.group(0)}", file=sys.stderr)
            sys.exit(1)
    text = open_data_blocks(text)
    # The first block of a file brings in the macro it is written in.
    text = text.replace("/*@ verus! { @*/", "/*@ use vstd::prelude::*; @*/ /*@ verus! { @*/", 1)
    text = re.sub(r"-> ([^\n/]+?)\s+/\*@ named (\w+) @\*/", r"-> (\2: \1)", text)
    text = re.sub(r"/\*@ ?", "", text)
    text = re.sub(r" ?@\*/", "", text)
    with open(path, "w", encoding="utf-8") as file:
        file.write(text)


def promises(path):
    text = read_marked(path)
    for mark in MARK.findall(text):
        if not NOT_A_PROMISE.match(mark):
            print(" ".join(mark.split()))


def main():
    command, *paths = sys.argv[1:]
    if command == "open":
        for path in paths:
            open_file(path)
    elif command == "promises":
        for path in paths:
            promises(path)
    else:
        raise SystemExit("open_marks.py open|promises <file>...")


main()
