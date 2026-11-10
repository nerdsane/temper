#!/usr/bin/env bash
# Builds temper-module-compile as admission's lock pins it (S-VERIFY-07, Sesh's decision 118): one build of this tree's
# source, with the toolchain rust-toolchain.toml pins, gives one set of bytes on any machine, so its sha256 is a row of
# crates/temper-admission/src/tool_lock.rs and checks/49-module-compile-pinned holds the two to each other.
# usage: tools/module-compile/pinned.sh <a directory to build in>     prints the binary's path and its sha256
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
out="$(mkdir -p "$1" && cd "$1" && pwd)"
# Nothing of the caller's environment reaches the bytes, only the toolchain rust-toolchain.toml names, run by its own path.
# Cargo takes its compiler from RUSTC or the first rustc on PATH, rustup takes a toolchain from RUSTUP_TOOLCHAIN or the
# directory it runs in, and RUSTC_WORKSPACE_WRAPPER, CARGO_PROFILE_RELEASE_*, CC and CFLAGS each change what is built.
# 61-no-unrun-code runs every check with a RUSTC that adds coverage counters and links in a file named after its own
# temporary directory, so through it this build came to another sha256 on every run.
channel="$(sed -n 's/^channel *= *"\([^"]*\)".*/\1/p' "$root/rust-toolchain.toml")"
[ -n "$channel" ] || { echo "pinned.sh: rust-toolchain.toml names no channel" >&2; exit 2; }
rustc="$(rustup which --toolchain "$channel" rustc)"
cargo="$(rustup which --toolchain "$channel" cargo)"
cargo_home="$(cd "${CARGO_HOME:-$HOME/.cargo}" && pwd)"
# No path of this machine's reaches the bytes: the tree, the registry and the build directory are each named alike.
registry="$cargo_home/registry"
sep=$'\x1f'
flags="--remap-path-prefix=$root=/temper-v2${sep}--remap-path-prefix=$registry=/registry${sep}--remap-path-prefix=$out=/build"
flags="$flags${sep}-Ccodegen-units=1${sep}-Cstrip=symbols${sep}-Cdebuginfo=0"
# How many jobs build it changes no byte, with one codegen unit a crate, so the caller's share of the machine is kept.
kept=(HOME="$HOME" PATH="$(dirname "$rustc"):/usr/bin:/bin" CARGO_HOME="$cargo_home" RUSTUP_TOOLCHAIN="$channel")
[ -z "${RUSTUP_HOME:-}" ] || kept+=(RUSTUP_HOME="$RUSTUP_HOME")
[ -z "${CARGO_BUILD_JOBS:-}" ] || kept+=(CARGO_BUILD_JOBS="$CARGO_BUILD_JOBS")
cd "$root"
env -i "${kept[@]}" RUSTC="$rustc" CARGO_ENCODED_RUSTFLAGS="$flags" CARGO_TARGET_DIR="$out" CARGO_INCREMENTAL=0 \
    CFLAGS="-ffile-prefix-map=$registry=/registry -ffile-prefix-map=$out=/build" SOURCE_DATE_EPOCH=0 \
    "$cargo" build -q --locked --release --manifest-path "$root/tools/module-compile/Cargo.toml" --bin temper-module-compile
# Installed by the name the lock gives it.
cp "$out/release/temper-module-compile" "$out/module_compile"
binary="$out/module_compile"
echo "$binary $(sha256sum "$binary" | cut -d' ' -f1)"
