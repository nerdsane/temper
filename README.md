# Temper v2

A state-machine kernel built to be verified, rewritten from v1's lessons. Its design is model-checked to bounded sizes and partly proved, and much is not built yet: `docs/VERIFICATION.md` says what is proved today, what is only checked to a size, and what is not built. The repo is private for now. Its goal includes running UniKon's apps.

- What v2 promises: `SPEC.md`, which is not in this repo (`TEMPER_V2_SPEC` names its path on a machine that has it). Without it a reader sees each promise's ID and route (`promises/ids.txt`, `promises/routes.txt`) but not its text, so a covers line can't be checked against its promise from this repo alone. The same holds for what the docs cite by decision number, by Sesh's words or by a `run/...` path: those are kept in build records outside this repo. A `work/...` branch a doc names is on this remote only if it was pushed.
- Where it stands: `docs/NOT-WIRED.md` (what main holds and no production path calls), `docs/TRUSTED-BASE.md` (what a proven verdict believes without proof), `promises/held.txt` (rows that can't count yet, and why), `docs/DST-FINDINGS.md` (bugs the simulator found, open or fixed).
- How it is built: Claude Code workflows, checked against the spec, the formal models and deterministic simulation, then used by QA agents. See `AGENTS.md`.
- `cargo run -q -p temper-v2 -- check | push | status`: run the checks, move main, see what is done. `status --json` feeds the page and UniKon. Add `dst` and `plant` for the simulation and the planted bugs.
