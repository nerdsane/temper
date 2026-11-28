#!/usr/bin/env bash
# walk.sh walk [rule ...] | walk.sh stalls: builds models/adoption-tie and runs it, by hand. It is in no row of
# checks/models-of-the-rest/walks.txt: at main the code lacks the three fixes the model holds (README.md), so `walk`
# must find them apart, and `stalls` replays the model's counterexamples at main through the code, red.
# On a workspace, never on the laptop. Exit 1: the two differ, or a stall is red in the code; 2: it could not run.
set -u
cd "$(git rev-parse --show-toplevel)" || exit 2
manifest=models/adoption-tie/Cargo.toml
target="${CARGO_TARGET_DIR:-target/adoption-tie}"
cargo fetch --locked -q --manifest-path "$manifest" || exit 2
CARGO_TARGET_DIR="$target" cargo build --offline --locked -q --manifest-path "$manifest" || exit 2
exec "$target/debug/adoption-tie" "$@"
