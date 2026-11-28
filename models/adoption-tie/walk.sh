#!/usr/bin/env bash
# walk.sh walk [rule ...] | walk.sh stalls | walk.sh long-look | walk.sh pass-listing | walk.sh two-apps: builds models/adoption-tie and runs it. checks/79-models-of-the-rest walks
# its row of checks/models-of-the-rest/walks.txt; `stalls` replays the model's counterexamples at main through the held
# model and the code, which must get there.
# On a workspace, never on the laptop. Exit 1: the two differ, or a stall is red in the code; 2: it could not run.
set -u
cd "$(git rev-parse --show-toplevel)" || exit 2
manifest=models/adoption-tie/Cargo.toml
target="${CARGO_TARGET_DIR:-target/adoption-tie}"
cargo fetch --locked -q --manifest-path "$manifest" || exit 2
CARGO_TARGET_DIR="$target" cargo build --offline --locked -q --manifest-path "$manifest" || exit 2
exec "$target/debug/adoption-tie" "$@"
