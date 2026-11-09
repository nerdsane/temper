# The kernel models with the fence at the reply

These are the log, timers, messages, claims and calls models, with their race models, as C-11's default line puts them: copies beside the older folders, not edits to them. Each file is as it stands at `4979ea03` on branch `unit/kernel-models-on-host`, apart from one path in `claims/batch.sh` and the shared crate below. `../../verus/on-host/` holds the proof over the host's facts, with its restore and witness runs, the same way.

`checks/75-models-on-host-beside` runs these folders and `checks/74-proof-on-host` runs that proof. The folders one level up, and the proof main holds in `../../verus/`, stay as they were until Sesh answers.

If he says yes, branch `unit/kernel-models-on-host` lands as it stands: these models over the older folders, `kernel-protocol.md`, `COMPARISON.md`, the Quint ports and `barrier-on-host/DESIGN.md` corrected, and the older barrier model rewritten. These copies then have no reason to stay.

A README or RESULTS file in a folder here was written one level up, so its `../run.sh`, `../BASELINE.md` and `../../kernel-protocol.md` each need one more `../`, and a run names the folder as `on-host/<name>`: `../../run.sh on-host/log check`, from inside `on-host/log`.

`host-store/` is what the log and timers models share of the host: the store, its areas, `restore`, a write on its way and a node's role, with each model's record as a parameter. Every state count in `checks/models-on-host-beside/results.txt` stayed exact. The steps stay copied in each model, since each reads and writes that model's own state and moving them would be a rewrite, not a move, which C-11's default line lets a model keep.

`../plant-round/` plants in `log`, `timers` and `host-store` here and in `../barrier-on-host/`. Its results are from 8 November, on that branch. After the move every plant's text still occurs once in what it copies, and only the four that patch `restore` ran again, each caught by the same properties. Those four ran on a workspace with no user bus, under a stand-in for `run.sh`'s `systemd-run` that caps address space with `ulimit -v`, not memory.
