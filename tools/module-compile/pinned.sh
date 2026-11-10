#!/usr/bin/env bash
# Builds temper-module-compile as admission's lock pins it (S-VERIFY-07, Sesh's decision 118): one build of this tree's
# source, with the toolchain rust-toolchain.toml pins, gives one set of bytes on any machine, so its sha256 is a row of
# crates/temper-admission/src/tool_lock.rs and checks/49-module-compile-pinned holds the two to each other.
# usage: tools/module-compile/pinned.sh <a directory to build in>     prints the binary's path and its sha256
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
out="$(mkdir -p "$1" && cd "$1" && pwd)"
# No path of this machine's reaches the bytes: the tree, the registry and the build directory are each named alike.
registry="$(cd "${CARGO_HOME:-$HOME/.cargo}" && pwd)/registry"
sep=$'\x1f'
flags="--remap-path-prefix=$root=/temper-v2${sep}--remap-path-prefix=$registry=/registry${sep}--remap-path-prefix=$out=/build"
flags="$flags${sep}-Ccodegen-units=1${sep}-Cstrip=symbols${sep}-Cdebuginfo=0"
env -u RUSTC_WRAPPER -u RUSTFLAGS CARGO_ENCODED_RUSTFLAGS="$flags" CARGO_TARGET_DIR="$out" CARGO_INCREMENTAL=0 \
    CFLAGS="-ffile-prefix-map=$registry=/registry -ffile-prefix-map=$out=/build" SOURCE_DATE_EPOCH=0 \
    cargo build -q --locked --release --manifest-path "$root/tools/module-compile/Cargo.toml" --bin temper-module-compile
# Installed by the name the lock gives it.
cp "$out/release/temper-module-compile" "$out/module_compile"
binary="$out/module_compile"
echo "$binary $(sha256sum "$binary" | cut -d' ' -f1)"
