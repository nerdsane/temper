"""Render kept.qnt in the declaration syntax of the release that admits it."""

import re
import sys
from pathlib import Path


CURRENT = "  pure val integrations: List[IntegrationDecl] = ["
LEGACY = "  pure val doors: List[DoorDecl] = ["
HANDLE = '    Secret({ name: "api_key" }),'
DESTINATION = re.compile(r"^    Destination(?:Door)?\(\{\n.*?^    \}\),\n", re.M | re.S)
FIELDS = (
    re.compile(r'\n      name: ".*?"'),
    re.compile(r'host: ".*?"'),
    re.compile(r'middleware: .*?, params: \[.*?\], keys: \[.*?\],'),
)


def render(outside, fixture):
    declarations = [line for line in outside.splitlines() if line in (CURRENT, LEGACY)]
    inside = [item for item in DESTINATION.findall(outside) if '\n      name: "inside",' in item]
    own = DESTINATION.findall(fixture)
    if len(declarations) != 1 or len(inside) != 1 or len(own) != 2:
        sys.exit("expected one release declaration, one inside destination and two fixture destinations")
    legacy = declarations[0] == LEGACY
    if inside[0].startswith("    DestinationDoor(") != legacy:
        sys.exit("the release's destination constructor does not match its declaration")
    if any(len(field.findall(item)) != 1 for field in FIELDS for item in inside + own):
        sys.exit("expected one name, host and signing configuration per destination")
    lines = fixture.splitlines()
    if lines.count(CURRENT) != 1 or lines.count(HANDLE) != 1:
        sys.exit("expected the fixture's integration list and api_key handle")

    # Copy the release's endpoint shape and use each fixture destination's own fields.
    def as_released(match):
        written = inside[0]
        for field in FIELDS:
            value = field.search(match.group()).group()
            written = field.sub(lambda _: value, written)
        return written

    if legacy:
        fixture = fixture.replace(CURRENT, LEGACY).replace(HANDLE, HANDLE.replace("Secret(", "KeyDoor("))
    return DESTINATION.sub(as_released, fixture)


if __name__ == "__main__":
    outside, fixture = (Path(path).read_text() for path in sys.argv[1:])
    sys.stdout.write(render(outside, fixture))
