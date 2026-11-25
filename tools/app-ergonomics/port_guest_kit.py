"""Replace an exact shared guest source prefix with a pin line naming the kit, and put the kit beside the modules at
kits/<its sha256>, where admission reads it: admission holds no kit of its own."""

import argparse
import hashlib
from pathlib import Path

MARKER = b"// temper-guest-kit-sha256: "
KIT = Path(__file__).resolve().parents[2] / "kits/json-calendar-v1.rs"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("sources", type=Path, nargs="+")
    args = parser.parse_args()
    kit = KIT.read_bytes()
    digest = hashlib.sha256(kit).hexdigest()
    marker = MARKER + digest.encode("ascii") + b"\n"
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
    (args.output / "kits").mkdir()
    (args.output / "kits" / digest).write_bytes(kit)


if __name__ == "__main__":
    main()
