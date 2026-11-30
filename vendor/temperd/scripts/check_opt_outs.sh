#!/usr/bin/env bash
# Opt-outs from the determinism linter under crates/. Production threads need two, each named
# in crates/runtime/src/spawn.rs and nowhere else, and any other is a failure. This counts them
# exactly, because a third one in spawn.rs is a decision for a person to make.
set -euo pipefail
cd "$(dirname "$0")/.."

SPAWN=crates/runtime/src/spawn.rs
EXPECTED=2

others=$(grep -rnE 'nondeterministic_|pointer_address|determinism-ok' crates | grep -v "^$SPAWN:" || true)
if [ -n "$others" ]; then
  echo "$others"
  echo "determinism opt-out found outside $SPAWN" >&2
  exit 1
fi
count=$(grep -cE 'nondeterministic_|pointer_address|determinism-ok' "$SPAWN")
if [ "$count" != "$EXPECTED" ]; then
  echo "$SPAWN has $count determinism opt-outs, and $EXPECTED are allowed" >&2
  exit 1
fi
# Nothing the simulator runs may reach production threads through this crate.
for crate in temperd-execution temperd-messaging temperd-dst temperd-simdisk; do
  if cargo tree -p "$crate" -e normal --prefix none | grep -q '^temperd-runtime '; then
    echo "$crate depends on temperd-runtime" >&2
    exit 1
  fi
done
