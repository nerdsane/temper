"""Split Temper Quint into ordered module files and reassemble its single spec."""

import argparse
import re
from pathlib import Path

# Keep literals and comments whole. Only whitespace and punctuation can be wrap points.
TOKEN = re.compile(
    r'\#![^\n]*|//[^\n]*|/\*[\s\S]*?\*/|"(?:[^"\\]|\\[\s\S])*"'
    r"|[A-Za-z_][A-Za-z_0-9]*|[^\s]"
)
NAME = re.compile(r"[A-Za-z_][A-Za-z_0-9]*")
GENERATED_BEGIN = "// temper:generated begin"
GENERATED_END = "// temper:generated end"


def module_starts(source: str) -> list[tuple[str, int]]:
    """Find top-level modules in bundle order, ignoring strings and comments."""
    tokens = list(TOKEN.finditer(source))
    starts = []
    depth = 0
    for index, token in enumerate(tokens):
        word = token.group()
        if depth == 0 and word == "module":
            name = tokens[index + 1].group() if index + 1 < len(tokens) else ""
            if not NAME.fullmatch(name):
                raise ValueError("expected module name")
            starts.append((name, token.start()))
        depth += int(word == "{") - int(word == "}")
    if depth or not starts or len({name for name, _ in starts}) != len(starts):
        raise ValueError("expected balanced modules with distinct names")
    return starts


def wrap(source: str, width: int) -> str:
    """Wrap long lines at token boundaries, preserving comments and generated text."""
    candidates = set()
    protected = set()
    generated = False
    previous_end = 0
    for token in TOKEN.finditer(source):
        word = token.group()
        if word == GENERATED_BEGIN:
            generated = True
        if generated or word.startswith(("//", "/*", "#!")):
            start = source.rfind("\n", 0, token.start()) + 1
            end = source.find("\n", token.end())
            if end == -1:
                end = len(source)
            protected.update(range(start, end + 1))
            if word == GENERATED_END:
                generated = False
        elif (
            token.start() > previous_end
            or source[previous_end - 1 : previous_end] == ","
        ):
            candidates.add(token.start())
        previous_end = token.end()

    result = []
    offset = 0
    for line in source.splitlines(keepends=True):
        original_length = len(line)
        if len(line.rstrip("\r\n")) > width and offset not in protected:
            line = wrap_line(line, offset, candidates, width)
        result.append(line)
        offset += original_length
    return "".join(result)


def wrap_line(line: str, offset: int, candidates: set[int], width: int) -> str:
    """Prefer breaks after commas, with other existing whitespace as a fallback."""
    content = line.rstrip("\r\n")
    ending = line[len(content) :]
    indent = len(content) - len(content.lstrip())
    continuation = " " * (indent + 2)
    points = [i for i in range(indent + 1, len(content)) if offset + i in candidates]
    parts = []
    start = 0
    prefix = ""
    while len(prefix) + len(content) - start > width:
        fitting = [i for i in points if start < i <= start + width - len(prefix)]
        if not fitting:
            fitting = [i for i in points if i > start][:1]
        if not fitting:
            break
        commas = [i for i in fitting if content[start:i].rstrip().endswith(",")]
        end = (commas or fitting)[-1]
        parts.append(prefix + content[start:end].rstrip())
        start = end
        prefix = continuation
    parts.append(prefix + content[start:])
    return "\n".join(parts) + ending


def split(source: str, output: Path, width: int | None) -> None:
    """Write one file per module and record their existing order in modules.txt."""
    starts = module_starts(source)
    output.mkdir(parents=True)
    (output / "header.txt").write_text(source[: starts[0][1]], encoding="utf-8")
    files = []
    for index, (name, begin) in enumerate(starts):
        end = starts[index + 1][1] if index + 1 < len(starts) else len(source)
        filename = f"{name}.qnt"
        body = source[begin:end]
        (output / filename).write_text(
            wrap(body, width) if width else body, encoding="utf-8"
        )
        files.append(filename)
    (output / "modules.txt").write_text("\n".join(files) + "\n", encoding="utf-8")


def assemble(layout: Path) -> str:
    """Read only manifest-listed modules, in order, without resolving Quint imports."""
    names = (layout / "modules.txt").read_text(encoding="utf-8").splitlines()
    if not names or len(set(names)) != len(names):
        raise ValueError("modules.txt must list each module once")
    parts = [(layout / "header.txt").read_bytes().decode("utf-8")]
    for name in names:
        if not name.endswith(".qnt") or not NAME.fullmatch(name[:-4]):
            raise ValueError(f"invalid module filename {name!r}")
        body = (layout / name).read_bytes().decode("utf-8")
        if [module for module, _ in module_starts(body)] != [name[:-4]]:
            raise ValueError(f"{name} must contain exactly its named module")
        if parts[-1] and not parts[-1].endswith("\n"):
            parts.append("\n")
        parts.append(body)
    return "".join(parts)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    splitter = commands.add_parser("split")
    splitter.add_argument("source", type=Path)
    splitter.add_argument("output", type=Path)
    splitter.add_argument("--width", type=int, default=100)
    splitter.add_argument("--preserve", action="store_true")
    assembler = commands.add_parser("assemble")
    assembler.add_argument("layout", type=Path)
    assembler.add_argument("output", type=Path)
    args = parser.parse_args()
    if args.command == "split":
        if args.width < 1:
            parser.error("--width must be positive")
        split(
            args.source.read_bytes().decode("utf-8"),
            args.output,
            None if args.preserve else args.width,
        )
    else:
        args.output.write_text(assemble(args.layout), encoding="utf-8")


if __name__ == "__main__":
    main()
