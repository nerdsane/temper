#!/usr/bin/env bash
# Installs the tools admission and the checks run, each from its public source at the version this tree pins, and
# holds each to the pins: the sha256 rows of crates/temper-admission/src/tool_lock.rs, the solver folder's pin in
# checks/43-small-checker, the Verus version checks/49-core-proofs takes, Lean's lean-toolchain, Quint's lock beside
# this script, the toolchains rust-toolchain.toml and the determinism linter name, and the SeaweedFS digest of
# checks/44-serve-runs. It reads every pin from those files, so it holds no second copy of one; it holds only the
# sha256 of each archive it downloads. docs/SETUP.md says what each step installs and from where.
#
# usage: tools/setup/setup.sh [step ...]      no step runs them all, in this order:
#   rust            rustup, the toolchain rust-toolchain.toml pins, and the determinism linter's nightly
#   solvers         cvc5, Z3, Ethos and cvc5's rule files (cpc/) in ~/opt/solvers
#   lean            Lean, at the version proofs/lean/*/lean-toolchain pins, in ~/opt
#   logos           Logos, built from its source with that Lean, in ~/opt/solvers
#   carcara         Carcara, built from its source, in ~/opt/solvers
#   verus           Verus, at the version checks/49-core-proofs takes, in ~/opt
#   quint           Quint, from the lock beside this script, in ~/opt/quint, linked from ~/opt/bin
#   module-compile  module_compile, built from this tree by tools/module-compile/pinned.sh, in ~/opt/solvers
#   seaweedfs       the SeaweedFS image the 44-serve-* checks run, by its digest
#   verify          downloads nothing: compares what is installed with every pin, one line a tool
# Each step can run alone, so a long download or build need not wait on the others. Everything goes under ~/opt,
# where the checks look, and ~/opt/temper-v2-env.sh holds the PATH and TEMPER_V2_SOLVERS they need.
# Exit 0 when every tool it verified matches its pin, 1 when one is installed but differs from its pin, 2 when a step
# could not run (a missing prerequisite or a failed download), saying which.
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
here="$root/tools/setup"
opt="$HOME/opt"
solvers="$opt/solvers"
cargo_bin="${CARGO_HOME:-$HOME/.cargo}/bin"
export PATH="$cargo_bin:$opt/bin:$PATH"

# Where each archive and source comes from, and the sha256 of each archive. A binary inside one is held to its own pin.
cvc5_url=https://github.com/cvc5/cvc5/releases/download/cvc5-1.4.2/cvc5-Linux-x86_64-static.zip
cvc5_zip=7eb18f8c814c36a46c5a7d003983e9cfbc4b0a9828d6dd596239291bd4cc61d8
cvc5_repo=https://github.com/cvc5/cvc5
cvc5_tag=cvc5-1.4.2
cvc5_commit=282d5e0c84baf49c780704c532f87ba66d8b513d
z3_url=https://files.pythonhosted.org/packages/21/c9/bb51a96af0091324c81b803f16c49f719f9f6ea0b0bb52200f5c97ec4892/z3_solver-4.15.4.0-py3-none-manylinux_2_17_x86_64.manylinux2014_x86_64.whl
z3_wheel=7e103a6f203f505b8b8b8e5c931cc407c95b61556512d4921c1ddc0b3f41b08e
ethos_url=https://github.com/cvc5/ethos/releases/download/ethos-0.2.5/ethos-linux-x86_64.zip
ethos_zip=5d9c41e53d97d918ccd682b0012032ba26994d964309328cddb4a20df116e296
lean_url=https://github.com/leanprover/lean4/releases/download/v4.34.0/lean-4.34.0-linux.tar.zst
lean_archive=caaa98356098c85dc0fcbbd28e1ec66f39eb6551829972b752ff20e1286b646b
logos_repo=https://github.com/cvc5/logos
logos_commit=b9e4161770759dc0e04e1b62c359e414ba21db3e
carcara_repo=https://github.com/ufmg-smite/carcara
carcara_commit=20bf49c5ce31089ac83118574c888669355aaae1
verus_url=https://github.com/verus-lang/verus/releases/download/release/0.2026.10.26.d17fbd0/verus-0.2026.10.26.d17fbd0-x86-linux.zip
verus_zip=361674d05f0c1b2c9c3f4d5bc56a8fb2ab9241ed0cceca27780668c292bb4940

say() { printf 'setup: %s\n' "$*"; }
cannot() {
    printf 'setup: %s\n' "$*" >&2
    exit 2
}
needs() {
    local tool
    for tool in "$@"; do
        command -v "$tool" >/dev/null || cannot "this step needs $tool on PATH, and there is none"
    done
}
sha_of() { sha256sum "$1" | cut -d' ' -f1; }

# The lock's rows, one a line: name, version, sha256 and the file it is beside Verus as (its name, for the others).
lock_rows() {
    python3 -I - "$root/crates/temper-admission/src/tool_lock.rs" <<'EOF'
import re, sys
text = open(sys.argv[1]).read()
start = text.index("pub const LOCK")
rows = text[start:text.index("];", start)]
for row in re.findall(r'\(\s*("[^"]*"(?:\s*,\s*"[^"]*")*)\s*,?\s*\)', rows):
    words = re.findall(r'"([^"]*)"', row)
    if len(words) == 4:
        name, file, version, sha256 = words
    elif len(words) == 3:
        (name, version, sha256), file = words, words[0]
    else:
        continue
    if re.fullmatch(r"[0-9a-f]{64}", sha256):
        print(name, version, sha256, file)
EOF
}
pin() { lock_rows | awk -v name="$1" -v field="$2" '$1 == name {print $field}'; }

# Downloads a file and keeps it only when its sha256 is the one given.
fetch() {
    local url=$1 want=$2 to=$3
    say "downloading $url"
    curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -o "$to.part" "$url" || cannot "the download of $url failed"
    local got
    got="$(sha_of "$to.part")"
    if [ "$got" != "$want" ]; then
        rm -f "$to.part"
        cannot "$url came as sha256 $got, and this script takes only $want"
    fi
    mv "$to.part" "$to"
}

# One commit of a public repository, by its full hash, which git checks as it fetches.
fetch_commit() {
    local repo=$1 commit=$2 to=$3
    say "fetching $repo at $commit"
    git -c init.defaultBranch=main init -q "$to"
    git -C "$to" fetch -q --depth 1 "$repo" "$commit" || cannot "$repo has no commit $commit to fetch"
    git -C "$to" checkout -q FETCH_HEAD
}

# Downloads and builds go in a folder of their own beside the tools, on the same disk, and are removed at the end.
mkdir -p "$opt"
scratch="$(mktemp -d "$opt/.setup.XXXXXX")"
trap 'rm -rf "$scratch"' EXIT

toolchain_field() { sed -n "s/^$2 *= *//p" "$1" | head -1; }
words_of() { tr -d '[]",' <<<"$1"; }
stable_channel() { toolchain_field "$root/rust-toolchain.toml" channel | tr -d '"'; }
linter_toolchain="$root/vendor/temperd/determinism/linter/rust-toolchain.toml"
nightly_channel() { toolchain_field "$linter_toolchain" channel | tr -d '"'; }
lean_version() { sed 's/.*:v//' "$root/proofs/lean/translation/lean-toolchain"; }
lean_dir() { echo "$opt/lean-$(lean_version)-linux"; }
verus_dir() { echo "$opt/verus-$(pin verus 2)/verus-x86-linux"; }
verus_said() { sed -n 's/.*"Version: \([^"]*\)".*/\1/p' "$root/checks/49-core-proofs" | head -1; }
seaweedfs_image() { sed -n 's/^image=\(.*@sha256:[0-9a-f]\{64\}\)$/\1/p' "$root/checks/44-serve-runs" | head -1; }

step_rust() {
    needs curl
    if ! command -v rustup >/dev/null; then
        say "installing rustup from https://sh.rustup.rs, with no toolchain of its own"
        curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs |
            sh -s -- -y --no-modify-path --profile minimal --default-toolchain none >/dev/null ||
            cannot "rustup did not install"
    fi
    local channel components targets args=() word
    channel="$(stable_channel)"
    components="$(words_of "$(toolchain_field "$root/rust-toolchain.toml" components)")"
    targets="$(words_of "$(toolchain_field "$root/rust-toolchain.toml" targets)")"
    for word in $components; do args+=(-c "$word"); done
    for word in $targets; do args+=(-t "$word"); done
    say "installing Rust $channel with $components and the targets $targets"
    rustup toolchain install "$channel" --profile minimal "${args[@]}" >/dev/null || cannot "Rust $channel did not install"
    args=()
    for word in $(words_of "$(toolchain_field "$linter_toolchain" components)"); do args+=(-c "$word"); done
    say "installing $(nightly_channel) with $(words_of "$(toolchain_field "$linter_toolchain" components)") for the determinism linter"
    rustup toolchain install "$(nightly_channel)" --profile minimal "${args[@]}" >/dev/null ||
        cannot "$(nightly_channel) did not install"
}

step_solvers() {
    needs curl unzip git python3
    mkdir -p "$solvers"
    fetch "$cvc5_url" "$cvc5_zip" "$scratch/cvc5.zip"
    unzip -p "$scratch/cvc5.zip" cvc5-Linux-x86_64-static/bin/cvc5 >"$solvers/cvc5.new" || cannot "the cvc5 archive holds no bin/cvc5"
    fetch "$z3_url" "$z3_wheel" "$scratch/z3.whl"
    unzip -p "$scratch/z3.whl" z3_solver-4.15.4.0.data/data/bin/z3 >"$solvers/z3.new" || cannot "the Z3 wheel holds no bin/z3"
    fetch "$ethos_url" "$ethos_zip" "$scratch/ethos.zip"
    unzip -p "$scratch/ethos.zip" ethos >"$solvers/ethos.new" || cannot "the Ethos archive holds no ethos"
    local tool
    for tool in cvc5 z3 ethos; do
        chmod 755 "$solvers/$tool.new"
        mv "$solvers/$tool.new" "$solvers/$tool"
    done
    # The calculus Ethos and Logos check cvc5's proofs in, from cvc5's own source at the release's tag.
    say "fetching cvc5's rule files, proofs/eo/cpc, at $cvc5_tag"
    git clone -q --depth 1 --filter=blob:none --sparse --branch "$cvc5_tag" "$cvc5_repo" "$scratch/cvc5" ||
        cannot "$cvc5_repo did not clone"
    git -C "$scratch/cvc5" sparse-checkout set proofs/eo/cpc
    [ "$(git -C "$scratch/cvc5" rev-parse HEAD)" = "$cvc5_commit" ] ||
        cannot "$cvc5_tag is not commit $cvc5_commit, which these rule files were taken from"
    rm -rf "$solvers/cpc"
    cp -R "$scratch/cvc5/proofs/eo/cpc" "$solvers/cpc"
}

step_lean() {
    needs curl zstd tar
    mkdir -p "$opt"
    local version
    version="$(lean_version)"
    [ "$lean_url" = "https://github.com/leanprover/lean4/releases/download/v$version/lean-$version-linux.tar.zst" ] ||
        cannot "lean-toolchain pins $version, and this script downloads $lean_url"
    fetch "$lean_url" "$lean_archive" "$scratch/lean.tar.zst"
    rm -rf "$(lean_dir)"
    zstd -q -dc "$scratch/lean.tar.zst" | tar -x -C "$opt" || cannot "the Lean archive did not unpack"
}

step_logos() {
    needs git
    [ -x "$(lean_dir)/bin/lake" ] || cannot "Logos is built with Lean $(lean_version): run the lean step first"
    fetch_commit "$logos_repo" "$logos_commit" "$scratch/logos"
    [ "$(sed 's/.*:v//' "$scratch/logos/lean-toolchain")" = "$(lean_version)" ] ||
        cannot "Logos at $logos_commit pins another Lean than $(lean_version)"
    say "building Logos with Lean $(lean_version) (a few minutes)"
    (cd "$scratch/logos" && PATH="$(lean_dir)/bin:$PATH" lake build logos >"$scratch/logos.log" 2>&1) ||
        { tail -20 "$scratch/logos.log" >&2; cannot "Logos did not build"; }
    mkdir -p "$solvers"
    install -m 755 "$scratch/logos/.lake/build/bin/logos" "$solvers/logos"
}

step_carcara() {
    # Carcara's GMP is built from source by its gmp-mpfr-sys, which needs make, m4 and a C compiler.
    needs git rustup make m4 cc
    fetch_commit "$carcara_repo" "$carcara_commit" "$scratch/carcara"
    local channel
    channel="$(toolchain_field "$scratch/carcara/rust-toolchain.toml" channel | tr -d '"')"
    say "building Carcara with Rust $channel, as its rust-toolchain.toml pins (a few minutes, GMP included)"
    rustup toolchain install "$channel" --profile minimal >/dev/null || cannot "Rust $channel did not install"
    (cd "$scratch/carcara" && RUSTUP_TOOLCHAIN="$channel" cargo build -q --release --locked --bin carcara \
        >"$scratch/carcara.log" 2>&1) || { tail -20 "$scratch/carcara.log" >&2; cannot "Carcara did not build"; }
    mkdir -p "$solvers"
    install -m 755 "$scratch/carcara/target/release/carcara" "$solvers/carcara"
}

step_verus() {
    needs curl unzip
    local dir
    dir="$(verus_dir)"
    case "$verus_url" in
        */release/"$(verus_said)"/*) ;;
        *) cannot "checks/49-core-proofs takes Verus $(verus_said), and this script downloads $verus_url" ;;
    esac
    fetch "$verus_url" "$verus_zip" "$scratch/verus.zip"
    say "unpacking Verus into $dir"
    unzip -q "$scratch/verus.zip" -d "$scratch/verus" || cannot "the Verus archive did not unpack"
    [ -x "$scratch/verus/verus-x86-linux/verus" ] || cannot "the Verus archive holds no verus-x86-linux/verus"
    rm -rf "$dir"
    mkdir -p "$(dirname "$dir")"
    mv "$scratch/verus/verus-x86-linux" "$dir"
}

step_quint() {
    needs node npm
    mkdir -p "$opt/quint" "$opt/bin"
    cp "$here/quint/package.json" "$here/quint/package-lock.json" "$opt/quint/"
    say "installing Quint from tools/setup/quint/package-lock.json, each package checked against its integrity hash"
    npm ci --silent --no-audit --no-fund --prefix "$opt/quint" >/dev/null || cannot "Quint did not install"
    ln -sf "$opt/quint/node_modules/.bin/quint" "$opt/bin/quint"
}

step_module_compile() {
    needs rustup
    mkdir -p "$solvers"
    say "building module_compile from this tree with tools/module-compile/pinned.sh"
    local said
    said="$("$root/tools/module-compile/pinned.sh" "$scratch/module-compile")" || cannot "module_compile did not build"
    install -m 755 "${said%% *}" "$solvers/module_compile"
}

step_seaweedfs() {
    needs docker
    local image
    image="$(seaweedfs_image)"
    [ -n "$image" ] || cannot "checks/44-serve-runs names no image by its digest"
    say "pulling $image"
    docker pull -q "$image" >/dev/null || cannot "docker did not pull $image"
}

# ---- verify: every pin against what is installed ----
mismatches=0
missing=0
line() { printf '%-8s %-15s %s\n' "$1" "$2" "$3"; }
same() { # name, file, sha256 it must have
    if [ ! -f "$2" ]; then
        line missing "$1" "no file at $2"
        missing=$((missing + 1))
    elif [ "$(sha_of "$2")" = "$3" ]; then
        line ok "$1" "sha256 $3 at $2"
    else
        line DIFFERS "$1" "sha256 $(sha_of "$2") at $2, and the pin is $3"
        mismatches=$((mismatches + 1))
    fi
}
said_as() { # name, what it must say, the command
    local name=$1 want=$2 said
    shift 2
    if ! said="$("$@" 2>&1)"; then
        line missing "$name" "$* did not run"
        missing=$((missing + 1))
    elif [[ $said == *"$want"* ]]; then
        line ok "$name" "says $want"
    else
        line DIFFERS "$name" "says $(head -1 <<<"$said"), not $want"
        mismatches=$((mismatches + 1))
    fi
}

step_verify() {
    needs python3 sha256sum
    local channel nightly name file version want rustc sysroot host cc image held short=0
    channel="$(stable_channel)"
    nightly="$(nightly_channel)"
    if command -v rustup >/dev/null && rustc="$(cd "$root" && rustup which --toolchain "$channel" rustc 2>/dev/null)"; then
        said_as rustc "rustc $(pin rustc 2) " "$rustc" --version
        same rustc "$rustc" "$(pin rustc 3)"
        same cargo "$(dirname "$rustc")/cargo" "$(pin cargo 3)"
        sysroot="$("$rustc" --print sysroot)"
        host="$("$rustc" -vV | sed -n 's/^host: //p')"
        same rust-lld "$sysroot/lib/rustlib/$host/bin/rust-lld" "$(pin rust-lld 3)"
    else
        line missing rustc "no Rust $channel: run the rust step"
        missing=$((missing + 1))
    fi
    if command -v rustup >/dev/null && rustup which --toolchain "$nightly" rustc >/dev/null 2>&1; then
        held="$(rustup component list --installed --toolchain "$nightly" | sed 's/-x86_64-unknown-linux-gnu$//' | tr '\n' ' ')"
        for name in $(words_of "$(toolchain_field "$linter_toolchain" components)"); do
            case " $held " in
                *" $name "* | *" $name-preview "*) ;;
                *) short=$((short + 1)) && line missing "$nightly" "has no $name" ;;
            esac
        done
        missing=$((missing + short))
        [ "$short" -gt 0 ] || line ok "$nightly" "with $held"
    else
        line missing "$nightly" "not installed: run the rust step"
        missing=$((missing + 1))
    fi
    # The C compiler that drives the link comes from the machine, not from here: the lock pins Ubuntu 24.04's gcc-13.
    if cc="$(command -v cc)"; then
        same cc "$(readlink -f "$cc")" "$(pin cc 3)"
    else
        line missing cc "no cc on PATH"
        missing=$((missing + 1))
    fi
    for name in cvc5 z3 ethos logos module_compile; do
        same "$name" "$solvers/$name" "$(pin "$name" 3)"
    done
    # checks/43-small-checker pins the judges and the calculus as one: their sha256 lines, hashed.
    want="$(sed -n 's/^tools_pin=\([0-9a-f]\{64\}\)$/\1/p' "$root/checks/43-small-checker")"
    if held="$(cd "$solvers" 2>/dev/null && { sha256sum cvc5 z3 ethos logos; find -L cpc -type f | LC_ALL=C sort | xargs sha256sum; } | sha256sum | cut -d' ' -f1)"; then
        if [ "$held" = "$want" ]; then
            line ok solver-folder "cvc5, z3, ethos, logos and cpc/ hash to $want, as checks/43-small-checker pins"
        else
            line DIFFERS solver-folder "cvc5, z3, ethos, logos and cpc/ hash to $held, and checks/43-small-checker pins $want"
            mismatches=$((mismatches + 1))
        fi
    else
        line missing solver-folder "$solvers is not complete: run the solvers and logos steps"
        missing=$((missing + 1))
    fi
    if [ -f "$solvers/carcara" ]; then
        line built carcara "sha256 $(sha_of "$solvers/carcara"): no file of this tree pins Carcara, and no check runs it"
    else
        line missing carcara "not built: run the carcara step"
        missing=$((missing + 1))
    fi
    while read -r name version want file; do
        [ "${file:-}" != "" ] || continue
        case "$name" in verus | rust_verify | verus_z3) same "$name" "$(verus_dir)/$file" "$want" ;; esac
    done < <(lock_rows)
    if [ -x "$(verus_dir)/verus" ]; then
        said_as verus "Version: $(verus_said)" "$(verus_dir)/verus" --version
    fi
    said_as lean "version $(lean_version)," "$(lean_dir)/bin/lean" --version
    if [ -x "$opt/bin/quint" ] && command -v node >/dev/null; then
        version="$(node -p "require('$opt/quint/node_modules/@informalsystems/quint/package.json').version")"
        want="$(python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))["packages"]["node_modules/@informalsystems/quint"]["version"])' "$here/quint/package-lock.json")"
        if [ "$version" = "$want" ]; then line ok quint "$version, as tools/setup/quint/package-lock.json pins"; else
            line DIFFERS quint "$version, and tools/setup/quint/package-lock.json pins $want"
            mismatches=$((mismatches + 1))
        fi
    else
        line missing quint "no ~/opt/bin/quint, or no node: run the quint step"
        missing=$((missing + 1))
    fi
    image="$(seaweedfs_image)"
    if command -v docker >/dev/null && docker image inspect --format '{{range .RepoDigests}}{{println .}}{{end}}' "$image" 2>/dev/null |
        grep -q "@${image##*@}$"; then
        line ok seaweedfs "${image##*/}"
    else
        line missing seaweedfs "no image ${image##*/} in docker: run the seaweedfs step"
        missing=$((missing + 1))
    fi
    say "$mismatches differ from their pins, $missing missing"
    if [ "$mismatches" -gt 0 ]; then status=1; elif [ "$missing" -gt 0 ]; then status=2; fi
}

# What a shell needs before it runs the checks: source it.
write_env() {
    cat >"$scratch/env.sh" <<EOF
# Written by tools/setup/setup.sh: the search path and the solver folder the checks read.
export PATH="$cargo_bin:$opt/bin:$(verus_dir):\$PATH"
export TEMPER_V2_SOLVERS="$solvers"
EOF
    mv "$scratch/env.sh" "$opt/temper-v2-env.sh"
    say "wrote $opt/temper-v2-env.sh: source it before running the checks"
}

status=0
steps=("$@")
[ "${#steps[@]}" -gt 0 ] || steps=(rust solvers lean logos carcara verus quint module-compile seaweedfs verify)
for step in "${steps[@]}"; do
    case "$step" in
        rust | solvers | lean | logos | carcara | verus | quint | seaweedfs | verify) "step_$step" ;;
        module-compile) step_module_compile ;;
        *) cannot "no step $step (usage: tools/setup/setup.sh [rust solvers lean logos carcara verus quint module-compile seaweedfs verify])" ;;
    esac
done
write_env
exit "$status"
