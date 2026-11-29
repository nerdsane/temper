# Temper v2

A state-machine kernel built to be verified, rewritten from Temper v1's lessons. An app is one Quint file, plus any Rust modules it names. Admission parses it with v2's own parser, lowers it to an IR that holds the transition table, proves its rules (cvc5's proofs, judged by a small checker), checks that every move can happen, runs it on fixed seeds under faults, and refuses what it can't cover. A node (`temper-serve`) serves admitted apps over HTTP, each record a temperd actor with a hash-chained log, and Cedar decides every move. A deterministic simulator runs the same production code under faults drawn from one seed.

It is unfinished, and the docs say which parts are not built. The repo is private, shared with the Temper v1 team and with UniKon, whose apps it aims to run.

## Where things stand

- `docs/WHAT-IS-BUILT.md`: what works today and what doesn't, section by section, each claim with the run behind it (the check, the commit, the machine). Start here.
- `docs/NOT-WIRED.md`: what main holds that no production path calls yet.
- `docs/VERIFICATION.md`: how a promise counts as met, and what each layer of checking answers. `docs/MODELS.md`: what each model and proof states and leaves out. `docs/TRUSTED-BASE.md`: what a proven verdict believes without proof.
- `docs/DST-CLAIMS.md`: what the simulation suite holds of each promise routed to it, and what it doesn't yet. `docs/DST-FINDINGS.md`: the bugs found, by what, open or fixed. `scenarios/suite/RED.md`: the suite's failing seeds on main, with each failure's line.
- `docs/FIRST-RUN.md`: the first run of an app on a node, step by step, as it ran. `docs/ARCHITECTURE.md`: the crates and how they fit.
- What v2 promises is `SPEC.md`, at the repo's root. `DECISIONS.md` beside it is the numbered list of decisions the docs cite, each with Sesh's words or the lead's reading of them. They are the one canonical copy (Rita, 29 Nov 2026, on decision 218 (a)): a change is made and landed here, and the build records' copies (`temper-v2-records`) are read-only history. The checks and `tools/temper-v2` still read SPEC.md at the path `TEMPER_V2_SPEC` names, with no fallback to this file when it is unset (`TEMPER_V2_SPEC=$PWD/SPEC.md` points them at it), and a push's approvals are read from the DECISIONS.md that `TEMPER_V2_DECISIONS` names, never from the tree being pushed.
- The rest of the build records, the `run/...` paths the docs cite and the corpus with the UniKon ports among them, are on the branch `records`, which shares no history with main. Its `RECORDS.md` says what it holds, what it leaves out and why. GitHub holds these two branches, so a `work/...` branch a doc names is not on this remote; the bundles in `branch-archive/` on `records` hold the ones removed on 14 November.

## Build

The toolchain is pinned by `rust-toolchain.toml` (Rust 1.99.1, with clippy, rustfmt and the targets it lists), so `rustup` fetches it.

```sh
cargo build --workspace --locked
cargo fmt --all --check
cargo clippy --workspace --locked -- -D warnings
```

The script run before a landing runs all three on a workspace (it passed at `2f0d43b65`, before `422462e97` landed), and the background checks' `checks/10-build` passes at `a1a013eeb` on ws-1.

## Run the checks

Every check is a script in `checks/` that the repo's own tool runs:

```sh
cargo run -q --locked -p temper-v2 -- check --only 49-ir-vocabulary
```

`check --only <name>` runs one check, the way the script run before each landing does. Many checks need more than cargo. A check exits 1 on a finding and 2 when it could not run, saying why (`checks/44-serve-runs` without its bucket's image, for one). The machines that run all of them (the background checks' ws-1 and ws-6) have:
- Docker, with the SeaweedFS image `checks/44-serve-runs` pins by digest, for the checks that run a node on a bucket;
- cvc5 and Z3, and Ethos, Logos and Carcara with cvc5's rule files, under the folder `TEMPER_V2_SOLVERS` names (`checks/43-small-checker`);
- Verus, at the version `checks/49-core-proofs` pins, for the core and module proofs;
- Lean 4.34.0, for `proofs/lean`;
- Quint 0.33.0 on the `PATH`, for `checks/49-quint-parser` and the walks;
- the nightly toolchain `nightly-2026-02-08` with rustc-dev, llvm-tools and rust-src, for the checks that read the compiler's own view of the code.

`tools/setup/setup.sh` installs these on another machine, each from its public source at the pinned version, and checks each against its pins. `docs/SETUP.md` says where each comes from, and which tools it can't install at the pinned bytes.

## Run an app on a node

`tools/first-run/run.sh` builds nothing itself: from a checkout with `temper-serve`, `temper-admission` and `temper-seeds` built, and given a bucket's endpoint and keys, it admits `docs/first-run/spec.qnt`, starts a node on that bucket, makes the credentials for that run, and drives moves over HTTP with `curl`, bucket, admission and node each a process of its own. `docs/FIRST-RUN.md` gives the run as it went on 9 November, and `checks/44-serve-runs`, which drives a node through the same script on a SeaweedFS bucket in Docker, passes at `a1a013eeb` on ws-1.

## Run the simulator (DST)

The suite is `scenarios/suite`: the storm, `a_storm_holds_every_invariant`, which draws a cluster of 3 to 5 nodes, installs the suite's apps and holds every step to its invariants, and written schedules, each aimed at one race.

```sh
# one scenario, seeds 0 to 15, as checks/49-a-fire-applies-once runs it
cargo run -q --locked -p temper-v2 -- dst a_storm_holds_every_invariant --seeds 16
# every scenario on 3 seeds, the first seed run twice to one trace, as checks/60-dst runs it
cargo run -q --locked -p temper-v2 -- dst all --seeds 3 --twice-first 1
```

Both forms ran at `a1a013eeb` in the background checks (ws-6 and ws-1). One seed straight from the scenarios binary, in an empty directory with no environment, as `checks/dst-guards/runtime-canary.sh` runs it (at `166d02e39` on ws-8, before `3a42444d0` landed):

```sh
env -i target/debug/temper-scenarios --run a_storm_holds_every_invariant --seed 0
```

A passing seed prints `trace <hash>` and exits 0, and the same seed gives the same trace. Under `dst`, a failing seed prints a `RED.md line:` naming the scenario, the seed, the commit and what broke. How many storm seeds pass today, and why the others fail, is in `docs/WHAT-IS-BUILT.md`, section 6.

## How it is built

Claude Code agents write it, checked against the spec, the formal models and the simulator; `AGENTS.md` holds their rules. Work is trunk-based: each change lands on main through a landing script kept in the build records (`run/pushf.sh`), which builds, formats and counts lines on the tree merged with main before it pushes, and a change to a check, a model, the simulator or the suite lands only on an independent review. The background checks then run every check on main and block nothing.
