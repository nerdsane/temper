# Temper v2

A verified state-machine kernel, rewritten from v1's lessons. The repo is private for now.

- What v2 promises: `SPEC.md` in the private records repo (`nerdsane/temper-v2-records`).
- How it is built: Claude Code workflows, checked against the spec, the formal models and deterministic simulation, then used by QA agents. See `AGENTS.md`.
- `cargo run -q -p temper-v2 -- check | land <branch> | status`: run the checks, land a branch, see what is done. `status --json` feeds the page and UniKon.
