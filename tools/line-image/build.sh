#!/usr/bin/env bash
# Registers the line's toolchain image (Dockerfile beside this) on Tensorlake, named by the content hash of what it is
# built from, and prints that name. Tensorlake replaces an image rebuilt under a name it already holds, with no way
# back by name, so the name is temper-v2-tools-<first 16 hex of the hash>: other content, another name. A name is built
# once and never again: the Dockerfile's apt packages are not pinned, so a second build from the same content could
# hold other bytes under the same name. When Tensorlake already holds the name, this prints it and builds nothing.
#
# usage: tools/line-image/build.sh [--print]     --print only prints the name; needs tl 0.5.154 or later and the key
# The hash is sha256 over `sha256sum` of each file in the context, in path order: the Dockerfile and the pin files
# tools/setup/setup.sh reads (FILES below). Nothing is built on the machine that runs this; Tensorlake builds it.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
FILES=(
    rust-toolchain.toml
    vendor/temperd/determinism/linter/rust-toolchain.toml
    crates/temper-admission/src/tool_lock.rs
    proofs/lean/translation/lean-toolchain
    checks/43-small-checker
    checks/44-serve-runs
    checks/49-core-proofs
    tools/setup/setup.sh
    tools/setup/quint/package.json
    tools/setup/quint/package-lock.json
)
ctx="$(mktemp -d)"
trap 'rm -rf "$ctx"' EXIT
cp "$root/tools/line-image/Dockerfile" "$ctx/Dockerfile"
for f in "${FILES[@]}"; do
    mkdir -p "$ctx/tree/$(dirname "$f")"
    cp "$root/$f" "$ctx/tree/$f"
done
hash="$(cd "$ctx" && find . -type f | LC_ALL=C sort | xargs shasum -a 256 | shasum -a 256 | cut -c1-64)"
name="temper-v2-tools-${hash:0:16}"
if [ "${1:-}" = "--print" ]; then
    echo "$name $hash"
    exit 0
fi
tl="${TL:-tl}"
if "$tl" sbx image ls | grep -qF " $name "; then
    echo "image $name is already registered; it is never rebuilt" >&2
    echo "$name $hash"
    exit 0
fi
echo "image $name (content sha256 $hash)"
"$tl" sbx image create "$ctx/Dockerfile" --registered-name "$name" --cas --disk_mb 40960 \
    --cpus 8 --memory 16384 --builder_disk_mb 40960
echo "$name $hash"
