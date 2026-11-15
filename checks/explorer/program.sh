# Sourced from the tree's root, with CARGO_TARGET_DIR set, by checks/48-explorer-search, checks/48-explorer-follow-ons
# and checks/82-proof-budget, before each builds this program from "$program". It is built from a copy, starting from
# its pinned lock file, so a crate of ours gaining a dependency neither stops it from building nor changes the tree.
# The three share one copy, in the build directory, as their builds share one cargo unit: cargo builds it again when a
# file its last build read is newer than that build. So a file of the copy is written again only when its content
# differs from the tree's, and then carries the time it was written, after any build that read the one before; a file
# the tree no longer has is removed. The copy, the build and the run hold one lock (descriptor 9, until the script
# ends), so no other run changes the copy or the program between them. A failing `find` stops it only under the
# caller's `set -o pipefail`, which each of the three sets.
program="$CARGO_TARGET_DIR/checks/explorer-program"
mkdir -p "$program" || exit 2
exec 9>"$program.lock" || exit 2
flock 9 || exit 2
(cd checks/explorer && find src -type d) | while IFS= read -r dir; do
    mkdir -p "$program/$dir" || exit 2
done || exit 2
(cd checks/explorer && find Cargo.lock src -type f) | while IFS= read -r file; do
    cmp -s "checks/explorer/$file" "$program/$file" || cp "checks/explorer/$file" "$program/$file" || exit 2
done || exit 2
(cd "$program" && find src -type f) | while IFS= read -r file; do
    [ -e "checks/explorer/$file" ] || rm "$program/$file" || exit 2
done || exit 2
sed "s|\.\./\.\./crates|$PWD/crates|" checks/explorer/Cargo.toml >"$program/Cargo.toml.new" || exit 2
if cmp -s "$program/Cargo.toml.new" "$program/Cargo.toml"; then
    rm "$program/Cargo.toml.new" || exit 2
else
    mv "$program/Cargo.toml.new" "$program/Cargo.toml" || exit 2
fi
