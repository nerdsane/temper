#!/usr/bin/env bash
# The runtime hold's canary (decision 207), which checks/60-no-phase-without-faults runs after the guard's own: the
# guard's walk can't see a move sent through a sender the install path shares, so the fronts refuse, at run time, any
# caller not marked as the install path's while the run's faults are held (scenarios/suite/front.rs `Front::drive`).
# This applies guard-canaries/runtime/a-move-sent-through-a-caller-before-the-faults.patch to a worktree of HEAD, and
# runs storm seed 0 there and on the clean tree, each the scenarios binary as dst runs it (env -i, an empty directory):
# the canary must exit 1 with the refusal's own words, and the clean seed must pass. Exit 1 when the canary is not
# refused so, and 2 when this could not show it (the clean seed failing among that).
set -uo pipefail
patch=guard-canaries/runtime/a-move-sent-through-a-caller-before-the-faults.patch
want="a storm request was sent before the faults began"
common=$(git rev-parse --path-format=absolute --git-common-dir) || exit 2
# A fixed worktree and target, so a run after this one builds only what changed.
tree="$common/temper-v2/runtime-canary-tree"
target="${CARGO_TARGET_DIR:-$PWD/target}/runtime-canary"
git worktree remove -f "$tree" 2>/dev/null; rm -rf "$tree"; git worktree prune
git worktree add -q --detach "$tree" HEAD || exit 2
git -C "$tree" apply "$PWD/$patch" || { echo "runtime canary: $patch does not apply to HEAD" >&2; exit 2; }
seed0() { # seed0 <tree> <target>: storm seed 0's exit and its failure line, if any
  (cd "$1" && CARGO_TARGET_DIR="$2" cargo build -q --locked --bin temper-scenarios) || return 2
  local d rc; d=$(mktemp -d)
  (cd "$d" && timeout 3600 env -i "$2/debug/temper-scenarios" --run a_storm_holds_every_invariant --seed 0 \
    < /dev/null > out.txt 2> err.txt); rc=$?
  said=$(grep -h '^a_storm_holds_every_invariant seed 0: ' "$d/out.txt" "$d/err.txt" | tail -1)
  rm -rf "$d"
  return $rc
}
seed0 "$PWD" "${CARGO_TARGET_DIR:-$PWD/target}/runtime-clean"; clean=$?
if [ "$clean" != 0 ]; then
  echo "runtime canary: the clean tree's storm seed 0 exits $clean, so the canary can't be told from it: ${said:-}" >&2
  git worktree remove -f "$tree"; exit 2
fi
seed0 "$tree" "$target"; planted=$?
git worktree remove -f "$tree"
if [ "$planted" = 1 ] && [[ "$said" == *"$want"* ]]; then
  echo "runtime canary $(basename "$patch"): caught at run time: ${said#a_storm_holds_every_invariant seed 0: }"
  exit 0
fi
echo "runtime canary $(basename "$patch"): MISSED, storm seed 0 exited $planted without \"$want\": ${said:-nothing said}"
exit 1
