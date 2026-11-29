# Setting up a machine for admission and the checks

Admission and many checks run outside tools: solvers, proof checkers, Verus, Lean, Quint, a nightly Rust and a SeaweedFS image. Each is pinned. Admission's lock, `crates/temper-admission/src/tool_lock.rs`, refuses any build of a tool whose sha256 isn't the one it holds, and several checks pin their own. `tools/setup/setup.sh` installs each tool from its public source at the pinned version and holds it to those pins. It reads every pin from the files that hold it, so it keeps no second copy. The only hashes it holds itself are the sha256 of each archive it downloads.

## Run it

From a checkout, on x86-64 Linux:

```sh
tools/setup/setup.sh            # every step, then verify
. ~/opt/temper-v2-env.sh        # PATH and TEMPER_V2_SOLVERS, as the checks need them
cargo build --workspace --locked
cargo run -q --locked -p temper-v2 -- check --only 49-lean-checker
```

On a 4-core share of a 16-thread workspace, with the steps side by side, the whole install took about 9 minutes: Logos's build (with Lean's download) about 9 minutes, the Rust toolchains with module_compile and Carcara about 6, and the downloads of the solvers, Verus and Quint under half a minute each. On a busier workspace it took 33 minutes.

The steps can also run one at a time, or side by side in separate shells, so that no download or build waits on another: `rust`, `solvers`, `lean`, `logos` (after `lean`), `carcara`, `verus`, `quint`, `module-compile` (after `rust`), `seaweedfs`, then `verify`. `verify` downloads nothing. It prints one line for each tool and exits 0 when every tool matches its pin, 1 when one is installed but differs, and 2 when one is missing.

Everything goes under `~/opt`, where the checks look: `~/opt/solvers` (the folder `TEMPER_V2_SOLVERS` names), `~/opt/verus-0.2026.10.26/verus-x86-linux`, `~/opt/lean-4.34.0-linux`, `~/opt/quint` and `~/opt/bin`. The Rust toolchains go where rustup keeps them. Some checks name `~/opt` directly, so keep that location.

The machine needs these first: `curl`, `git`, `unzip`, `zstd`, `tar`, `python3`, `node` 18 or later with `npm`, `make`, `m4` and a C compiler (for Carcara's GMP), and Docker for the `44-serve-*` checks. The lock also pins the C compiler that drives the link, `cc`: the sha256 of Ubuntu 24.04's `gcc-13` (13.3.0). The script checks it but does not install it, since it comes from the operating system.

## What it installs, from where, and what holds it

| Tool | Version | Public source | Held to |
|---|---|---|---|
| Rust | 1.99.1, with clippy, rustfmt and the targets `rust-toolchain.toml` lists | rustup (`https://sh.rustup.rs`, then rustup's channel) | `rustc`, `cargo` and `rust-lld` rows of the lock |
| Nightly Rust | `nightly-2026-02-08`, with rustc-dev, llvm-tools, rust-src and clippy | rustup's channel | the channel and components in `vendor/temperd/determinism/linter/rust-toolchain.toml` |
| cvc5 | 1.4.2 | `cvc5-Linux-x86_64-static.zip`, cvc5's GitHub release | the `cvc5` row of the lock |
| Z3 | 4.15.4 | `bin/z3` of the `z3-solver` 4.15.4.0 wheel on PyPI (manylinux2014 x86-64) | the `z3` row of the lock |
| Ethos | 0.2.5 | `ethos-linux-x86_64.zip`, Ethos's GitHub release | the `ethos` row of the lock |
| cvc5's rule files | `proofs/eo/cpc` at tag `cvc5-1.4.2` (commit `282d5e0c8`) | cvc5's repository | with cvc5, Z3, Ethos and Logos, the folder pin in `checks/43-small-checker` |
| Logos | commit `b9e416177` | `github.com/cvc5/logos`, built with `lake build logos` on Lean 4.34.0 | the `logos` row of the lock |
| Carcara | commit `20bf49c5c` | `github.com/ufmg-smite/carcara`, built with the Rust its `rust-toolchain.toml` names | nothing: no file of this tree pins it, and no check runs it |
| Verus | 0.2026.10.26.d17fbd0 | `verus-0.2026.10.26.d17fbd0-x86-linux.zip`, Verus's GitHub release | the `verus`, `rust_verify` and `verus_z3` rows of the lock, and the version `checks/49-core-proofs` takes |
| Lean | 4.34.0 | `lean-4.34.0-linux.tar.zst`, Lean's GitHub release | `proofs/lean/*/lean-toolchain`, and the version each `checks/49-lean-*` takes |
| Quint | 0.33.0 | npm, from `tools/setup/quint/package-lock.json`, each package checked against its integrity hash | the 0.33 that `checks/49-quint-parser` takes |
| module_compile | this tree's | built by `tools/module-compile/pinned.sh` | the `module_compile` row of the lock, which `checks/49-module-compile-pinned` holds to this tree |
| SeaweedFS | 4.53 | Docker Hub, `chrislusf/seaweedfs` by digest | the digest the `44-serve-*` checks pull |

The five `checks/49-lean-*` take Lean 4.34.0 from `~/opt/lean-4.34.0-linux/bin`, or else the `lean` on `PATH`, and stop with exit 2 when it is another version.

On 14 November 2026 the script ran in a new, empty home on a workspace (Ubuntu 24.04, x86-64). Every tool came out at its pinned bytes: each row of the lock it installs, the solver folder pin of `checks/43-small-checker`, Verus's version, Lean's, Quint's and the image digest. Logos, built from its source, matched the lock's sha256 too.

## Tools with no public build at the pinned bytes

- **Carcara.** Nothing in this tree pins it, and no check runs it. The script builds `github.com/ufmg-smite/carcara` at `20bf49c5c` as published and prints its sha256. The copy on the build's workspaces (sha256 `b559853f1d3471500217b6a38c02769ee221a134b7d38b8233e60c06ac898c78`) was built on the build's laptop from the same commit, with one line added to its `Cargo.toml` so that it links the system's GMP. It also holds that build's file paths, so no public build has its bytes.
- **TLC**, for `checks/85-quint-models-on-tlc`, which takes the TLC whose first line is `TLC2 Version 2026.10.26.231022 (rev: fad899c)`. That build was the `v1.8.0` pre-release asset of `tla2tools.jar` on the TLA+ GitHub releases in late October. That asset is replaced with each new build (on 14 November it was a build of 6 November, 4,510,215 bytes), and the Maven snapshot repository keeps only the newest. So the script does not install TLC. The jar the workspaces run (sha256 `78f7e2c6bf9a8b65eda665a23e94431255587e0b43a834a4e2af1723562d9b4a`, 4,503,382 bytes) was downloaded to the build's laptop on 27 October, into `~/.local/opt/tlaplus-1.8.0`, and copied from there. The check runs it as `~/opt/tlaplus-1.8.0/tla2tools.jar` through a `tlc` script on `PATH`, on Java 21. No public source has the pinned TLC2 2026.10.26 (rev `fad899c`) now, and the jar is kept off GitHub, on main and on the `records` branch alike (decision 218 (e)): a new machine copies it from the laptop or a workspace and checks the sha256 above.

## Not installed here

- **SPEC.md** is not a tool, but `checks/43-small-checker`, `checks/49-core-proofs` and `checks/50-ledger` read it at the path `TEMPER_V2_SPEC` names. The one canonical copy is at the repo's root (decision 225); they read it only when `TEMPER_V2_SPEC` names it.
- **Docker, Node, Java and the C compiler** come from the operating system.
