#!/usr/bin/env bash
# Builds the seed program, temper-seeds, which admission runs as one of its tools (S-VERIFY-10), so that one build of
# this tree's source, with the toolchain rust-toolchain.toml pins, gives one set of bytes on any machine and from any
# tree's path, as tools/module-compile/pinned.sh builds the module compiler. Admission writes the seed program's sha256
# in every verdict it journals (its tool line, and the policy sheet's row of it), so a seed program built with this
# machine's paths in its bytes made two operators' records of one bundle differ (DST-FINDINGS 186). Its lock row pins
# it by the release's stamp, not by a sha256 (crates/temper-admission/src/tool_lock.rs), so this changes no lock.
# usage: tools/seeds/pinned.sh <a directory to build in>     prints the binary's path and its sha256; admission finds it
# by its name, temper-seeds, on the search path, so put the binary's directory first there.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
out="$(mkdir -p "$1" && cd "$1" && pwd)"
# Nothing of the caller's environment reaches the bytes, only the toolchain rust-toolchain.toml names, run by its own
# path, as tools/module-compile/pinned.sh says why.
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
# It is a testing tool, so its debug assertions stay on in its release build (the lead, 11 November): admission's seed
# runs check more for it. Production's nodes keep their own release build, which has them off.
flags="$flags${sep}-Cdebug-assertions=on"
kept=(HOME="$HOME" PATH="$(dirname "$rustc"):/usr/bin:/bin" CARGO_HOME="$cargo_home" RUSTUP_TOOLCHAIN="$channel")
[ -z "${RUSTUP_HOME:-}" ] || kept+=(RUSTUP_HOME="$RUSTUP_HOME")
[ -z "${CARGO_BUILD_JOBS:-}" ] || kept+=(CARGO_BUILD_JOBS="$CARGO_BUILD_JOBS")
cd "$root"
env -i "${kept[@]}" RUSTC="$rustc" CARGO_ENCODED_RUSTFLAGS="$flags" CARGO_TARGET_DIR="$out" CARGO_INCREMENTAL=0 \
    CFLAGS="-ffile-prefix-map=$registry=/registry -ffile-prefix-map=$out=/build" SOURCE_DATE_EPOCH=0 \
    "$cargo" build -q --locked --release -p temper-sim --bin temper-seeds
binary="$out/release/temper-seeds"
echo "$binary $(sha256sum "$binary" | cut -d' ' -f1)"
