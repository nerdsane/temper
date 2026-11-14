# Used as a user: admission's last step, the vacuity and seed checks

Recorded on 9 and 10 November 2026, at the commits named below. "Today" and "now" here mean then, and main has moved since: see `README.md` in this folder.

An author proposing three small apps of her own, written for this in `checks/vacuity-and-seeds/`: a lamp with four moves
(`lamp.qnt`), the same lamp with one move whose guard asks for a level above ten and below five at once
(`dead-action.qnt`), and a lamp with a rule that reads only a field the first move sets to `""` and no move changes
(`unaffected-rule.qnt`, the L2-160 shape). Each went through the authoring pilot's generator and the built
`temper-admission`, with the pinned solvers and the seed program `temper-seeds` built beside it on its search path, on
`workspace-temper-v2-9`. That machine stood at six to seven times its sixteen threads' load throughout, so every time
here is a loaded machine's, at opt-level 0.

## Before: main's admission, at `87aae69c`

| Bundle | Admission said |
|---|---|
| `dead-action.qnt` | `admission: admitted dda4d954...`, exit 0, its record naming `step-not-run the vacuity and seed checks` |
| `unaffected-rule.qnt` | `rule maker_stays_blank proven`, then refused only at `the evolution check against stored records: it has not landed` |

The second is L2-160 as it stood: a rule that holds whatever the moves do, recorded as proven.

## After: this unit's admission

At `eb838504` merged with main at `6acc6e1d`, with 6,000 transitions a seed:

| Bundle | Admission said | Time |
|---|---|---|
| `lamp.qnt` | `admission: admitted a8c0696b...`, exit 0, no `step-not-run` line | 104 s |
| `dead-action.qnt` | refused: `the vacuity and seed checks: action dim has no enabling state within the explorer's bounds, and no witness was given: the actions of Lamp: nothing new was left; explored to depth 5: 190 states, 8360 moves tried ... bounds: 2 records of Lamp; level of fit in [-1, 0, 1, 4, 5, 6, 9, 10, 11, 12]; level of dim in [-1, 0, 1, 4, 5, 6, 9, 10, 11, 12] ... actions never enabled: dim (only over the 190 of 190 states it expanded)` | 21 s |
| `unaffected-rule.qnt` | refused: `the vacuity and seed checks: rule maker_stays_blank is vacuous: no action can affect it, since it reads only Lamp.maker, which no action changes`, with `rule maker_stays_blank proven` still in its record | 14 s |

`lamp.qnt`'s record names the seed program as `tool seeds development-build 2be36f88...`, the sha256 read, since neither it
nor admission was stamped by a release, and every seed and fault:

```text
bound vacuity: each of 0 rules reads what some move writes, and each of 4 actions is enabled
bound vacuity: the actions of Lamp: nothing new was left; explored to depth 5: 91 states, 2912 moves tried, ...
bound seeds: seed 1 passed trace f291926c4ce50da1 commits 82
bound seeds: seed 2 passed trace 2312e1a6a3a0ff5f commits 114
...
bound seeds: seed 8 passed trace 7bbad5c436a76ec2 commits 46
bound seeds: landed CrashRestart 4
bound seeds: landed Takeover 20
bound seeds: landed MessageDelayed 20
bound seeds: landed MessageDuplicated 47
...
bound seeds: a fault not run: nodes adopting a deploy at different moments: no seed's workload deploys a second version yet
```

## The seed set's size

| Transitions a seed | What happened | Seed program alone |
|---|---|---|
| 24,000 | all 8 passed, 130 to 271 commits each, every listed fault 38 times or more | 456 s |
| 3,000 | all 8 passed, but no holder crashed: `CrashRestart 0`, so the step would fail | 46 s |
| 6,000 | all 8 passed, `CrashRestart 4`, `Takeover 20`, `MessageDelayed 20`, `MessageDuplicated 47` | 130 s |

So the set is 8 seeds of 6,000. What that costs is far past B-05's three seconds of calibrated work per app: it is in
`docs/NOT-WIRED.md` for admission-cost-budget.

## A failing seed

One try built the mid-run redeploy into the seed workload: the app's actors named under a tenant and an app, so it has a
control actor, and partway through each run a proposal, its admission ended with a verdict admitting a second hash of the
same app, and the deploy. Every one of the eight seeds then failed the simulator's own assertion, before the redeploy began,
and admission refused the lamp:

```text
admission: refused a8c0696b...: the vacuity and seed checks: seed 1 failed at transition 241, trace 2c7d6b317c19a3a4:
a_reply_comes_only_from_a_current_holder is broken: a caller of t000...0001-a000...0001-lamp-3 got a reply to "m...fit...",
which no check let go from a current holder
```

That try is reverted, at `589a7e5d`, and why the assertion breaks when an app's actors run under a tenant and an app on
three nodes is not diagnosed yet. What it shows is the step itself: a failing seed refuses the bundle, naming the seed, the
transition, the trace and how to replay it.

## Over HTTP, at `ad933ab6`

`tools/first-run/vacuity.sh`, on `workspace-temper-v2-9` on 10 November. That is one running `temper-serve`, a SeaweedFS
bucket in docker, a tenant, an issuer and three apps made over HTTP, and `temper-admission` judging each bundle into its
app's store with `temper-seeds` beside it on its search path. Then each proposal goes to the node over HTTP on TCP. The
run's lines follow, hashes shortened to `<hash>`, and the admission lines and the reasons cut at 260 characters:

```text
ad933ab6 tools/first-run/vacuity.sh: start the node as run.sh does now, with its messaging keys
run directory /home/user/vs-http/run-022711, bucket run at http://127.0.0.1:26182
$ temper-serve --listen :46246 --bucket run --data /home/user/vs-http/run-022711/data --stores /home/user/vs-http/run-022711/stores   # pid 3050157
$ curl -X POST http://127.0.0.1:46246/tenants  # as platform
200 {"tenant":"eaca29d548843eae4646f3be4859ff31","log":"teaca29d548843eae4646f3be4859ff31-platform","position":1,"chain_head":"<hash>"}
$ curl -X POST http://127.0.0.1:46246/tenants/eaca29d548843eae4646f3be4859ff31/issuers  # as platform
200 {"position":0,"chain_head":"<hash>"}
$ curl -X POST http://127.0.0.1:46246/apps  # as ann
200 {"app":"6f975a03c365100fee98037f396bc42","position":1,"chain_head":"<hash>"}
$ temper-admission --bundle dead-action.qnt --store /home/user/vs-http/run-022711/stores/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-
admission: refused <hash>: the vacuity and seed checks: action dim has no enabling state within the explorer's bounds, and no witness was given: the actions of Lamp: nothing new was left; explored to depth 5: 190 states, 8360 moves tried, 540 generated, 133 by
exit 1
$ curl -X POST http://127.0.0.1:46246/apps  # as ann
200 {"app":"ede208a4adf2cf6fe88350b08f783444","position":3,"chain_head":"<hash>"}
$ temper-admission --bundle unaffected-rule.qnt --store /home/user/vs-http/run-022711/stores/teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-
admission: refused <hash>: the vacuity and seed checks: rule maker_stays_blank is vacuous: no action can affect it, since it reads only the field maker of a Lamp, which no action changes: /home/user/vs-http/run-022711/stores/teaca29d548843eae4646f3be4859ff31-a
exit 1
$ curl -X POST http://127.0.0.1:46246/apps  # as ann
200 {"app":"fa17baaed1e118a5fd67fec683635861","position":4,"chain_head":"<hash>"}
$ temper-admission --bundle lamp.qnt --store /home/user/vs-http/run-022711/stores/teaca29d548843eae4646f3be4859ff31-afa17baaed1e118a5fd67fec683635861-
admission: admitted <hash>: /home/user/vs-http/run-022711/stores/teaca29d548843eae4646f3be4859ff31-afa17baaed1e118a5fd67fec683635861-/<hash>/1-2-6-0-4.verdict
exit 0
$ curl -X POST http://127.0.0.1:46246/apps/6f975a03c365100fee98037f396bc42/bundles  # as ann
422 {"code":"refused_by_admission","why":"the vacuity and seed checks: action dim has no enabling state within the explorer's bounds, and no witness was given: the actions of Lamp: nothing new was left; explored to depth 5: 190 states, 8360 moves tried, 540 ge
$ curl -X POST http://127.0.0.1:46246/apps/ede208a4adf2cf6fe88350b08f783444/bundles  # as ann
422 {"code":"refused_by_admission","why":"the vacuity and seed checks: rule maker_stays_blank is vacuous: no action can affect it, since it reads only the field maker of a Lamp, which no action changes"}
$ curl -X POST http://127.0.0.1:46246/apps/fa17baaed1e118a5fd67fec683635861/bundles  # as ann
200 {"bundle":"<hash>","position":3,"nodes_confirmed":true,"chain_head":"<hash>"}
$ curl -X POST http://127.0.0.1:46246/apps/fa17baaed1e118a5fd67fec683635861/tdata/Lamp('hall')/App.fit  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-afa17baaed1e118a5fd67fec683635861-Lamp-hall","position":0,"chain_head":"","bundle":"<hash>","mark":"recorded"}
$ curl -X POST http://127.0.0.1:46246/apps/fa17baaed1e118a5fd67fec683635861/tdata/Lamp('hall')/App.switch_on  # as ann
200 {"actor":"teaca29d548843eae4646f3be4859ff31-afa17baaed1e118a5fd67fec683635861-Lamp-hall","position":1,"chain_head":"","bundle":"<hash>","mark":"recorded"}
$ curl -X GET http://127.0.0.1:46246/apps/fa17baaed1e118a5fd67fec683635861/tdata/Lamp('hall')  # as ann
403 {"code":"not_allowed","refused_by":{"kind":"no_statement"},"would_pass":{"kind":"nothing"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the app's policy, where no statement permits it; nothing in this version would pass. No decision would 
$ kill -9 3050157
```

So a person proposing `dead-action.qnt` hears `422 refused_by_admission`, naming the move no state enables and the bounds the
explorer searched. Proposing `unaffected-rule.qnt`, she hears that its rule is vacuous and why, though the rule's own verdict
was proven. `lamp.qnt` deploys, `nodes_confirmed` true, and its moves commit. Its read answers 403, because the lamp's policy
permits moves and no read: that is the app's own policy, as written.

What this run did not show:
- `domain-inputs.qnt`, `many-inputs.qnt` and `read-inputs.qnt` are not proposed here. `checks/85-vacuity-and-seeds` runs them through
  the same admission.
- A failing seed over HTTP: none of these bundles fails one. The failure above came from the reverted workload.
