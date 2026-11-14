# admit-with-rules: an app with rules, taken to a running node as its author would

Recorded on 9 November 2026, at the commits named below. "Today" and "now" here mean then, and main has moved since: see `README.md` in this folder.

One agent, `admit-with-rules`, wrote an app of its own with two rules and took it to the built `temper-admission` and `temper-serve` over HTTP, by `tools/first-run/with-rules.sh`, which follows `docs/FIRST-RUN.md`. The app is `docs/used-as-a-user/admit-with-rules.qnt`: a show sells seats up to its capacity. Its rules are `never_oversold` ("A show never sells more seats than it has.") and `sold_is_never_negative`. It names no module. What ran, on what, and what didn't, is below.

## Writing it

| Tried | Answer | Commit |
|---|---|---|
| `sell`'s guard written `all { require(i.seats > 0, ...), require(t.sold + i.seats <= t.capacity, ...) }` | The generator wrote the marked part. The one loader refused it: `Spec(Refusal { location: Location { line: 24, column: 58 }, reason: AllOutsideTheWrapper, naming: None })`. Quint 0.33 itself typechecks `pure def g(a: int, b: int): bool = all { a > 0, b > 0 }` with exit 0, so v2 refuses a guard Quint takes, and the refusal named only the reason, with nothing on what to write. A usability finding, found by use and not by DST, so it is not in `docs/DST-FINDINGS.md` | `9002c77b9` |
| The same, after the refusal's words were fixed | The refusal ends "instead, join a guard's or a helper's conditions with `and { }`: `all { }` is the generated wrapper's". `checks/49-one-loader`'s fixture reads those words: at `64e5eb704`, before the fix, it failed on that fixture alone, on `workspace-temper-v2-4` | `70a12f338` |
| `and { require(..), require(..) }` | The loader took it: 4 moves, 2 rules | `9002c77b9` |

## What ran

| | |
|---|---|
| Commit | `18de15ebe` on `work/admit-with-rules`, holding main as of `ebe2d6f89`'s merge (about 18:25 UTC, 9 November 2026) |
| Where | `workspace-temper-v2-10`, a workspace with a load of about 78 on 16 threads |
| The bucket | SeaweedFS `chrislusf/seaweedfs@sha256:ccad23e1...`, in docker on loopback, a tool outside the repo |
| Admission | `target/debug/temper-admission`, its own process, with its pinned tools on `PATH`, writing to the app's own store under its key prefix (decision 82) |
| The node | `target/debug/temper-serve`, one process, started again told of the app, its hash and its verdicts directory, as `docs/FIRST-RUN.md` says a node is |
| The caller | `curl`, from `tools/first-run/with-rules.sh`, under ES256 credentials made for that run |

## What it answered

Run 3 is printed below. Run 4, at `2bc74b2ed`, holding main as of `f0af5c571` with the checker under its new key, gave the same answers: admitted under `1-1-6-0-4.verdict`, both rules proven, the one step not run, and over HTTP 200, 200, 422 with the guard's sentence, 200, and `sold 3, capacity 3`. Its node started at the first try each time.


- Admission admitted the app, both rules proven, each explored to depth 7 over 136 states, with a proof the small checker accepted. The verdict says what the evolution check compared for a first version, and names one step as not run: the vacuity and seed checks, which Sesh lets a first version with rules and no modules be admitted without (decision 115).
- The node loaded only what that verdict holds: `serves eedfd32e..., as a verdict holds it`.
- Over HTTP, a show of 3 seats opened, sold 2, and was refused a sale of 2 more with `422` and the guard's own sentence, "A sale fits in the seats left.", then sold 1 and read back `sold 3, capacity 3`.
- Nothing here ran a rule at run time against a move that would break it: the guard refuses first, and the rule is what the proof says of every reachable state.

## What went wrong on the way

- The node's start stopped on its bucket probe, `S3 startup conditional-write probe failed: ... was told Failed("deadline elapsed")`: in run 1 at its second start, after admission had admitted the app; in run 2 at its first; in run 3 at its first, after which the script's second try started. This is `docs/DST-FINDINGS.md` 62, which was open at the run's commit and is fixed on main since, in `vendor/temperd/crates/runtime/src/node.rs`. The script tries a start that stops that way again, up to five times, and says each try. Nothing else is retried.
- A guard joined with `all { }`, which Quint takes, was refused with only the reason's name. Its words are fixed (above).

## What did not run

- The vacuity and seed checks: they have not landed, and the verdict says so.
- No fault: one run on one loaded machine, and a `kill -9` between lives. The simulator is where the faults are, and `a_first_version_is_compared_with_nothing_stored` runs this step of the install checks there through the production API under the seed's faults.
- No second version: a proposal over a deployed app is refused at its route, `new_version_not_checked_yet`, and that scenario shows it. Nothing here proposes one over HTTP.
- No app from an actual user. UniKon apps are tried on the laptop by the ports agent, not here.

## The run, as it printed

```text
$ temper-serve --listen :49718 ...   # pid 1611449
start 1 ended: node: stopped: S3 startup conditional-write probe failed: Create was told Failed("deadline elapsed")
$ temper-serve --listen :49718 ...   # pid 1611780
$ curl -X POST http://127.0.0.1:49718/tenants  # as platform
200 {"tenant":"eaca29d548843eae4646f3be4859ff31","log":"teaca29d548843eae4646f3be4859ff31-platform"}
$ curl -X POST http://127.0.0.1:49718/tenants/eaca29d548843eae4646f3be4859ff31/issuers  # as platform
200 {"position":0}
$ curl -X POST http://127.0.0.1:49718/apps  # as ann
200 {"app":"6f975a03c365100fee98037f396bc42","position":1}
$ fill docs/used-as-a-user/admit-with-rules.qnt spec.qnt
exit 0 moves=4 moves_with_modules=0 rules=2
$ temper-admission --bundle spec.qnt --store /home/user/with-rules-run-3/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-
admission: admitted eedfd32e4cb791552f09ef5040665e81d34c8f52e5c60e77b078f930e6191e45: /home/user/with-rules-run-3/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/eedfd32e4cb791552f09ef5040665e81d34c8f52e5c60e77b078f930e6191e45/1-1-6-0-3.verdict
exit 0
rule never_oversold proven
rule sold_is_never_negative proven
bound never_oversold explored to depth 7: 136 states, 2720 moves tried; cvc5 7704 z3 8757 checker 116; ran out of nothing
bound sold_is_never_negative explored to depth 7: 136 states, 2720 moves tried; cvc5 6981 z3 8966 checker 102; ran out of nothing
bound the evolution check against stored records: a first version, its proposal's parent none: compared with no earlier version, since a move commits only under a deployed pointer and a proposal over one is refused at its route, so no record, timer or intent is stored; read at no log position
step-not-run the vacuity and seed checks
$ kill -9 1611780
$ temper-serve --listen :49718 ... --app teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42- eedfd32e4cb791552f09ef5040665e81d34c8f52e5c60e77b078f930e6191e45 /home/user/with-rules-run-3/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/eedfd32e4cb791552f09ef5040665e81d34c8f52e5c60e77b078f930e6191e45  # pid 1613212
serve: teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42- serves eedfd32e4cb791552f09ef5040665e81d34c8f52e5c60e77b078f930e6191e45, as a verdict holds it
$ curl -X POST http://127.0.0.1:49718/apps/6f975a03c365100fee98037f396bc42/bundles  # as ann
200 {"bundle":"eedfd32e4cb791552f09ef5040665e81d34c8f52e5c60e77b078f930e6191e45","position":3,"nodes_confirmed":false}
$ curl -X POST http://127.0.0.1:49718/apps/6f975a03c365100fee98037f396bc42/tdata/Show('gala')/App.open  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Show-gala","position":0,"chain_head":"","bundle":"eedfd32e4cb791552f09ef5040665e81d34c8f52e5c60e77b078f930e6191e45","mark":"recorded"}
$ curl -X POST http://127.0.0.1:49718/apps/6f975a03c365100fee98037f396bc42/tdata/Show('gala')/App.sell  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Show-gala","position":1,"chain_head":"","bundle":"eedfd32e4cb791552f09ef5040665e81d34c8f52e5c60e77b078f930e6191e45","mark":"recorded"}
$ curl -X POST http://127.0.0.1:49718/apps/6f975a03c365100fee98037f396bc42/tdata/Show('gala')/App.sell  # as ann
422 {"code":"guard","why":"A sale fits in the seats left.","refused_by":{"kind":"guard","action":"sell","sentence":"A sale fits in the seats left.","printed":"((sold of this + input seats) <= capacity of this)"},"would_pass":{"kind":"another_state"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the guard of sell, which says: A sale fits in the seats left.; the record in a state where that holds would pass. No decision would change this."}
$ curl -X POST http://127.0.0.1:49718/apps/6f975a03c365100fee98037f396bc42/tdata/Show('gala')/App.sell  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Show-gala","position":2,"chain_head":"","bundle":"eedfd32e4cb791552f09ef5040665e81d34c8f52e5c60e77b078f930e6191e45","mark":"recorded"}
$ curl -X GET http://127.0.0.1:49718/apps/6f975a03c365100fee98037f396bc42/tdata/Show('gala')  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Show-gala","position":2,"chain_head":"b58936e3727f5c3c7edb2d4fcd1f53322b5404a6531e574193990e7d70b3866a","bundle":"eedfd32e4cb791552f09ef5040665e81d34c8f52e5c60e77b078f930e6191e45","fields":{"sold":3,"phase":"Selling","created":1794249556682,"updated":1794249557064,"capacity":3}}
$ kill -9 1613212
```

