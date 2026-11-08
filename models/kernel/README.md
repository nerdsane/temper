# Kernel models

The final models of the Temper v2 kernel protocol, the ones further work builds on. There are four small Stateright models, one per mechanism, and the Verus proof of the whole kernel. Every file here is the current version: edit here. The old paths under `work/scratch/` are links to these files.

| Path | What it is |
|---|---|
| `kernel-protocol.md` | The protocol every model follows: state (3), steps (4), properties (5), the reasons for each rule (8), and the changes and runs behind them (9). |
| `stateright/barrier/` | The control actor and the barrier, protocol 4.5: BR-0 to BR-2 and L-7. Largest exhaustive check: 129,502,738 states (the read half, clock skew 1, Raft). |
| `stateright/messages/` | Messages between actors, 4.3: M-1 to M-5 and L-4. Largest: 221,787,890 states (size e4, ZoneFollowers). |
| `stateright/claims/` | Claims of unique keys and grant uses, 4.4: S-2, U-2, U-3, L-8 and L-9. Largest: 79,436,580 states (gclose, Raft). |
| `stateright/calls/` | Outside calls, 4.6: E-1 to E-6 and L-5. Largest: 175,821,770 states (slice-d, one fence). |
| `verus/kernel_f9fix_proof.rs` | The proof for any size: the safety core (SC-1 to SC-6, for every actor) and the mechanism properties BR-0, BR-1, M-1, M-3 to M-5, U-3, U-4, E-2, E-3, E-5 and S-2(d)'s first clause, over the protocol's own steps. It is the full kernel proof with the 1 November barrier repair (the `changes` map, R-19). 348 verified, 0 errors. |
| `verus/kernel_f9fix_witness.rs` | Concrete runs that take every step, so the proof is not about steps that never happen. 704 verified. |
| `verus/kernel_f9fix_clockfree.rs` | The same proof with clocks free to drift any amount. It verifies the same theorems (348), so none of those properties rests on clocks. |
| `verus/NOTES.md` | What the repair changed and how it was checked. |

Each Stateright model has the same files:
- `src/model.rs`: the state and steps, written as the protocol states them;
- `src/props.rs`: the properties and witnesses;
- `src/fair.rs`: liveness under fairness;
- `src/main.rs`: sizes, searches and labels;
- `README.md`: its sizes, choices and commands;
- `RESULTS.md`: what each run found.

The calls model also has `src/bin/results.rs`, which builds its results table.

"Checked" means exhaustive to the size named. Only the Verus proof covers every size.

## Running

```sh
stateright/run.sh claims check --size=slice --set STEALS=0 --set DROPS=0 --set LOG_DESIGN=Raft --set ROUNDS=2 --check=quiescence --mode=dfs --sym
```

`run.sh` builds offline, then runs the check with at most 4 threads, 7G of memory and 20 minutes. Runs share 3 slots. Build output goes to `~/.local/state/kernel-models/`, not into these folders. Each model logs its runs to its own `runs.log`.

```sh
source ~/.local/opt/temper-build-env.sh && verus/run.sh verus/kernel_f9fix_proof.rs
```

The proof takes a few minutes.

## Not here

- **Earlier work and evidence:** planted-bug copies, refuters' copies, audits, run outputs and replays. These are in `work/scratch/kernel-model/small/`. When a model's README or RESULTS names `out/`, `runs/`, `replay/`, `night/` or `lists/`, that folder is in the model's own folder there.
- **The Verus history:** the one-log D64 proof, the kernel core proof, the full proof before the repair, and the plants and audits. These are in `work/scratch/verus-proof/`, and its `REPORT.md` covers all of them.
- **The big kernel Stateright model:** stopped on 31 October in favour of these four. It is in `work/scratch/kernel-model/stateright/`.

## Open

There are 14 decisions on the protocol for Sesh. Each default is already written into `kernel-protocol.md` (section 8, R-8 to R-23). Some points are argued but not run:
- the outside-calls readings (R-22, R-23);
- the message-id rule (R-13);
- L-7, that the barrier always answers.
