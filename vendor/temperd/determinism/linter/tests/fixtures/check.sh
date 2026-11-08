#!/usr/bin/env bash
set -euo pipefail

# These assertions inspect diagnostic text, including its severity prefix.
# CI forces color globally; ANSI escapes would split the strings matched below.
export CARGO_TERM_COLOR=never

repo=$(git rev-parse --show-toplevel)
cli="$repo/target/debug/cargo-determinism"
export DETERMINISM_DRIVER_PATH="$repo/determinism/linter/target/debug/determinism-linter-driver"
fixtures="$repo/determinism/linter/tests/fixtures"
scratch=$(mktemp -d)

# A real finding must fail the check, while a plain stable build still works.
if "$cli" determinism check --manifest-path "$fixtures/e2e/Cargo.toml" > "$scratch/check.txt" 2>&1; then
  echo "Expected the nondeterministic fixture to fail"
  exit 1
fi
cat "$scratch/check.txt"
grep -q 'call to nondeterministic' "$scratch/check.txt"
cargo +stable test --manifest-path "$fixtures/e2e/Cargo.toml"

for fixture in fix-integrity fix-preservation; do
  cp -R "$fixtures/$fixture" "$scratch/$fixture"
  manifest="$scratch/$fixture/Cargo.toml"
  sed -i.bak "s|TEMPER_SDK_PATH|$repo/sdk|g" "$manifest"
  cp -R "$scratch/$fixture/src" "$scratch/$fixture/before"
  cargo +stable test --manifest-path "$manifest"
  "$cli" determinism fix --allow-no-vcs --manifest-path "$manifest" > "$scratch/$fixture-fix.txt" 2>&1
  cat "$scratch/$fixture-fix.txt"
  if grep -q 'failed to automatically apply fixes' "$scratch/$fixture-fix.txt"; then
    echo "Automatic fixes failed to compile for $fixture"
    exit 1
  fi
  if diff -rq "$scratch/$fixture/before" "$scratch/$fixture/src"; then
    echo "No fixes applied to $fixture"
    exit 1
  fi
  cargo +stable test --manifest-path "$manifest"
done

diff -u "$scratch/fix-preservation/expected.rs" "$scratch/fix-preservation/src/main.rs"

# Check environment precedence and Cargo config merging with a dependency-free
# fixture. Target-specific flags override build.rustflags, so test them too.
for flags in plain encoded build-config target-config; do (
  unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS
  export CARGO_INCREMENTAL=0
  cp -R "$fixtures/cache-modes" "$scratch/cache-$flags"
  args=(--manifest-path "$scratch/cache-$flags/Cargo.toml" --target-dir "$scratch/cache-target-$flags")
  case "$flags" in
    plain) export RUSTFLAGS='--cfg=preserved_flag' ;;
    encoded)
      export RUSTFLAGS='--this-must-be-ignored'
      export CARGO_ENCODED_RUSTFLAGS=$'--cfg\x1fpreserved_flag'
      ;;
    build-config) args+=(--config 'build.rustflags=["--cfg=preserved_flag"]') ;;
    target-config) args+=(--config 'target."cfg(all())".rustflags=["--cfg=preserved_flag"]') ;;
  esac
  for mode in fix check fix; do
    log="$scratch/cache-$flags-$mode.txt"
    if [ "$mode" = fix ]; then
      "$cli" determinism fix --allow-no-vcs "${args[@]}" > "$log" 2>&1
      grep -q 'warning: call to nondeterministic' "$log"
    else
      if "$cli" determinism check "${args[@]}" > "$log" 2>&1; then
        echo "Check reused fix diagnostics with $flags"
        exit 1
      fi
      grep -q 'error: call to nondeterministic' "$log"
    fi
  done
); done

# A successful fix can leave manual findings. Reusing its target directory must
# not turn the strict check into a warning-only success, including on CI where
# incremental compilation is disabled. Switching back must restore fix mode.
manifest="$scratch/fix-preservation/Cargo.toml"
if CARGO_INCREMENTAL=0 "$cli" determinism check --manifest-path "$manifest" > "$scratch/strict.txt" 2>&1; then
  echo "Check reused fix-mode warnings"
  exit 1
fi
grep -q 'error: call to nondeterministic' "$scratch/strict.txt"
"$cli" determinism fix --allow-no-vcs --manifest-path "$manifest" > "$scratch/fix-again.txt" 2>&1
grep -q 'warning: call to nondeterministic' "$scratch/fix-again.txt"
if grep -q 'failed to automatically apply fixes' "$scratch/fix-again.txt"; then
  cat "$scratch/fix-again.txt"
  exit 1
fi
diff -u "$scratch/fix-preservation/expected.rs" "$scratch/fix-preservation/src/main.rs"
