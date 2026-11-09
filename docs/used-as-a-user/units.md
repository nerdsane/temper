# Used as a user, unit by unit

Each unit's first user: an agent that did not write the unit, using what it added from outside, from `docs/` alone, with real HTTP against a real `temper-serve`. What ran, on what commit, and what it answered.

## kernel-models-on-host (C-11, S-CLUSTER-05)

9 November 2026, 18:30 to 18:55 UTC, on `workspace-temper-v2-5`, whose load was 62 to 96 on 16 threads throughout.

**What the unit added has no way in, by design.** It added models and a proof: `models/kernel/stateright/on-host/` (log, timers, messages, claims and calls with the fence at the reply, their race models, `host-store`), `models/kernel/verus/on-host/` and `checks/74` to `77`. No route, flag or program of a node reaches any of them. `docs/NOT-WIRED.md` says so in its row "C-06, C-07, C-11, C-12, C-17, ... | plants, proofs and coverage, not wiring | core-proofs, kernel-models-on-host". So what was used from outside is what those models and that proof say a node on this host does for each actor: every answered move is in every later restore, each move commits at most once, a retry gets its first receipt, and at most one holder's work becomes visible.

**How it ran.** `cargo build -p temper-serve -p temper-admission` through `ws-run`. A SeaweedFS bucket in docker by the digest `checks/44-serve-runs` pins, keys made for the run in files and never printed, `tools/first-run/token.py` for credentials, and the steps of `tools/first-run/run.sh`: a first life with no app, a tenant, its issuer and an app, then `temper-admission`, then the node started again with `--app`, then the owner's deploy. The app is `tally`, below, written for this: one record whose `bump` adds exactly one, so a move done twice or lost shows in the count. Its generated part was written by hand on the pattern of `docs/first-run/spec.qnt`, since `docs/` names no generator a user can run.

### At 8446e3bd: admission refused every bundle

```text
$ temper-admission --bundle tally.qnt --store <the app's store>
admission: will not run: the proof checker is not the one this release's key names
exit 1
```

The same of `docs/first-run/spec.qnt`. That is `docs/DST-FINDINGS.md` 64, fixed on main by `f5dcea7f8` while this ran, so everything below is at `b57684ee`.

### At b57684ee

| Tried | Answer |
|---|---|
| Admission of `tally.qnt` | `admission: admitted 8fcd9bf545d2...`, verdict `1-1-6-0-3.verdict`, exit 0 |
| Each start of a node | stopped on 0 to 4 tries before one came up, every time with `node: stopped: S3 startup conditional-write probe failed: Create was told Failed("deadline elapsed")` (and `Stale`, `Duplicate`): `docs/DST-FINDINGS.md` 62, still open. Each try below is a new start after 5 s |
| `POST /apps/<id>/bundles` | `200 {"bundle":"8fcd9bf545d2...","position":3,"nodes_confirmed":false}` |
| `Tally('one')`: `App.open`, then 20 `App.bump` one after another, each with its own `Idempotency-Key` | `200` at positions 1 to 20 in order; the read: `"position":20`, `"count":20` |
| The 5th bump's key again | `200 {..."position":5,...,"mark":"replayed"}`, the first was `"position":5,...,"mark":"recorded"`; the count stays 20 |
| The same key in a later life, after `kill -9` | `"position":5`, `"mark":"replayed"`; the count stays 20 |
| `Tally('two')`: 40 bumps at once, 40 keys, `kill -9` of the node once 5 had answered | 5 answered `200`, at positions 1 to 5 (keys two-21, two-22, two-9, two-23, two-24); the other 35 got no answer (curl `000`) |
| A new life on the same disk, the read | `"position":5`, `"count":5`: all 5 answered moves, and none of the 35 unanswered |
| All 40 keys again, one after another | the 5 answered ones `replayed` at their first positions; the 35 others `recorded` at 6 to 40; the read `"position":40`, `"count":40` |
| An earlier run of the same, `kill -9` after 0.4 s | none of 40 had answered; the new life read `"count":0`; all 40 again gave positions 1 to 40 and `"count":40` |
| `Tally('three')` opened on node 1's life A3; then a second life of node 1 (`--node 1`, its own `--data` and port) started while A3 still ran | the second life came up on its 5th try; A3 ended itself with `node: stopped: could not establish the node lease`, so it was gone before any later request reached it |
| 10 rounds of a bump to A3, then one to the second life, then 20 at once to each | A3: 30 of 30 no answer (`000`, its process had ended). The second life: 30 of 30 `200`, at positions 1 to 30, no position given twice |
| Both killed; a third life of node 1 on an empty disk, so all it knows is the bucket; the read | `"position":30`, `"count":30`, `"created"` the same as the open's on A3 |
| All 60 keys again on that life | the 30 answered ones `replayed` at their first positions; A3's 30 `recorded` at 31 to 60; the read `"position":60`, `"count":60` |
| The bucket after that run, keys under each actor | one area per life that held the actor, `e1`, `e2`, `e3`, and every earlier area still there: `Tally-three/e1` 2, `e2` 30, `e3` 31; `Tally-two/e1` 2, `e2` 41, `e3` 1; and an `owner.json` each |
| Node 2 (`--node 2`, its own `--data` and port) started beside node 1's running life | two tries stopped on the probe, as above; the third printed `serve: ... serves <hash>, as a verdict holds it` and `node: Max open files ...`, then nothing for 180 s, never `listening on`, never stopped |

So, on one node: every answered move was in every later restore, from the same disk and from the bucket alone; no move committed twice; a retry gave its first receipt, marked `replayed`; and a move that got no answer had not committed. A second life of the same node ended the first one by the node lease, not by a fence at a reply.

**What has no way in.** Two holders serving one actor at once, which is what the fence at the reply is for, and the case the models and the proof are mostly about. A second life of node 1 ends the first by its lease, and node 2 never comes up beside node 1. `docs/FIRST-RUN.md` ("One node, and nothing between actors") and `docs/NOT-WIRED.md` say a node runs alone; the row "`temper_host::node::barrier`, `members`, `CommitListeners` ... | a node's `main`, with a read of the lease records through the runtime | start-path, deploy-one-node" names who owes a real node's membership, and the row "A real node runs with no seam ... | the lead, deploy-one-node" says a real node's reply passes the owner check and no lease's.

**What `docs/` doesn't say.** That `--node` names a node, and what a second one does: `temper-serve --help` answers `serve: will not serve: usage: no such flag`, and nothing says a second node waits with no word. How to write a spec's generated part, which this app had to copy by hand.

### The app and the script

`kernel-models-on-host/tally.qnt` is the app as admitted, and `kernel-models-on-host/use.sh` the script of the last run, which runs from the root of a checkout with both programs built, with docker and the bucket's image, as `bash docs/used-as-a-user/kernel-models-on-host/use.sh docs/used-as-a-user/kernel-models-on-host/tally.qnt`, and keeps its run under `~/user-kmoh/`. The run with the second life of node 1 was the same script with `--node 1` in its third part and its kill after 0.4 s.
