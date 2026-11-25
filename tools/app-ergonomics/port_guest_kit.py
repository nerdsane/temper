"""Replace an exact shared guest source prefix with admission's pinned kit reference."""

import argparse
import hashlib
from pathlib import Path

MARKER = b"// temper-guest-kit-sha256: "
GUEST_KITS = Path(__file__).resolve().parents[2] / "crates/temper-admission/src/modules/guest_kits.rs"
KIT_OPENS = b'const JSON_CALENDAR_V1: &str = r#"'
KIT_CLOSES = b'"#;\n'


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("sources", type=Path, nargs="+")
    args = parser.parse_args()
    kit = GUEST_KITS.read_bytes().split(KIT_OPENS, 1)[1].split(KIT_CLOSES, 1)[0]
    marker = MARKER + hashlib.sha256(kit).hexdigest().encode("ascii") + b"\n"
    shared_prefix = kit + b"\n"
    ports = {}
    for path in args.sources:
        body = path.read_bytes()
        if not body.startswith(shared_prefix):
            parser.error(f"{path} has a different helper prefix")
        if path.name in ports:
            parser.error(f"duplicate module filename {path.name}")
        ports[path.name] = marker + body[len(shared_prefix) :]
    args.output.mkdir(parents=True)
    for name, body in ports.items():
        (args.output / name).write_bytes(body)


if __name__ == "__main__":
    main()
