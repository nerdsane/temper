#!/usr/bin/env bash
# Every gate for ownership, actor storage, execution, durable timers and typed actors. Needs Rust, Python 3, Quint 0.33.1 and
# the determinism linter (see determinism/linter/README.md).
set -euo pipefail
cd "$(dirname "$0")/.."

crates=(-p temperd-probe -p temperd-ownership -p temperd-storage -p temperd-simdisk -p temperd-timers -p temperd-execution -p temperd-dst -p temperd-s3 -p temperd-postgres -p temperd-loopback -p temperd-runtime -p temperd-messaging)
# The linter sees these without their test targets, which use real threads, clocks and a HashMap on purpose.
actor_crates=(-p temperd -p temperd-testing -p temperd-macros)

cargo fmt "${crates[@]}" "${actor_crates[@]}" -- --check
cargo clippy "${crates[@]}" "${actor_crates[@]}" --all-targets -- -D warnings

# Zero opt-outs in these crates, test targets included, except the two that start production
# threads and tasks in crates/runtime/src/spawn.rs.
bash scripts/check_opt_outs.sh
cargo determinism check "${crates[@]}" --all-targets
cargo determinism check "${actor_crates[@]}"
cargo determinism check
# An older install of the linter would pass everything above while missing these.
forms=$(cd scripts/spawn_forms && cargo determinism check 2>&1 | grep -c '^error: call to nondeterministic' || true)
if [ "$forms" != 15 ]; then
  echo "the linter found $forms of 15 ways to start a thread or task: run cargo determinism setup" >&2
  exit 1
fi

# What an author must not be able to compile, and what they must.
python3 scripts/api_compile_tests.py
# Models 1 and 2 of the actor API: every written run, and each race with and without its rule. The whole-model TLC runs and
# scripts/api_controls.py are for a run by hand, about 8 hours between them.
python3 scripts/api_models.py --only scenarios,races

# SQLite's default VFS and random generator are process-wide, and a run must own them, so each test gets
# a process. Plain `cargo test` would build the real-time tests optimized, where the real-load test fails.
python3 scripts/run_tests.py
python3 scripts/conformance.py check
python3 scripts/storage_models.py
python3 scripts/storage_conformance.py
python3 scripts/execution_models.py
python3 scripts/execution_conformance.py
python3 scripts/messaging_models.py
python3 scripts/messaging_controls.py --protocol-samples 5000 --seeds 4
python3 scripts/messaging_refinement.py
python3 scripts/messaging_conformance.py
python3 scripts/timers_models.py
python3 scripts/timers_conformance.py
python3 scripts/actor_conformance.py
