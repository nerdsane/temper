# Kernel models

The models and proofs of the kernel protocol that the checks run. Each is bounded (checked to a stated size) or any-size (a Verus proof), and each has known limits. `docs/MODELS.md` says, for every model, what design it states, what it checks, how far, its limits and which check runs it, and lists the models and proofs not yet built. Read it before relying on anything here.

A file here counts only as far as a check runs it. Copies of these folders kept outside this repo are not checked.

| Path | What it is | How far | Run by |
|---|---|---|---|
| `kernel-protocol.md` | The protocol text: state (3), steps (4), properties (5), reasons (8), changes (9). Written with the store fencing an old epoch at the append as its first value. The host v2 runs, which fences at the reply, is its FENCE's second value, `RecheckOwnerBeforeReply` (sections 2.2 and 4.9): the models and the proof below take that value | Text | Nothing checks the text |
| `stateright/on-host/` | One actor's log, timers, messages, claims and outside calls on the host that fences at the reply, with their race machines and the shared `host-store`. The `-held` copies add what plant round 2 found | Bounded | `checks/75`, `76`; `49-messages-between-actors` runs `messages-held`, `49-a-fire-applies-once` runs `timers-held` |
| `stateright/log`, `stateright/timers` | The first log and timers models of that host, one level up. `log` has the logic of `on-host/log`; `timers` lacks `timers-held`'s SC-5t | Bounded | `log`: `checks/73`, and `72` through `models/trace-tie`. `timers`: no check since 13 November; `quint/timers_port.qnt` ports it |
| `stateright/barrier-on-host`, `stateright/barrier-on-host-asks-held` | The barrier with the fence at the reply, and the same with what it asks of the runtime as steps | Bounded | `checks/73`, `76`; `79` |
| `stateright/` (the other folders) | The models of the rest of the kernel: board, grants, policy order, streams, platform logs, module runs, pending work and others | Bounded | `checks/79`, with the ties under `models/`, all but `module-run-moves-held`, which no check runs |
| `quint/`, `quint-held/` | Log and timers in Quint, checked with TLC, and two ports of the Stateright models for comparison | Bounded | `checks/85` |
| `verus/on-host/` | The kernel proof over the host's facts, with the restore from the host's files and the concrete runs that take each step | Any size, for what it states | `checks/74`, `77`, `78`, `49-messages-between-actors`, `49-a-fire-applies-once` and `49-log-checked-at-its-position` |
| `COMPARISON.md` | Quint with TLC against Stateright, on the log and timers models | Record | None |
| `stateright/BASELINE.md`, `stateright/run.sh`, `stateright/plant-round*`, `verus/run.sh` | Records of earlier runs and plant rounds, and the scripts that run one model or one proof by hand | Records | None |

## Retired on 13 November

Under decision 204 (b) these went, and stand in git at main `12d937200`:
- the models of the store that fences at the append, `stateright/barrier`, `messages`, `claims` and `calls`, and the proofs for that host, `verus/kernel_f9fix_proof.rs`, `kernel_f9fix_clockfree.rs`, `kernel_f9fix_witness.rs` and `NOTES.md`;
- the older copy of the host proof, `verus/kernel_on_host_proof.rs`, its witness and its plants, superseded by `verus/on-host/`;
- each first copy whose `-held` copy holds all it held, `platform` in favour of `platform-held`, and `on-host/timers` in favour of `on-host/timers-held`;
- six that state the design wrongly or hold over a known break: `roll` and `roll-held`, `other-apps`, `module-run`, `erasure` and `upload`.

`docs/MODELS.md` lists each, and what is now missing because of it.

## Running one by hand

```sh
stateright/run.sh on-host/log check --size=two-nodes
verus/run.sh verus/on-host/kernel_on_host_proof.rs
```

`stateright/run.sh` builds offline and runs one search with at most 4 threads, 7G of memory and 20 minutes. Build output goes to `~/.local/state/kernel-models/`. The checks named above are what counts; a run by hand is a record only.
