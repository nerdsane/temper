#!/usr/bin/env bash
# The runtime hold's canaries (decision 207), which checks/60-no-phase-without-faults runs after the guard's own. What
# the guard's walk can't see, the run refuses: while its faults are held, the fronts take no caller not marked as the
# install path's (scenarios/suite/front.rs `Front::drive`), and a node no ask but under that mark
# (crates/temper-sim/src/lib.rs `Sim::refuse_while_held`, first in `Sim::call` and `Sim::send`). Each patch in
# guard-canaries/runtime/ goes into a worktree of HEAD, and storm seed 0 runs there, the scenarios binary as dst runs it
# (env -i, an empty directory): it must exit 1 with the words its `# expect:` line names, or, for one whose line is
# `# expect-panic:`, end in a panic (exit 101) whose words on stderr are those: a draw or a clock read the simulator
# refuses panics where it happens, as `temperd_dst::forbid_clocks_and_entropy_outside_a_node` and the patched getrandom
# have it. The clean tree's seed 0 must pass. Exit 1 when a canary is not refused so, and 2 when this could not show it (the clean seed failing among that).
# No canary reaches the row-move entry (`Sim::when_a_row_moves`): it hands a held request on only when a pointer turn
# moves a row, and at storm seed 0 none does, on any node, while a setup holds the faults, so the request goes after
# they begin, under them (run/logs/dstp-B/held-entries-runtime-canaries-35025690c.log in the records). Its refusal is
# held by the guard's order rule alone.
set -uo pipefail
common=$(git rev-parse --path-format=absolute --git-common-dir) || exit 2
# A fixed worktree and target for each, kept between runs, so a run after this one builds only what changed. A canary's
# worktree is set back to HEAD before its patch goes in (checkout -f, clean -fd), not made again, so its files keep
# their times and only what HEAD or its patch changes builds again; and a canary's target that does not exist yet starts
# as a copy of the clean tree's, as all four build the same command, so the crates from outside, which all four share,
# build once (the DST lead, 14 November: four cold builds took over ten minutes on a loaded workspace). One target each
# still: cargo names our crates' output by their place in the workspace, not by the tree, so trees sharing a target
# would build over one another. And the scenarios binary, whose dep-info names the files it reaches by `#[path]` under
# the tree that built it, is made to build again in each canary's tree after its patch goes in (its main.rs touched), so
# a target copied from the clean tree never hands a canary the clean tree's program; and a canary whose target is new
# gets its worktree new as well, so every one of our crates builds there from that tree, never from what the clean tree
# held. One run at a time takes these worktrees, under a lock in the repository's own directory.
base="${CARGO_TARGET_DIR:-$PWD/target}"
head=$(git rev-parse HEAD) || exit 2
mkdir -p "$common/temper-v2" && exec 5>>"$common/temper-v2/runtime-canary.lock" && flock 5 || exit 2
# When they run (Rita, 26 Nov 11:20 PM ET: a canary loop runs when what it reads changes, and nightly; focus, 27 Nov:
# held only against a shared record, and said on a line of its own). A runtime canary reads its patch, each file a patch
# here patches, the code that refuses it (the header above: the fronts in scenarios/suite/front.rs, the simulator in
# crates/temper-sim, temperd_dst's clock and entropy guard and the patched getrandom under vendor/temperd), what runs it
# (checks/dst-guards/ and its runner, checks/60-no-phase-without-faults) and the build settings. Storm seed 0 on the
# clean tree, which this also runs, is run at every gate by dst's seed 0 of a_storm_holds_every_invariant.
# runtime-canary.record beside the lock names the last main commit whose full run caught every canary; deploy/gate.sh
# writes it from the releases bucket (canaries/runtime-last-full-catch) for its own run and removes it after. With it,
# and a diff from that commit touching none of what the canaries read, they are held: nothing builds, and the line
# saying so goes to runtime-canary.said.<commit>, which the gate puts in its verdict. Any other run, every run with no record
# (pushes, plants, the background checks, the nightly), runs them all; one that catches all names its commit in
# runtime-canary.caught, which the gate takes to the bucket as the new record.
record="$common/temper-v2/runtime-canary.record" said_file="$common/temper-v2/runtime-canary.said.$head"
reads=(guard-canaries/runtime checks/dst-guards checks/60-no-phase-without-faults Cargo.toml rust-toolchain.toml .cargo
  scenarios/suite/front.rs crates/temper-sim vendor/temperd/crates/dst vendor/temperd/getrandom)
reads+=($(sed -n 's#^+++ b/##p' guard-canaries/runtime/*.patch 2>/dev/null | sort -u))
if read -r was <"$record" 2>/dev/null && [[ $was =~ ^[0-9a-f]{40}$ ]] && git cat-file -e "$was^{commit}" 2>/dev/null &&
  changed=$(git diff --name-only "$was" "$head" -- "${reads[@]}") && [ -z "$changed" ]; then
  echo "canaries held: last full catch $was, diff touches none of ${reads[*]}"
  echo "canaries held: last full catch $was, diff touches none of the ${#reads[@]} paths they read" >"$said_file"
  exit 0
fi
seed0() { # seed0 <tree> <target>: storm seed 0's exit, its failure line in `said` and its stderr in `err`
  (cd "$1" && CARGO_TARGET_DIR="$2" cargo build -q --locked --bin temper-scenarios 5>&-) || return 2
  local d rc; d=$(mktemp -d)
  (cd "$d" && timeout 3600 env -i "$2/debug/temper-scenarios" --run a_storm_holds_every_invariant --seed 0 \
    < /dev/null > out.txt 2> err.txt 5>&-); rc=$?
  said=$(grep -h '^a_storm_holds_every_invariant seed 0: ' "$d/out.txt" "$d/err.txt" | tail -1)
  err=$(grep -v '^note: ' "$d/err.txt" | tail -20)
  rm -rf "$d"
  return $rc
}
seed0 "$PWD" "$base/runtime-clean"; clean=$?
if [ "$clean" != 0 ]; then
  echo "runtime canaries: the clean tree's storm seed 0 exits $clean, so no canary can be told from it: ${said:-}" >&2
  exit 2
fi
missed=0
for patch in guard-canaries/runtime/*.patch; do
  [ -e "$patch" ] || continue
  name=$(basename "$patch" .patch)
  want=$(sed -n 's/^# expect: //p' "$patch") wanted=1
  [ -n "$want" ] || { want=$(sed -n 's/^# expect-panic: //p' "$patch") wanted=101; }
  [ -n "$want" ] || { echo "runtime canary $name: names no message by an \`# expect:\` or \`# expect-panic:\` line" >&2; exit 2; }
  tree="$common/temper-v2/runtime-canary-$name"
  fresh=; [ -d "$base/runtime-$name" ] || fresh=1
  if [ -n "$fresh" ] || ! { [ -e "$tree/.git" ] && git -C "$tree" checkout -q -f --detach "$head" && git -C "$tree" clean -q -fd; }; then
    git worktree remove -f "$tree" 2>/dev/null; rm -rf "$tree"; git worktree prune
    git worktree add -q --detach "$tree" "$head" || exit 2
  fi
  git -C "$tree" apply "$PWD/$patch" || { echo "runtime canary $name: does not apply to HEAD" >&2; exit 2; }
  if [ -n "$fresh" ]; then
    rm -rf "$base/runtime-$name.new" && cp -a "$base/runtime-clean" "$base/runtime-$name.new" &&
      mv "$base/runtime-$name.new" "$base/runtime-$name" || exit 2
  fi
  [ -f "$tree/crates/temper-scenarios/src/main.rs" ] && touch "$tree/crates/temper-scenarios/src/main.rs" || exit 2
  seed0 "$tree" "$base/runtime-$name"; planted=$?
  if [ "$wanted" = 1 ] && [ "$planted" = 1 ] && [[ "$said" == *"$want"* ]]; then
    echo "runtime canary $name: caught at run time: ${said#a_storm_holds_every_invariant seed 0: }"
  elif [ "$wanted" = 101 ] && [ "$planted" = 101 ] && [[ "$err" == *"$want"* ]]; then
    echo "runtime canary $name: panicked at run time: $want"
  else
    echo "runtime canary $name: MISSED, storm seed 0 exited $planted without \"$want\": ${said:-nothing said}"
    missed=1
  fi
done
if [ "$missed" = 0 ]; then
  echo "$head" >"$common/temper-v2/runtime-canary.caught"
  echo "canaries run: all caught at $head" >"$said_file"
else
  echo "canaries run: MISSED at $head" >"$said_file"
fi
exit $missed
