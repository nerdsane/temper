#!/bin/bash
# Writes the log model's traces that scenarios/suite/mbt.rs replays, into this folder, from the repository's root:
#   bash scenarios/suite/traces/generate.sh
# with Quint 0.33.0 on PATH (the workspaces have it in ~/opt/bin). See README.md here for what each trace is.
set -eu
out=$(cd "$(dirname "$0")" && pwd)
d=$(mktemp -d)
cp models/kernel/quint/kernel.qnt models/kernel/quint/log.qnt "$d"/
sha256sum models/kernel/quint/kernel.qnt models/kernel/quint/log.qnt
quint --version
cd "$d"
# The model's constants at README.md's default size (models/kernel/quint/README.md, "Sizes"), as values, so that
# `quint run` needs no instance; and unload and load out of `step`, which leaves a subset of the model's runs.
sed -i \
  -e 's/^  const NODE_NAMES: Set\[str\]$/  pure val NODE_NAMES: Set[str] = Set("n1", "n2")/' \
  -e 's/^  const CRASHES: int$/  pure val CRASHES: int = 1/' \
  -e 's/^  const STEALS: int$/  pure val STEALS: int = 1/' \
  -e 's/^  const RULE_REMOVED: str$/  pure val RULE_REMOVED: str = "none"/' \
  -e 's/^  const KEYS: Set\[str\]$/  pure val KEYS: Set[str] = Set("k1", "k2")/' \
  -e 's/^  const MOVES: Set\[str\]$/  pure val MOVES: Set[str] = Set("a", "b")/' \
  -e '/^      unload(n),$/d' -e '/^      load(n),$/d' log.qnt
for seed in 1 2 3 4 5 6 7 8; do
  quint run --backend=typescript --mbt --max-steps=24 --max-samples=1 --n-traces=1 --seed=$seed --main=log \
    --out-itf="$out/random-$seed.itf.json" log.qnt
done
# Each witness is false in the state to reach (models/kernel/quint/README.md), so its run stops there, exit 1.
for w in witness_two_nodes_hold_at_once witness_the_fence_holds_an_answer_back witness_an_answer_outlives_a_takeover \
         witness_a_repeat_reaches_the_new_holder witness_a_write_lands_after_replacement; do
  quint run --backend=typescript --mbt --max-steps=24 --max-samples=20000 --n-traces=1 --seed=1 --main=log \
    --invariant=$w --out-itf="$out/$w.itf.json" log.qnt || true
done
