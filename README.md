# Temper v2

A verified state-machine kernel, rewritten from v1's lessons. The repo is private for now.

- What v2 promises: `SPEC.md`, kept outside this repo, at the path in `TEMPER_V2_SPEC`.
- How it is built: Claude Code workflows, checked against the spec, the formal models and deterministic simulation, then used by QA agents. See `AGENTS.md`.
- `cargo run -q -p temper-v2 -- check | land <branch> | status`: run the checks, land a branch, see what is done. `status --json` feeds the page and UniKon. Add `dst` and `plant` for the simulation and the planted bugs.
