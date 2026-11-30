# The log model's traces

What `scenarios/suite/mbt.rs` replays on the cluster: traces of `models/kernel/quint/log.qnt` over `kernel.qnt`, written
by `quint run --mbt` (Quint 0.33.0) as ITF, by `generate.sh` here, on workspace 5 on 11 November 2026. Each state of a
trace names the step the model took (`mbt::actionTaken`) and what it picked (`mbt::nondetPicks`), and holds the model's
whole state after it.

The model text they come from:

| File | sha256 |
|---|---|
| models/kernel/quint/kernel.qnt | 8383de07b4e40ad5ca9d0c99833be9cb0cfd440120e35daf26d49f52d5483dfe |
| models/kernel/quint/log.qnt | 207d471f1a0554bf9c1710f4eb8d0bafc1725aadfab6c926aebe53a42d6dd219 |

At the model's default size (its README's "Sizes"): nodes `n1` and `n2`, one crash, one steal, keys `k1` and `k2`, moves
`a` and `b`, no rule removed. `generate.sh` writes the constants in as values and takes `unload` and `load` out of
`step`, which leaves a subset of the model's runs: each trace here is a run of log.qnt as it is. Unload and load are
out because the model's keep the node's epoch, where the host's eviction stores a last snapshot and its reload claims
the next epoch, so neither has one step of the cluster that stands for it.

| Trace | What |
|---|---|
| `random-1` to `random-8` | 24 steps each, from `quint run --seed=1` to `--seed=8` with no invariant. |
| `witness_*` | The first run quint found, from `--seed=1` in at most 20000 samples, to the state where the witness of that name is false (protocol 6): two nodes holding at once, the fence holding an answer back, an answer outliving a takeover, a repeat reaching the new holder, a write landing after replacement. |
