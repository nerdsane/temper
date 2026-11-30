# wire-door: what an author and an owner hear, from outside

Recorded on 9 November 2026, at the commits named below. "Today" and "now" here mean then, and main has moved since: see `README.md` in this folder.

One agent, as an author and an owner would, after wiring two rows of `docs/NOT-WIRED.md`: what a refused bundle says to do instead (S-VERIFY-03), and the chain head in what a platform log and a control actor answer (S-LOG-07). Everything below is HTTP over TCP from `curl`, a separate process, to a running `target/debug/temper-serve`, with `target/debug/temper-admission` as its own process, on a SeaweedFS bucket in docker (`chrislusf/seaweedfs@sha256:ccad23e1...`, as `checks/44-serve-runs` pins it) and the host's disk. Keys were made for the run, in files, and none was printed.

| | |
|---|---|
| Commit | `bc358546`, built there; an earlier run at `afc1f0d7` gave the same answers but for the false rule, whose first wording didn't load (below) |
| Where | `workspace-temper-v2-2`, 9 November 2026, 19:33 to 19:35 UTC, its load 64 and 115 on 16 threads when looked at |
| How | a script of this agent's own in the way of `tools/first-run/run.sh`: a node with no app, a tenant, a binding, three apps, admission on three bundles, the node again told of the three, then deploys, a proposal's read, grants and proposals |
| The bundles | `docs/first-run/spec.qnt`, and two copies of it that an author might write, each with one line more in its app module, outside the marked part: `counted.qnt` adds `val counted: bool = rule(note_record::note_record_rows.keys().map(id => id).size() >= 0, "There are never fewer than no notes.")`, and `always-open.qnt` adds `val always_open: bool = rule(every(note_record::note_record_rows, note => note.phase == note_record::Open), "A note is never closed.")` |

## What an author hears of a refused bundle

The program, on each bundle (paths shortened):

```text
$ temper-admission --bundle spec.qnt --store .../stores/t...-a06f975a...-
exit 0
admission: admitted a377468a4aae6ee1389ae6b2244ddfd52f0dbb810e60586ce1d34812d1dc6838: .../1-1-6-0-4.verdict
$ temper-admission --bundle counted.qnt --store .../stores/t...-aede208a...-
exit 1
admission: refused cb1fd8b0...: parse and type-check into canonical IR: Checks(LoaderRefusal { kind: Rule, within: Name("counted"), problem: CountOutsideTheAggregateForms }): instead, keep a count by message, or read it from an index: .../1-1-6-0-4.verdict
$ temper-admission --bundle always-open.qnt --store .../stores/t...-afa17baa...-
exit 1
admission: refused a616150c...: a verdict for every rule: rejected always_open (rejected-false: the run shows the rule false: change the rule, or the moves that break it): .../1-1-6-0-4.verdict
```

The same author, through the one route, to a node told of each app's verdicts:

| Asked | Answer |
|---|---|
| `POST /apps/ede208a4.../bundles?check_only=true`, `counted.qnt` | `200 {"bundle":"cb1fd8b0...","admitted":false,"steps_not_run":[...all six...],"rules":[],"refused_at":"parse and type-check into canonical IR: Checks(LoaderRefusal { kind: Rule, within: Name(\"counted\"), problem: CountOutsideTheAggregateForms }): instead, keep a count by message, or read it from an index"}` |
| `POST /apps/ede208a4.../bundles`, `counted.qnt` | `422 {"code":"refused_by_admission","why":"parse and type-check into canonical IR: ...: instead, keep a count by message, or read it from an index"}` |
| `POST /apps/fa17baae.../bundles?check_only=true`, `always-open.qnt` | `200 {"bundle":"a616150c...","admitted":false,"steps_not_run":["the evolution check against stored records","the modules the spec names, each proved and built from its own source","module review","the vacuity and seed checks"],"rules":[{"rule":"always_open","outcome":"rejected-false"}],"refused_at":"a verdict for every rule: rejected always_open (rejected-false: the run shows the rule false: change the rule, or the moves that break it)"}` |
| `POST /apps/fa17baae.../bundles`, `always-open.qnt` | `422 {"code":"refused_by_admission","why":"a verdict for every rule: rejected always_open (rejected-false: ...: change the rule, or the moves that break it)"}` |

So an author hears what to do instead in the program's line, in a check's `refused_at` and in a proposal's `why`, and which of the three a rejected rule is.

The first wording of the false rule, at `afc1f0d7`, said `note.phase == Open` in the app's module, where `Open` is the record module's. The loader refused it, and said nothing to do instead, as a refusal with nothing to suggest should: `parse and type-check into canonical IR: Spec(Refusal { location: Location { line: 87, column: 91 }, reason: UnknownName, naming: Some(Name("Open")) })`. An author has to know to write `note_record::Open`, as `checks/explorer/gate_apps/lamps.qnt` does. Every refusal is still Rust's debug form of the typed reason, not words.

## What an owner keeps of each log

Each receipt of a platform log or a control actor now names that log's head at its position, as a move's does:

| Asked | Answer |
|---|---|
| `POST /tenants`, as the platform | `200 {"tenant":"eaca29d5...","log":"teaca29d...-platform","position":1,"chain_head":"e9bfb5e9b3c008f0007f1c8c2aded3a29b294b13bfc97787e202787f32226f02"}` |
| `POST /tenants/eaca29d5.../issuers`, as the platform | `200 {"position":0,"chain_head":"d8bd89ce97b45d749e3a10310f6d3c1fb236b00104f4da2a3c08c4c438610d15"}` |
| `POST /apps`, as a person, key `a1` | `200 {"app":"6f975a03...","position":1,"chain_head":"847b8fe0ff47708f07049c560b8701506b2b4479f62e9044eac675fe146016d9"}` |
| the same again, under key `a1` | `200 {"app":"6f975a03...","position":1,"chain_head":"847b8fe0ff47708f07049c560b8701506b2b4479f62e9044eac675fe146016d9"}`: a repeat names its first's head |
| `POST /apps`, twice more | positions 3 and 4 of the same tenant's log, each with its own head |
| `POST /apps/6f975a03.../bundles`, `spec.qnt` | `200 {"bundle":"a377468a...","position":3,"nodes_confirmed":true,"chain_head":"2a569e5f7ce7346f43bcad886488b95c218240f2f6b93a8b8423b030a23a4ae0"}` |
| `GET /apps/6f975a03.../bundles/1`, the proposal | `200 {"admission":"admitted","position":3,"chain_head":"2a569e5f..."}`: the read names the log as it read it, which by then ends at the deploy |
| `POST /apps/6f975a03.../grants`, key `g1` | `200 {"position":4,"chain_head":"087aa0ea7d9ac289032b4c7e3f6a9673a20f3f0634009991850333e4ede3eb6c"}` |
| the same again, under key `g1` | `200 {"position":4,"chain_head":"087aa0ea..."}` |
| `POST /apps/6f975a03.../grants`, as a person who owns nothing there | `403 {"code":"not_an_owner"}`: no head, since nothing was committed |

Under `afc1f0d7` the same requests gave the same shapes, other heads, since a commit holds its time, and `"nodes_confirmed":false`: the node's pointer landed on main between the two.

## What this did not show

- **That a head holds against the log.** An owner can keep these heads, but no route gives an owner a range of a log to walk them against: `CommitRange` and `chain::verify` have no route yet (the routes-and-webhooks row in `docs/NOT-WIRED.md`). Only the simulator walked them here: `each_log_names_its_head_on_a_receipt` holds every head anyone heard against each node's copy of the log, under the seed's faults.
- **A move's head on a running node.** The first write of a note answered `200 {"actor":"...-Note-first","position":0,"chain_head":"","bundle":"a377468a...","mark":"recorded"}`, an empty head, at both commits. `docs/used-as-a-user/user-big-app/runs/` shows the same on other records. Not looked into: `docs/DST-FINDINGS.md`, finding 74.
- Nothing here ran under a fault, and it is one node. `checks/44-serve-runs`, `checks/82-proof-budget`, which holds the rejected rule's fix in `checks/explorer/src/gate_checks.rs`, and the rest of the checks were not run.

## In the simulator, at `bc358546`

- `a_refusal_says_what_to_do_instead`, seeds 0 to 2, twice: pass. Red at `4c9ebf2d` in `scenarios/read/api-and-install/RED.md`.
- `each_log_names_its_head_on_a_receipt`, seeds 0 to 2 twice, and 3 to 9: pass. Red at `3e69e273`.
- 118 scenarios of the folders whose answers this changes, seed 1: 115 pass. `a_status_says_what_each_app_stands_as`, `a_wait_on_a_status_costs_nothing` and `an_app_is_described_from_what_it_serves` fail, as they do at `a4a5738b` and `3e69e273`, where none of this change's code is: listed under "Not sure" in `docs/DST-FINDINGS.md`.
